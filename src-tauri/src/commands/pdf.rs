use std::fs::File;
use std::io::Write;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use crate::pdf::{self, PdfColumn};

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
    app.dialog()
        .file()
        .add_filter("PDF", &["pdf"])
        .set_file_name(format!("{}.pdf", save_title))
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let file_path = rx.await
        .map_err(|_| "Dialog cancelled".to_string())?
        .ok_or("Export cancelled".to_string())?;

    let path = file_path.as_path().ok_or("Invalid path".to_string())?;

    let bytes = pdf::generate_pdf(
        &input.title,
        &input.subtitle,
        &input.columns,
        &input.rows,
        &input.footer,
    )?;

    let mut file = File::create(path).map_err(|e| e.to_string())?;
    file.write_all(&bytes).map_err(|e| e.to_string())?;

    Ok(path.to_string_lossy().to_string())
}

fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect()
}
