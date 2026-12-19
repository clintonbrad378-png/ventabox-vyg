use std::fs;
use std::path::PathBuf;
use tauri::AppHandle;
use tauri::Manager;
use tauri::State;
use crate::archivos;
use crate::database::Database;

fn get_qr_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = app.path().app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos: {}", e))?;
    let qr_dir = app_dir.join("qr_images");
    fs::create_dir_all(&qr_dir).map_err(|e| format!("No se pudo crear directorio: {}", e))?;
    Ok(qr_dir)
}

/// Detecta el formato real de la imagen por su firma. En Android el URI
/// `content://` elegido por el usuario normalmente no incluye la extensión.
fn extension_imagen(datos: &[u8]) -> Option<&'static str> {
    if datos.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if datos.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if datos.starts_with(b"GIF87a") || datos.starts_with(b"GIF89a") {
        Some("gif")
    } else if datos.len() >= 12 && &datos[0..4] == b"RIFF" && &datos[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

#[tauri::command]
pub fn save_qr_image(app: AppHandle, db: State<Database>, source_path: String) -> Result<String, String> {
    db.licencia.validar()?;
    // El origen puede ser una ruta normal (escritorio) o un URI content://
    // (Android): siempre se lee con el plugin fs.
    let datos = archivos::leer_bytes(&app, &source_path)
        .map_err(|e| format!("No se pudo leer la imagen seleccionada: {}", e))?;

    let ext = extension_imagen(&datos)
        .ok_or_else(|| "El archivo debe ser una imagen (PNG, JPG, GIF o WEBP)".to_string())?;

    let qr_dir = get_qr_dir(&app)?;
    let filename = format!("qr_image.{}", ext);
    let dest = qr_dir.join(&filename);

    // Eliminar versiones anteriores con otra extensión: si no, get_qr_image
    // podía devolver la imagen vieja y el usuario seguía viendo el QR anterior.
    if let Ok(entries) = fs::read_dir(&qr_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.file_stem().and_then(|s| s.to_str()) == Some("qr_image") && path != dest {
                let _ = fs::remove_file(path);
            }
        }
    }

    fs::write(&dest, &datos)
        .map_err(|e| format!("No se pudo copiar la imagen: {}", e))?;

    let dest_str = dest.to_string_lossy().to_string();

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('qr_image_path', ?1)",
        rusqlite::params![&dest_str],
    ).map_err(|e| e.to_string())?;

    Ok(dest_str)
}

#[tauri::command]
pub fn get_qr_image(app: AppHandle, db: State<Database>) -> Result<Option<String>, String> {
    let qr_dir = get_qr_dir(&app)?;

    // La ruta guardada manda. Solo si no existe se busca la imagen más
    // reciente (no la primera que devuelva el sistema de archivos).
    let guardada: Option<String> = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT value FROM app_config WHERE key='qr_image_path'",
            [],
            |row| row.get(0),
        )
        .ok()
    };
    if let Some(path) = guardada {
        if PathBuf::from(&path).is_file() {
            return Ok(Some(path));
        }
    }

    let mut candidatas: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let entries = fs::read_dir(&qr_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_stem().and_then(|s| s.to_str()) == Some("qr_image") {
            if let Ok(meta) = entry.metadata() {
                if let Ok(modificado) = meta.modified() {
                    candidatas.push((modificado, path));
                }
            }
        }
    }
    candidatas.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(candidatas.first().map(|(_, p)| p.to_string_lossy().to_string()))
}

#[tauri::command]
pub fn delete_qr_image(app: AppHandle, db: State<Database>) -> Result<(), String> {
    db.licencia.validar()?;
    let qr_dir = get_qr_dir(&app)?;
    let entries = fs::read_dir(&qr_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_stem() {
            if name == "qr_image" {
                fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
        }
    }

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM app_config WHERE key = 'qr_image_path'", [])
        .map_err(|e| e.to_string())?;

    Ok(())
}
