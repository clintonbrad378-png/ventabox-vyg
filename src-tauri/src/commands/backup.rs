use chrono::Local;
use std::path::PathBuf;
use std::time::Duration;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use crate::database::Database;

#[tauri::command]
pub async fn crear_respaldo(app: tauri::AppHandle, db: State<'_, Database>) -> Result<String, String> {
    db.licencia.validar()?;
    let (tx, rx) = oneshot::channel();
    let timestamp = Local::now().format("%Y-%m-%d_%H-%M-%S");
    let filename = format!("respaldo_{}.db", timestamp);

    app.dialog()
        .file()
        .set_title("Guardar respaldo como...")
        .add_filter("Base de Datos", &["db"])
        .set_file_name(&filename)
        .save_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let file_path = rx.await
        .map_err(|_| "Error al obtener la ruta".to_string())?
        .ok_or("Exportación cancelada".to_string())?;

    let backup_path: PathBuf = file_path.as_path()
        .ok_or("Ruta inválida".to_string())?
        .to_path_buf();

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute_batch(
        &format!("VACUUM INTO '{}'", backup_path.to_string_lossy().replace('\'', "''"))
    ).map_err(|e| e.to_string())?;

    Ok(backup_path.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn restaurar_respaldo(app: tauri::AppHandle, db: State<'_, Database>) -> Result<String, String> {
    db.licencia.validar()?;
    let (tx, rx) = oneshot::channel();

    app.dialog()
        .file()
        .set_title("Seleccionar archivo de respaldo")
        .add_filter("Base de Datos", &["db"])
        .pick_file(move |file_path| {
            let _ = tx.send(file_path);
        });

    let file_path = rx.await
        .map_err(|_| "Error al obtener la ruta".to_string())?
        .ok_or("Restauración cancelada".to_string())?;

    let backup_path: PathBuf = file_path.as_path()
        .ok_or("Ruta inválida".to_string())?
        .to_path_buf();

    let backup_conn = rusqlite::Connection::open(&backup_path).map_err(|e| e.to_string())?;
    backup_conn
        .query_row("SELECT COUNT(*) FROM products", [], |_| Ok(()))
        .map_err(|_| "El archivo seleccionado no es una base de datos válida".to_string())?;

    let mut conn = db.conn.lock().map_err(|e| e.to_string())?;

    {
        let backup = rusqlite::backup::Backup::new(&backup_conn, &mut *conn)
            .map_err(|e| e.to_string())?;
        backup.run_to_completion(100, Duration::from_millis(0), None)
            .map_err(|e| e.to_string())?;
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('restore', ?1, ?2)",
        rusqlite::params![
            format!("Base de datos restaurada desde: {}", backup_path.to_string_lossy()),
            now,
        ],
    ).map_err(|e| e.to_string())?;

    Ok(format!("Base de datos restaurada correctamente desde: {}", backup_path.to_string_lossy()))
}
