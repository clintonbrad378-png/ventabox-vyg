//! Generación de reportes XLSX (Excel) para exportaciones genéricas.
//!
//! Es el análogo de [`crate::pdf`]: recibe un título, un subtítulo, columnas,
//! filas y un pie opcional, y devuelve los bytes del archivo listos para
//! guardarse. El comando que lo expone al frontend está en
//! [`crate::commands::excel`].

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook, Worksheet};

/// Columna de un reporte Excel.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExcelColumn {
    pub header: String,
    /// Proporción del ancho total de la tabla (0..1), con el mismo significado
    /// que en `exportar_pdf`: se reparte un ancho total de ~100 caracteres de
    /// Excel. Si es `None` el ancho se calcula a partir del contenido.
    #[serde(default)]
    pub width: Option<f64>,
    /// Alineación del contenido: `"right"` para importes y cantidades; si se
    /// omite (o es cualquier otro valor) el texto queda a la izquierda.
    #[serde(default)]
    pub align: Option<String>,
}

/// Fila (0-based) del título y del subtítulo dentro de la hoja.
const FILA_TITULO: u32 = 0;
const FILA_SUBTITULO: u32 = 1;
/// Fila (0-based) del encabezado de la tabla; los datos empiezan justo debajo.
const FILA_ENCABEZADOS: u32 = 3;

const ANCHO_MINIMO: f64 = 8.0;
const ANCHO_MAXIMO: f64 = 60.0;
/// Ancho total (en caracteres de Excel) que representa `width = 1.0`.
const ANCHO_TOTAL: f64 = 100.0;

const MAX_CARACTERES_HOJA: usize = 31;
const CARACTERES_NO_PERMITIDOS: [char; 7] = ['[', ']', ':', '*', '?', '/', '\\'];

/// Recorta `texto` a `MAX_CARACTERES_HOJA` unidades UTF-16, que es el límite
/// que valida Excel, sin partir un par sustituto.
fn recortar_utf16(texto: &str) -> String {
    let mut unidades = 0;
    let mut fin = texto.len();
    for (indice, c) in texto.char_indices() {
        let siguiente = unidades + c.len_utf16();
        if siguiente > MAX_CARACTERES_HOJA {
            fin = indice;
            break;
        }
        unidades = siguiente;
    }
    texto[..fin].to_string()
}

/// Sanitiza el nombre de la hoja según las reglas de Excel: sin
/// `[]:*?/\`, máximo 31 unidades UTF-16, no vacío y sin empezar/terminar en
/// apóstrofo. `History` está reservado para el seguimiento de cambios.
pub fn sanitize_sheet_name(nombre: &str) -> String {
    let limpio: String = nombre
        .chars()
        .map(|c| {
            if CARACTERES_NO_PERMITIDOS.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let limpio = limpio.trim().trim_matches('\'').trim();
    let mut recortado = recortar_utf16(limpio);
    // El recorte puede dejar un apóstrofo o un espacio justo en el límite.
    recortado = recortado.trim().trim_matches('\'').trim().to_string();
    if recortado.is_empty() {
        recortado = "Reporte".to_string();
    }
    if recortado.eq_ignore_ascii_case("history") {
        recortado.push('_');
    }
    recortado
}

/// Ancho de columna en caracteres de Excel. `width` manda si es positivo;
/// si no, se usa el contenido más largo de la columna más un margen.
fn ancho_columna(width: Option<f64>, contenido_max: usize) -> f64 {
    match width {
        Some(w) if w > 0.0 => (w * ANCHO_TOTAL).clamp(ANCHO_MINIMO, ANCHO_MAXIMO),
        _ => ((contenido_max + 2) as f64).clamp(ANCHO_MINIMO, ANCHO_MAXIMO),
    }
}

fn alineada_a_la_derecha(columna: &ExcelColumn) -> bool {
    columna.align.as_deref() == Some("right")
}

/// Escribe una fila de título/subtítulo: combinada desde la columna 0 hasta
/// `ultima_columna` o, si solo hay una columna, en la celda única (Excel no
/// permite combinar una sola celda).
fn escribir_fila_titulo(
    hoja: &mut Worksheet,
    fila: u32,
    ultima_columna: u16,
    texto: &str,
    formato: &Format,
    que: &str,
) -> Result<(), String> {
    let resultado = if ultima_columna == 0 {
        hoja.write_string_with_format(fila, 0, texto, formato)
    } else {
        hoja.merge_range(fila, 0, fila, ultima_columna, texto, formato)
    };
    resultado.map_err(|e| format!("No se pudo escribir {}: {}", que, e))?;
    Ok(())
}

/// Genera un XLSX de una sola hoja con título, subtítulo, encabezados en
/// negrita, filas de datos y pie opcional.
pub fn generate_xlsx(
    title: &str,
    subtitle: &str,
    columns: &[ExcelColumn],
    rows: &[Vec<String>],
    footer: &[String],
) -> Result<Vec<u8>, String> {
    let mut libro = Workbook::new();
    let hoja = libro.add_worksheet();
    hoja.set_name(sanitize_sheet_name(title))
        .map_err(|e| format!("No se pudo crear la hoja de Excel: {}", e))?;

    let num_columnas = columns.len().max(1) as u16;
    let ultima_columna = num_columnas - 1;

    let formato_titulo = Format::new().set_bold().set_font_size(14);
    let formato_subtitulo = Format::new()
        .set_italic()
        .set_font_size(10)
        .set_font_color(Color::RGB(0x666666));
    let formato_encabezado = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xDDDDDD))
        .set_border(FormatBorder::Thin);
    let formato_pie = Format::new().set_bold();
    let formato_derecha = Format::new().set_align(FormatAlign::Right);

    escribir_fila_titulo(
        hoja,
        FILA_TITULO,
        ultima_columna,
        title,
        &formato_titulo,
        "el título",
    )?;
    if !subtitle.is_empty() {
        escribir_fila_titulo(
            hoja,
            FILA_SUBTITULO,
            ultima_columna,
            subtitle,
            &formato_subtitulo,
            "el subtítulo",
        )?;
    }

    for (i, columna) in columns.iter().enumerate() {
        hoja.write_string_with_format(
            FILA_ENCABEZADOS,
            i as u16,
            &columna.header,
            &formato_encabezado,
        )
        .map_err(|e| format!("No se pudo escribir el encabezado: {}", e))?;
    }

    let mut fila = FILA_ENCABEZADOS + 1;
    for datos in rows {
        for (i, columna) in columns.iter().enumerate() {
            let celda = datos.get(i).map(String::as_str).unwrap_or("");
            let resultado = if alineada_a_la_derecha(columna) {
                hoja.write_string_with_format(fila, i as u16, celda, &formato_derecha)
            } else {
                hoja.write_string(fila, i as u16, celda)
            };
            resultado.map_err(|e| format!("No se pudo escribir una fila de datos: {}", e))?;
        }
        fila += 1;
    }

    if !footer.is_empty() {
        // Una fila en blanco separa el pie de los datos.
        let fila_pie = fila + 1;
        for (i, celda) in footer.iter().enumerate().take(columns.len()) {
            if celda.is_empty() {
                continue;
            }
            let derecha = columns.get(i).map(alineada_a_la_derecha).unwrap_or(false);
            let formato = if derecha {
                formato_pie.clone().set_align(FormatAlign::Right)
            } else {
                formato_pie.clone()
            };
            hoja.write_string_with_format(fila_pie, i as u16, celda, &formato)
                .map_err(|e| format!("No se pudo escribir el pie: {}", e))?;
        }
    }

    for (i, columna) in columns.iter().enumerate() {
        let contenido_max = std::iter::once(columna.header.chars().count())
            .chain(
                rows.iter()
                    .filter_map(|datos| datos.get(i))
                    .map(|celda| celda.chars().count()),
            )
            .max()
            .unwrap_or(0);
        hoja.set_column_width(i as u16, ancho_columna(columna.width, contenido_max))
            .map_err(|e| format!("No se pudo ajustar el ancho de columna: {}", e))?;
    }

    libro
        .save_to_buffer()
        .map_err(|e| format!("No se pudo generar el Excel: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use calamine::{open_workbook_auto_from_rs, Data, Reader};

    fn columnas() -> Vec<ExcelColumn> {
        vec![
            ExcelColumn { header: "Producto".into(), width: Some(0.5), align: None },
            ExcelColumn {
                header: "Cantidad".into(),
                width: None,
                align: Some("right".into()),
            },
            ExcelColumn {
                header: "Subtotal".into(),
                width: Some(0.2),
                align: Some("right".into()),
            },
        ]
    }

    #[test]
    fn sanitiza_el_nombre_de_la_hoja() {
        assert_eq!(sanitize_sheet_name("Reporte de ventas"), "Reporte de ventas");
        // Caracteres prohibidos por Excel.
        let con_prohibidos = sanitize_sheet_name("Hoja [1]: ventas/2026*?\\");
        assert!(!con_prohibidos.chars().any(|c| CARACTERES_NO_PERMITIDOS.contains(&c)));
        assert!(con_prohibidos.starts_with("Hoja _1_"));
        // Máximo 31 caracteres.
        let largo = sanitize_sheet_name(&"x".repeat(50));
        assert_eq!(largo.chars().count(), MAX_CARACTERES_HOJA);
        // No vacío, sin apóstrofos en los extremos y sin el nombre reservado.
        assert_eq!(sanitize_sheet_name("   "), "Reporte");
        assert_eq!(sanitize_sheet_name("'Ventas'"), "Ventas");
        assert_eq!(sanitize_sheet_name("History"), "History_");
        assert_eq!(sanitize_sheet_name("history"), "history_");
    }

    #[test]
    fn recorta_el_nombre_de_la_hoja_por_unidades_utf16() {
        // Cada emoji (fuera del BMP) ocupa 2 unidades UTF-16: 20 emojis = 40.
        let nombre = sanitize_sheet_name(&"😀".repeat(20));
        assert!(nombre.encode_utf16().count() <= MAX_CARACTERES_HOJA);
        // 15 emojis completos: el 16.º llegaría a 32 unidades.
        assert_eq!(nombre.encode_utf16().count(), 30);
        assert_eq!(nombre.chars().count(), 15);
        // No se partió ningún par sustituto y el nombre sigue siendo válido.
        assert!(nombre.chars().all(|c| c == '😀'));
        assert!(!nombre.is_empty());
        assert!(!nombre.starts_with('\''));
        assert!(!nombre.ends_with('\''));
    }

    #[test]
    fn limpia_apostrofos_tras_el_recorte() {
        // 30 'x' + apóstrofo + 'y': el recorte a 31 deja el apóstrofo al final.
        assert_eq!(sanitize_sheet_name(&format!("{}'y", "x".repeat(30))), "x".repeat(30));
        // 15 emojis (30 unidades) + apóstrofo + 'y': el apóstrofo cae en el límite.
        let nombre = sanitize_sheet_name(&format!("{}'y", "😀".repeat(15)));
        assert!(!nombre.ends_with('\''));
        assert!(nombre.encode_utf16().count() <= MAX_CARACTERES_HOJA);
    }

    #[test]
    fn genera_xlsx_con_una_sola_columna() {
        let columnas = vec![ExcelColumn {
            header: "Producto".into(),
            width: None,
            align: None,
        }];
        let filas = vec![vec!["Café con leche".into()]];
        let bytes = generate_xlsx("Una columna", "Subtítulo", &columnas, &filas, &[])
            .expect("generate_xlsx no debe fallar con una sola columna");
        assert!(bytes.starts_with(b"PK"));
    }

    #[test]
    fn genera_xlsx_sin_columnas() {
        let bytes = generate_xlsx("Sin columnas", "Subtítulo", &[], &[], &[])
            .expect("generate_xlsx no debe fallar sin columnas");
        assert!(bytes.starts_with(b"PK"));
    }

    #[test]
    fn calcula_el_ancho_de_columna() {
        assert_eq!(ancho_columna(Some(0.25), 0), 25.0);
        assert_eq!(ancho_columna(Some(0.0), 3), ANCHO_MINIMO);
        assert_eq!(ancho_columna(None, 3), ANCHO_MINIMO);
        assert_eq!(ancho_columna(None, 20), 22.0);
        assert_eq!(ancho_columna(None, 500), ANCHO_MAXIMO);
    }

    #[test]
    fn genera_xlsx_legible_por_calamine() {
        let filas = vec![
            vec!["Café con leche".into(), "2".into(), "$25.00".into()],
            vec!["Pan dulce".into(), "1".into(), "$12.50".into()],
        ];
        let pie = vec!["Total".into(), "".into(), "$37.50".into()];
        let bytes = generate_xlsx(
            "Reporte de ventas",
            "18 de diciembre de 2026",
            &columnas(),
            &filas,
            &pie,
        )
        .expect("generate_xlsx no debe fallar");

        // Firma de un archivo ZIP (todo XLSX lo es).
        assert!(bytes.starts_with(b"PK"));

        // Ida y vuelta: calamine (lector ya usado por la importación) abre el
        // archivo generado y devuelve los mismos valores.
        let cursor = std::io::Cursor::new(bytes);
        let mut libro = open_workbook_auto_from_rs(cursor).expect("calamine debe abrir el XLSX");
        assert_eq!(libro.sheet_names(), vec!["Reporte de ventas".to_string()]);
        let rango = libro
            .worksheet_range("Reporte de ventas")
            .expect("la hoja debe existir");

        let texto = |fila: u32, columna: u32| match rango.get_value((fila, columna)) {
            Some(Data::String(s)) => s.clone(),
            otra => panic!("se esperaba texto en ({fila},{columna}), hay {otra:?}"),
        };

        assert_eq!(texto(FILA_TITULO, 0), "Reporte de ventas");
        assert_eq!(texto(FILA_SUBTITULO, 0), "18 de diciembre de 2026");
        assert_eq!(texto(FILA_ENCABEZADOS, 0), "Producto");
        assert_eq!(texto(FILA_ENCABEZADOS, 1), "Cantidad");
        assert_eq!(texto(FILA_ENCABEZADOS, 2), "Subtotal");
        assert_eq!(texto(FILA_ENCABEZADOS + 1, 0), "Café con leche");
        assert_eq!(texto(FILA_ENCABEZADOS + 2, 2), "$12.50");
        let fila_pie = FILA_ENCABEZADOS + 1 + filas.len() as u32 + 1;
        assert_eq!(texto(fila_pie, 0), "Total");
        assert_eq!(texto(fila_pie, 2), "$37.50");
    }
}
