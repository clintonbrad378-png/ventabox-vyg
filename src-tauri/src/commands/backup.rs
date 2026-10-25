use chrono::Local;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{Manager, State};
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

    // VACUUM INTO falla si el destino ya existe, así que se escribe primero
    // en un temporal y solo se reemplaza el archivo elegido al terminar.
    let tmp_path = backup_path.with_file_name(format!(
        ".{}.{}.tmp",
        backup_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "respaldo.db".to_string()),
        std::process::id()
    ));
    let _ = fs::remove_file(&tmp_path);

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute_batch(
        &format!("VACUUM INTO '{}'", tmp_path.to_string_lossy().replace('\'', "''"))
    ).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;
    drop(conn);

    if backup_path.exists() {
        fs::remove_file(&backup_path).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            e.to_string()
        })?;
    }
    fs::rename(&tmp_path, &backup_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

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

    let app_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let live_path = app_dir.join("ventaboxinventory.db");
    if live_path.canonicalize().ok() == backup_path.canonicalize().ok() {
        return Err("No se puede restaurar la base de datos sobre sí misma".to_string());
    }

    // Validar el archivo antes de tocar la base actual. No basta con que
    // exista la tabla products: se comprueba integridad y tablas esenciales.
    let backup_conn = rusqlite::Connection::open(&backup_path)
        .map_err(|_| "El archivo seleccionado no es una base de datos válida".to_string())?;
    let integridad: String = backup_conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|_| "No se pudo comprobar el respaldo".to_string())?;
    if integridad != "ok" {
        return Err(format!("El respaldo está dañado: {}", integridad));
    }
    for tabla in ["products", "sales", "sale_items", "store_inventory"] {
        let existe: i64 = backup_conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                rusqlite::params![tabla],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if existe == 0 {
            return Err(format!(
                "El archivo no es un respaldo válido: falta la tabla '{}'",
                tabla
            ));
        }
    }

    // Copia de seguridad automática de la base actual ANTES de restaurar.
    // Así un respaldo equivocado nunca deja al usuario sin sus datos.
    let safety = app_dir.join(format!(
        "respaldo_antes_de_restaurar_{}.db",
        Local::now().format("%Y-%m-%d_%H-%M-%S")
    ));
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.execute_batch(&format!(
            "VACUUM INTO '{}'",
            safety.to_string_lossy().replace('\'', "''")
        ))
        .map_err(|e| format!("No se pudo crear la copia de seguridad previa: {}", e))?;
    }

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
            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?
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

    // El respaldo puede traer un esquema más viejo (p. ej. sin stock_minimo):
    // primero se crean tablas que falten y luego se aplican migraciones.
    db.initialize().map_err(|e| e.to_string())?;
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
