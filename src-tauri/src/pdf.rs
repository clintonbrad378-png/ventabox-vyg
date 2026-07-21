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

fn text_width(s: &str) -> f32 {
    s.len() as f32 * CHAR_W
}

fn wrap_text(s: &str, max_w: f32) -> Vec<String> {
    if max_w <= 0.0 || s.is_empty() {
        return vec![s.to_string()];
    }
    let max_chars = (max_w / CHAR_W).floor() as usize;
    if max_chars < 3 {
        return vec![s.chars().take(max_chars.max(1)).collect()];
    }

    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();

    for word in s.split(' ') {
        if word.len() > max_chars {
            if !current.is_empty() {
                lines.push(current);
            }
            let mut remaining = word;
            while remaining.len() > max_chars {
                let (part, rest) = remaining.split_at(max_chars);
                lines.push(part.to_string());
                remaining = rest;
            }
            current = remaining.to_string();
        } else if current.len() + word.len() + (if current.is_empty() { 0 } else { 1 }) <= max_chars {
            if !current.is_empty() { current.push(' '); }
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() { vec![String::new()] } else { lines }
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
    let mut y = page_h - margin;

    let col_pts: Vec<f32> = columns.iter().map(|c| table_w * c.width).collect();

    let mut ops: Vec<Op> = Vec::new();

    // --- Title ---
    ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
    ops.push(Op::SetFont { font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold), size: Pt(16.0) });
    ops.push(Op::StartTextSection);
    ops.push(Op::SetTextCursor { pos: Point { x: Pt(margin), y: Pt(y) } });
    ops.push(Op::ShowText { items: vec![TextItem::Text(title.to_string())] });
    ops.push(Op::EndTextSection);
    y -= 14.0;

    // --- Subtitle ---
    ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
    ops.push(Op::SetFont { font: PdfFontHandle::Builtin(BuiltinFont::Helvetica), size: Pt(10.0) });
    ops.push(Op::StartTextSection);
    ops.push(Op::SetTextCursor { pos: Point { x: Pt(margin), y: Pt(y) } });
    ops.push(Op::ShowText { items: vec![TextItem::Text(subtitle.to_string())] });
    ops.push(Op::EndTextSection);
    y -= 10.0;

    // --- Header background ---
    let header_h = 12.0;
    ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.85, 0.85, 0.85, None)) });
    ops.push(Op::DrawRectangle {
        rectangle: Rect { x: Pt(margin), y: Pt(y - header_h), width: Pt(table_w), height: Pt(header_h), mode: None, winding_order: None },
    });

    // --- Header text ---
    ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
    ops.push(Op::SetFont { font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold), size: Pt(9.0) });
    let mut cx = margin;
    for (i, col) in columns.iter().enumerate() {
        let cw = col_pts[i];
        let tw = text_width(&col.header);
        let x_pos = if col.align == "right" { cx + cw - tw - 2.0 } else { cx + 3.0 };
        ops.push(Op::StartTextSection);
        ops.push(Op::SetTextCursor { pos: Point { x: Pt(x_pos), y: Pt(y - header_h + 3.0) } });
        ops.push(Op::ShowText { items: vec![TextItem::Text(col.header.clone())] });
        ops.push(Op::EndTextSection);
        cx += cw;
    }
    y -= header_h + 3.0;

    // --- Rows ---
    ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
    ops.push(Op::SetFont { font: PdfFontHandle::Builtin(BuiltinFont::Helvetica), size: Pt(9.0) });

    for row in rows {
        // calculate max lines for this row
        let mut max_lines = 1usize;
        let mut wrapped: Vec<Vec<String>> = Vec::with_capacity(row.len());
        for (i, cell) in row.iter().enumerate() {
            let cw = col_pts.get(i).copied().unwrap_or(0.0);
            let padded = if columns.get(i).map(|c| c.align.as_str()) == Some("right") { cw - 4.0 } else { cw - 6.0 };
            let lines = wrap_text(cell, padded);
            max_lines = max_lines.max(lines.len());
            wrapped.push(lines);
        }

        let row_h = LINE_H * max_lines as f32;
        y -= row_h;
        if y < margin + 15.0 { break; }

        // row separator
        ops.push(Op::SetOutlineColor { col: Color::Rgb(Rgb::new(0.85, 0.85, 0.85, None)) });
        ops.push(Op::DrawRectangle {
            rectangle: Rect { x: Pt(margin), y: Pt(y + row_h - 0.5), width: Pt(table_w), height: Pt(0.5), mode: None, winding_order: None },
        });

        // render each line of each cell
        ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
        for line_idx in 0..max_lines {
            let line_y = y + row_h - (line_idx as f32 * LINE_H) - 3.0;
            let mut cx = margin;
            for (i, col) in columns.iter().enumerate() {
                let cw = col_pts[i];
                if let Some(lines) = wrapped.get(i) {
                    if let Some(line) = lines.get(line_idx) {
                        let tw = text_width(line);
                        let x_pos = if col.align == "right" { cx + cw - tw - 2.0 } else { cx + 3.0 };
                        ops.push(Op::StartTextSection);
                        ops.push(Op::SetTextCursor { pos: Point { x: Pt(x_pos), y: Pt(line_y) } });
                        ops.push(Op::ShowText { items: vec![TextItem::Text(line.clone())] });
                        ops.push(Op::EndTextSection);
                    }
                }
                cx += cw;
            }
        }
    }

    // --- Footer ---
    if !footer.is_empty() {
        y -= 8.0;
        ops.push(Op::SetOutlineColor { col: Color::Rgb(Rgb::new(0.6, 0.6, 0.6, None)) });
        ops.push(Op::DrawRectangle {
            rectangle: Rect { x: Pt(margin), y: Pt(y), width: Pt(table_w), height: Pt(1.0), mode: None, winding_order: None },
        });

        y -= 3.0;
        ops.push(Op::SetFillColor { col: Color::Rgb(Rgb::new(0.0, 0.0, 0.0, None)) });
        ops.push(Op::SetFont { font: PdfFontHandle::Builtin(BuiltinFont::HelveticaBold), size: Pt(9.0) });
        let mut cx = margin;
        for (i, col) in columns.iter().enumerate() {
            let cw = col_pts[i];
            if let Some(cell) = footer.get(i) {
                let padded = if col.align == "right" { cw - 4.0 } else { cw - 6.0 };
                let lines = wrap_text(cell, padded);
                for (li, line) in lines.iter().enumerate() {
                    let tw = text_width(line);
                    let x_pos = if col.align == "right" { cx + cw - tw - 2.0 } else { cx + 3.0 };
                    ops.push(Op::StartTextSection);
                    ops.push(Op::SetTextCursor { pos: Point { x: Pt(x_pos), y: Pt(y + 4.0 - li as f32 * LINE_H) } });
                    ops.push(Op::ShowText { items: vec![TextItem::Text(line.clone())] });
                    ops.push(Op::EndTextSection);
                }
            }
            cx += cw;
        }
    }

    let page = PdfPage::new(Mm(210.0), Mm(297.0), ops);
    doc.with_pages(vec![page]);

    let mut bytes = Vec::new();
    doc.save_writer(&mut bytes, &PdfSaveOptions::default(), &mut Vec::new());

    Ok(bytes)
}
