//! Comando genérico para exportar una tabla a un archivo Excel real (.xlsx).

use crate::archivos;
use crate::excel::{self, ExcelColumn};
use crate::util::sanitize_filename;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;

#[derive(serde::Deserialize)]
pub struct ExportExcelInput {
    pub title: String,
    pub subtitle: String,
    pub columns: Vec<ExcelColumn>,
    pub rows: Vec<Vec<String>>,
    #[serde(default)]
    pub footer: Vec<String>,
}

/// Genera el XLSX, pide al usuario dónde guardarlo con el diálogo nativo y lo
/// escribe (soporta rutas de disco y URIs SAF de Android vía
/// [`archivos::escribir_bytes`]). Devuelve la ruta guardada o, si el destino
/// no expone ruta, el nombre de archivo propuesto.
#[tauri::command]
pub async fn exportar_excel(
    app: tauri::AppHandle,
    input: ExportExcelInput,
) -> Result<String, String> {
    let (tx, rx) = oneshot::channel();

    let save_title = sanitize_filename(&input.title);
    let nombre_archivo = format!("{}.xlsx", save_title);
    let nombre_dialogo = nombre_archivo.clone();
    app.dialog()
        .file()
        .add_filter("Excel", &["xlsx"])
        .set_file_name(nombre_dialogo)
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let file_path = rx
        .await
        .map_err(|_| "Dialog cancelled".to_string())?
        .ok_or("Export cancelled".to_string())?;

    let bytes = excel::generate_xlsx(
        &input.title,
        &input.subtitle,
        &input.columns,
        &input.rows,
        &input.footer,
    )?;
    // Un XLSX es un ZIP: debe empezar con la firma "PK" y no estar vacío.
    if bytes.len() < 4 || !bytes.starts_with(b"PK") {
        return Err("No se pudo generar el Excel (contenido vacío o inválido)".to_string());
    }

    // En escritorio `file_path` es una ruta normal; en Android es un URI
    // content:// (SAF). El plugin fs escribe en ambos.
    archivos::escribir_bytes(&app, &file_path.to_string(), &bytes)?;

    Ok(match file_path.as_path() {
        Some(path) => path.to_string_lossy().to_string(),
        None => nombre_archivo,
    })
}
