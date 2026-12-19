use printpdf::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct PdfColumn {
    pub header: String,
    pub align: String,
    pub width: f32,
}

const CHAR_W: f32 = 5.0;
const LINE_H: f32 = 12.0;

fn char_count(s: &str) -> usize {
    s.chars().count()
}

fn text_width(s: &str) -> f32 {
    char_count(s) as f32 * CHAR_W
}

fn chunk_word_by_chars(word: &str, max_chars: usize) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let end = (i + max_chars).min(chars.len());
        out.push(chars[i..end].iter().collect());
        i = end;
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn wrap_text(s: &str, max_w: f32) -> Vec<String> {
    if max_w <= 0.0 || s.is_empty() {
        return vec![s.to_string()];
    }
    let max_chars = (max_w / CHAR_W).floor() as usize;
    if max_chars < 3 {
        let chars: Vec<char> = s.chars().collect();
        let take = max_chars.max(1).min(chars.len());
        return vec![chars[..take].iter().collect()];
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_len: usize = 0;

    for word in s.split(' ') {
        let word_len = char_count(word);
        if word_len > max_chars {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                current_len = 0;
            }
            // Palabra más larga que la columna: dividir por caracteres
            // (seguro para UTF-8) y dejar el último trozo en `current`.
            let parts = chunk_word_by_chars(word, max_chars);
            let last_idx = parts.len().saturating_sub(1);
            for (pi, part) in parts.into_iter().enumerate() {
                if pi == last_idx {
                    current = part;
                    current_len = char_count(&current);
                } else {
                    lines.push(part);
                }
            }
        } else if current_len + word_len + (if current.is_empty() { 0 } else { 1 }) <= max_chars {
            if !current.is_empty() {
                current.push(' ');
                current_len += 1;
            }
            current.push_str(word);
            current_len += word_len;
        } else {
            lines.push(std::mem::take(&mut current));
            current = word.to_string();
            current_len = word_len;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() { vec![String::new()] } else { lines }
}

fn push_text(ops: &mut Vec<Op>, x: f32, y: f32, text: String) {
    ops.push(Op::StartTextSection);
    ops.push(Op::SetTextCursor {
        pos: Point {
            x: Pt(x),
            y: Pt(y),
        },
    });
    ops.push(Op::ShowText {
        items: vec![TextItem::Text(text)],
    });
    ops.push(Op::EndTextSection);
}

fn set_body_font(ops: &mut Vec<Op>) {
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
    });
    ops.push(Op::SetFont {
        font: PdfFontHandle::Builtin(BuiltinFont::Helvetica),
        size: Pt(9.0),
    });
}

/// Dibuja el encabezado de la tabla en `ops` a la altura `y` (borde superior
/// del fondo del header). Devuelve la nueva `y` lista para la primera fila.
fn draw_table_header(
    ops: &mut Vec<Op>,
    columns: &[PdfColumn],
    col_pts: &[f32],
    margin: f32,
    table_w: f32,
    y: f32,
) -> f32 {
    let header_h = 12.0;
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.85, 0.85, 0.85, None)),
    });
    ops.push(Op::DrawRectangle {
        rectangle: Rect {
            x: Pt(margin),
            y: Pt(y - header_h),
            width: Pt(table_w),
            height: Pt(header_h),
            mode: Some(PaintMode::Fill),
            winding_order: None,
        },
    });

    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
    });
    ops.push(Op::SetFont {
        font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold),
        size: Pt(9.0),
    });
    let mut cx = margin;
    for (i, col) in columns.iter().enumerate() {
        let cw = col_pts.get(i).copied().unwrap_or(0.0);
        let tw = text_width(&col.header);
        let x_pos = if col.align == "right" {
            cx + cw - tw - 2.0
        } else {
            cx + 3.0
        };
        push_text(ops, x_pos, y - header_h + 3.0, col.header.clone());
        cx += cw;
    }
    y - header_h - 3.0
}

pub fn generate_pdf(
    title: &str,
    subtitle: &str,
    columns: &[PdfColumn],
    rows: &[Vec<String>],
    footer: &[String],
) -> Result<Vec<u8>, String> {
    let mut doc = PdfDocument::new(title);
    let page_h = 842.0;
    let page_w = 595.0;
    let margin = 50.0;
    let table_w = page_w - 2.0 * margin;
    // Reserva inferior: línea de pie + número de página.
    let bottom_limit = margin + 30.0;
    let page_top = page_h - margin;

    let col_pts: Vec<f32> = columns.iter().map(|c| table_w * c.width).collect();

    // Páginas acumuladas (cada una con sus propios Ops) + página en curso.
    let mut all_pages: Vec<Vec<Op>> = Vec::new();
    let mut ops: Vec<Op> = Vec::new();
    let mut y = page_top;

    // --- Title (solo primera página) ---
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
    });
    ops.push(Op::SetFont {
        font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold),
        size: Pt(16.0),
    });
    push_text(&mut ops, margin, y, title.to_string());
    y -= 14.0;

    // --- Subtitle (solo primera página) ---
    ops.push(Op::SetFillColor {
        col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
    });
    ops.push(Op::SetFont {
        font: PdfFontHandle::Builtin(BuiltinFont::Helvetica),
        size: Pt(10.0),
    });
    push_text(&mut ops, margin, y, subtitle.to_string());
    y -= 10.0;

    // --- Header (se repite en cada página) ---
    y = draw_table_header(&mut ops, columns, &col_pts, margin, table_w, y);

    set_body_font(&mut ops);

    // --- Rows con paginación ---
    for row in rows {
        // Calcular envoltura por celda y altura de la fila.
        let mut max_lines = 1usize;
        let mut wrapped: Vec<Vec<String>> = Vec::with_capacity(row.len().max(columns.len()));
        for i in 0..columns.len() {
            let cell = row.get(i).map(|s| s.as_str()).unwrap_or("");
            let cw = col_pts.get(i).copied().unwrap_or(0.0);
            let padded = if columns.get(i).map(|c| c.align.as_str()) == Some("right") {
                cw - 4.0
            } else {
                cw - 6.0
            };
            let lines = wrap_text(cell, padded);
            max_lines = max_lines.max(lines.len());
            wrapped.push(lines);
        }

        let row_h = LINE_H * max_lines as f32;

        // Si la fila no cabe en el espacio restante, abrir nueva página.
        // Si la fila es más alta que una página útil completa, se dividirá
        // línea por línea más abajo.
        let usable_h = page_top - bottom_limit - 15.0; // 15 ≈ alto del header
        if row_h <= usable_h {
            if y - row_h < bottom_limit {
                all_pages.push(std::mem::take(&mut ops));
                y = page_top;
                y = draw_table_header(&mut ops, columns, &col_pts, margin, table_w, y);
                set_body_font(&mut ops);
            }
            y -= row_h;

            // Separador de fila.
            ops.push(Op::SetFillColor {
                col: Color::Rgb(Rgb::new(0.85, 0.85, 0.85, None)),
            });
            ops.push(Op::DrawRectangle {
                rectangle: Rect {
                    x: Pt(margin),
                    y: Pt(y + row_h - 0.5),
                    width: Pt(table_w),
                    height: Pt(0.5),
                    mode: Some(PaintMode::Fill),
                    winding_order: None,
                },
            });
            ops.push(Op::SetFillColor {
                col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
            });

            for line_idx in 0..max_lines {
                let line_y = y + row_h - (line_idx as f32 * LINE_H) - 3.0;
                let mut cx = margin;
                for (i, col) in columns.iter().enumerate() {
                    let cw = col_pts[i];
                    if let Some(lines) = wrapped.get(i) {
                        if let Some(line) = lines.get(line_idx) {
                            let tw = text_width(line);
                            let x_pos = if col.align == "right" {
                                cx + cw - tw - 2.0
                            } else {
                                cx + 3.0
                            };
                            push_text(&mut ops, x_pos, line_y, line.clone());
                        }
                    }
                    cx += cw;
                }
            }
        } else {
            // Fila excepcionalmente alta: renderizar línea por línea con
            // saltos de página intermedios.
            ops.push(Op::SetFillColor {
                col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
            });
            for line_idx in 0..max_lines {
                if y - LINE_H < bottom_limit {
                    all_pages.push(std::mem::take(&mut ops));
                    y = page_top;
                    y = draw_table_header(&mut ops, columns, &col_pts, margin, table_w, y);
                    set_body_font(&mut ops);
                }
                y -= LINE_H;
                let line_y = y + LINE_H - 3.0;
                let mut cx = margin;
                for (i, col) in columns.iter().enumerate() {
                    let cw = col_pts[i];
                    if let Some(lines) = wrapped.get(i) {
                        if let Some(line) = lines.get(line_idx) {
                            let tw = text_width(line);
                            let x_pos = if col.align == "right" {
                                cx + cw - tw - 2.0
                            } else {
                                cx + 3.0
                            };
                            push_text(&mut ops, x_pos, line_y, line.clone());
                        }
                    }
                    cx += cw;
                }
            }
        }
    }

    // --- Footer (al final de los datos, en la última página; si no cabe, nueva página) ---
    if !footer.is_empty() {
        // Altura estimada del footer.
        let mut footer_lines = 1usize;
        for (i, col) in columns.iter().enumerate() {
            if let Some(cell) = footer.get(i) {
                let cw = col_pts.get(i).copied().unwrap_or(0.0);
                let padded = if col.align == "right" { cw - 4.0 } else { cw - 6.0 };
                footer_lines = footer_lines.max(wrap_text(cell, padded).len());
            }
        }
        let footer_h = 8.0 + 3.0 + LINE_H * footer_lines as f32;
        if y - footer_h < bottom_limit {
            all_pages.push(std::mem::take(&mut ops));
            y = page_top;
            y = draw_table_header(&mut ops, columns, &col_pts, margin, table_w, y);
        }

        y -= 8.0;
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(0.6, 0.6, 0.6, None)),
        });
        ops.push(Op::DrawRectangle {
            rectangle: Rect {
                x: Pt(margin),
                y: Pt(y),
                width: Pt(table_w),
                height: Pt(1.0),
                mode: Some(PaintMode::Fill),
                winding_order: None,
            },
        });

        y -= 3.0;
        ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
        });
        ops.push(Op::SetFont {
            font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold),
            size: Pt(9.0),
        });
        let mut cx = margin;
        for (i, col) in columns.iter().enumerate() {
            let cw = col_pts[i];
            if let Some(cell) = footer.get(i) {
                let padded = if col.align == "right" { cw - 4.0 } else { cw - 6.0 };
                let lines = wrap_text(cell, padded);
                for (li, line) in lines.iter().enumerate() {
                    // Si el footer envuelto no cabe, continuar en nueva página.
                    let line_y = y + 4.0 - li as f32 * LINE_H;
                    if line_y < bottom_limit {
                        all_pages.push(std::mem::take(&mut ops));
                        y = page_top;
                        y = draw_table_header(&mut ops, columns, &col_pts, margin, table_w, y);
                        ops.push(Op::SetFillColor {
                            col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)),
                        });
                        ops.push(Op::SetFont {
                            font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold),
                            size: Pt(9.0),
                        });
                        // Recalcular posición tras el salto (reiniciar líneas restantes).
                        // Por simplicidad, seguir dibujando en la nueva página.
                        let new_y = y + 4.0;
                        let tw = text_width(line);
                        let x_pos = if col.align == "right" {
                            // cx sigue siendo válido (misma tabla)
                            cx + cw - tw - 2.0
                        } else {
                            cx + 3.0
                        };
                        push_text(&mut ops, x_pos, new_y, line.clone());
                        y = new_y - LINE_H;
                        continue;
                    }
                    let tw = text_width(line);
                    let x_pos = if col.align == "right" {
                        cx + cw - tw - 2.0
                    } else {
                        cx + 3.0
                    };
                    push_text(&mut ops, x_pos, line_y, line.clone());
                }
            }
            cx += cw;
        }
    }

    all_pages.push(std::mem::take(&mut ops));

    // --- Números de página ---
    let total = all_pages.len().max(1);
    for (idx, page_ops) in all_pages.iter_mut().enumerate() {
        let label = format!("Página {} de {}", idx + 1, total);
        let tw = text_width(&label);
        // Centrado horizontal, cerca del margen inferior.
        let x = (page_w - tw) / 2.0;
        let y_num = margin - 20.0;
        page_ops.push(Op::SetFillColor {
            col: Color::Rgb(Rgb::new(0.4, 0.4, 0.4, None)),
        });
        page_ops.push(Op::SetFont {
            font: PdfFontHandle::Builtin(BuiltinFont::Helvetica),
            size: Pt(8.0),
        });
        push_text(page_ops, x, y_num, label);
    }

    let pages: Vec<PdfPage> = all_pages
        .into_iter()
        .map(|page_ops| PdfPage::new(Mm(210.0), Mm(297.0), page_ops))
        .collect();
    doc.with_pages(pages);

    let mut bytes = Vec::new();
    doc.save_writer(&mut bytes, &PdfSaveOptions::default(), &mut Vec::new());

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columnas() -> Vec<PdfColumn> {
        vec![
            PdfColumn { header: "Producto".into(), align: "left".into(), width: 0.55 },
            PdfColumn { header: "Cantidad".into(), align: "right".into(), width: 0.2 },
            PdfColumn { header: "Subtotal".into(), align: "right".into(), width: 0.25 },
        ]
    }

    #[test]
    fn genera_pdf_no_vacio_y_con_cabecera_pdf() {
        let filas = vec![
            vec!["Café con leche".into(), "2".into(), "$25.00".into()],
            vec!["Pan dulce".into(), "1".into(), "$12.50".into()],
        ];
        let footer = vec!["Total".into(), "".into(), "$37.50".into()];
        let bytes = generate_pdf(
            "Reporte de ventas",
            "18 de diciembre de 2026",
            &columnas(),
            &filas,
            &footer,
        )
        .expect("generar_pdf no debe fallar");
        assert!(bytes.len() > 1000, "PDF demasiado pequeño: {} bytes", bytes.len());
        assert!(bytes.starts_with(b"%PDF-"));
        assert!(bytes.ends_with(b"%%EOF\n") || bytes.ends_with(b"%%EOF"));
    }

    #[test]
    fn genera_pdf_con_muchas_filas_y_texto_largo() {
        let filas: Vec<Vec<String>> = (1..=120)
            .map(|i| {
                vec![
                    format!("Producto con un nombre bastante largo número {} que debe envolverse en varias líneas", i),
                    i.to_string(),
                    format!("${:.2}", i as f64 * 1.5),
                ]
            })
            .collect();
        let footer = vec!["Total".into(), "".into(), "$".to_string() + &(120.0 * 1.5).to_string()];
        let bytes = generate_pdf(
            "Reporte largo",
            "Prueba de paginación",
            &columnas(),
            &filas,
            &footer,
        )
        .expect("generar_pdf no debe fallar");
        assert!(bytes.len() > 1000);
        assert!(bytes.starts_with(b"%PDF-"));
    }
}
