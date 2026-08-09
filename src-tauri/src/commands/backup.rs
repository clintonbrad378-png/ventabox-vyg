use chrono::Local;
use std::path::PathBuf;
use std::time::Duration;
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use crate::database::Database;
use crate::sync::SyncManager;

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
pub async fn restaurar_respaldo(
    app: tauri::AppHandle,
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
) -> Result<String, String> {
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

    {
        let mut conn = db.conn.lock().map_err(|e| e.to_string())?;

        // La configuración de la app (URL/clave de Supabase, PIN, contraseña, etc.)
        // se conserva: el respaldo es de los DATOS del negocio, no de los ajustes.
        let config_snapshot: Vec<(String, String)> = {
            let mut stmt = conn
                .prepare("SELECT key, value FROM app_config")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };

        {
            let backup = rusqlite::backup::Backup::new(&backup_conn, &mut *conn)
                .map_err(|e| e.to_string())?;
            backup.run_to_completion(100, Duration::from_millis(0), None)
                .map_err(|e| e.to_string())?;
        }

        for (k, v) in &config_snapshot {
            conn.execute(
                "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
                rusqlite::params![k, v],
            )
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
    }

    // El respaldo puede traer un esquema más viejo (p. ej. sin stock_minimo);
    // se re-ejecutan las migraciones para dejar la base al día.
    db.migrate().map_err(|e| e.to_string())?;

    // Sube el estado restaurado a la nube de inmediato (en segundo plano),
    // para que el panel no quede con datos viejos hasta el próximo intervalo.
    let m = manager.inner().clone();
    if manager.config().enabled {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            m.sync_now();
        });
    }

    Ok(format!("Base de datos restaurada correctamente desde: {}", backup_path.to_string_lossy()))
}
