use crate::archivos;
use crate::pdf::{self, PdfColumn};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

#[derive(serde::Deserialize)]
pub struct ExportPdfInput {
    pub title: String,
    pub subtitle: String,
    pub columns: Vec<PdfColumn>,
    pub rows: Vec<Vec<String>>,
    pub footer: Vec<String>,
}

#[tauri::command]
pub async fn exportar_pdf(
    app: tauri::AppHandle,
    input: ExportPdfInput,
) -> Result<String, String> {
    let (tx, rx) = oneshot::channel();

    let save_title = sanitize_filename(&input.title);
    let nombre_archivo = format!("{}.pdf", save_title);
    let nombre_dialogo = nombre_archivo.clone();
    app.dialog()
        .file()
        .add_filter("PDF", &["pdf"])
        .set_file_name(nombre_dialogo)
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let file_path = rx.await
        .map_err(|_| "Dialog cancelled".to_string())?
        .ok_or("Export cancelled".to_string())?;

    let bytes = pdf::generate_pdf(
        &input.title,
        &input.subtitle,
        &input.columns,
        &input.rows,
        &input.footer,
    )?;
    if bytes.is_empty() || !bytes.starts_with(b"%PDF") {
        return Err("No se pudo generar el PDF (contenido vacío o inválido)".to_string());
    }

    // En escritorio `file_path` es una ruta normal; en Android es un URI
    // content:// (SAF). El plugin fs escribe en ambos.
    archivos::escribir_bytes(&app, &file_path.to_string(), &bytes)?;

    Ok(match file_path.as_path() {
        Some(path) => path.to_string_lossy().to_string(),
        None => nombre_archivo,
    })
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect()
}
