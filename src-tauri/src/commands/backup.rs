use chrono::{Local, TimeZone};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tokio::sync::oneshot;
use crate::applog;
use crate::archivos;
use crate::database::Database;
use crate::sync::SyncManager;

const KEY_ACTIVO: &str = "backup_auto_activo";
const KEY_INTERVALO: &str = "backup_auto_intervalo_horas";
const KEY_RETENCION: &str = "backup_auto_retencion";
const KEY_ULTIMO_TS: &str = "backup_auto_ultimo_ts";
const PREFIJO_AUTO: &str = "respaldo_auto_";
const MAX_BYTES_LISTADO: u64 = 2 * 1024 * 1024 * 1024;

fn leer_config(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        rusqlite::params![key],
        |row| row.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn guardar_config(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BackupAutoConfig {
    pub activo: bool,
    pub intervalo_horas: u32,
    pub retencion: u32,
    pub ultimo_respaldo: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BackupAutoConfigInput {
    pub activo: bool,
    pub intervalo_horas: Option<u32>,
    pub retencion: Option<u32>,
}

#[derive(Debug, Serialize, Clone)]
pub struct BackupAutoItem {
    pub nombre: String,
    pub ruta: String,
    pub tamano: u64,
    pub modificado: String,
}

fn leer_auto_config(conn: &rusqlite::Connection) -> BackupAutoConfig {
    let activo = matches!(
        leer_config(conn, KEY_ACTIVO).as_deref(),
        Some("1") | Some("true") | Some("TRUE")
    );
    let intervalo_horas = leer_config(conn, KEY_INTERVALO)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(24)
        .clamp(1, 168);
    let retencion = leer_config(conn, KEY_RETENCION)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(7)
        .clamp(1, 60);
    let ultimo_ts = leer_config(conn, KEY_ULTIMO_TS).and_then(|v| v.parse::<i64>().ok());
    let ultimo_respaldo = ultimo_ts
        .and_then(|ts| Local.timestamp_opt(ts, 0).single())
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string());
    BackupAutoConfig {
        activo,
        intervalo_horas,
        retencion,
        ultimo_respaldo,
    }
}

fn backup_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("backups");
    fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta de respaldos: {}", e))?;
    Ok(dir)
}

/// Escribe la base de datos en `destino` usando VACUUM INTO sobre un temporal
/// y reemplaza el archivo final solo cuando la copia terminó bien.
fn respaldar_conexion(conn: &rusqlite::Connection, destino: &Path) -> Result<(), String> {
    if let Some(parent) = destino.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let nombre = destino
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "respaldo.db".to_string());
    let tmp_path = destino.with_file_name(format!(".{}.{}.tmp", nombre, std::process::id()));
    let _ = fs::remove_file(&tmp_path);

    conn.execute_batch(&format!(
        "VACUUM INTO '{}'",
        tmp_path.to_string_lossy().replace('\'', "''")
    ))
    .map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    if destino.exists() {
        fs::remove_file(destino).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            e.to_string()
        })?;
    }
    fs::rename(&tmp_path, destino).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;
    Ok(())
}

fn nombre_auto_valido(nombre: &str) -> bool {
    if !nombre.starts_with(PREFIJO_AUTO) || !nombre.ends_with(".db") {
        return false;
    }
    nombre
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
        && !nombre.contains("..")
}

fn listar_archivos_auto(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut archivos = Vec::new();
    let Ok(entradas) = fs::read_dir(dir) else {
        return archivos;
    };
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name().to_string_lossy().to_string();
        if !nombre_auto_valido(&nombre) {
            continue;
        }
        let Ok(meta) = entrada.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let modificado = meta.modified().unwrap_or(UNIX_EPOCH);
        archivos.push((entrada.path(), meta.len(), modificado));
    }
    archivos.sort_by(|a, b| a.2.cmp(&b.2).then_with(|| a.0.cmp(&b.0)));
    archivos
}

fn rotar_respaldos(dir: &Path, retencion: u32) {
    let archivos = listar_archivos_auto(dir);
    let retencion = retencion.max(1) as usize;
    if archivos.len() <= retencion {
        return;
    }
    let sobran = archivos.len() - retencion;
    for (ruta, _, _) in archivos.into_iter().take(sobran) {
        let _ = fs::remove_file(ruta);
    }
}

/// Crea un respaldo automático en la carpeta de datos de la app, aplica la
/// retención configurada y registra la fecha del último respaldo.
fn crear_respaldo_auto_en(app: &AppHandle, db: &Database) -> Result<String, String> {
    let dir = backup_dir(app)?;
    let config = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        leer_auto_config(&conn)
    };

    let sello = Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let mut destino = dir.join(format!("{}{}.db", PREFIJO_AUTO, sello));
    let mut extra = 2;
    while destino.exists() {
        destino = dir.join(format!("{}{}_{}.db", PREFIJO_AUTO, sello, extra));
        extra += 1;
    }

    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        respaldar_conexion(&conn, &destino)?;
        guardar_config(&conn, KEY_ULTIMO_TS, &Local::now().timestamp().to_string())?;
    }
    rotar_respaldos(&dir, config.retencion);

    let ruta = destino.to_string_lossy().to_string();
    let app_dir = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("."));
    applog::registrar_info(
        &app_dir,
        "RESPALDO",
        &format!(
            "Respaldo automático creado: {} (retención: {})",
            ruta, config.retencion
        ),
    );
    Ok(ruta)
}

#[tauri::command]
pub fn obtener_config_respaldo_auto(db: State<Database>) -> Result<BackupAutoConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(leer_auto_config(&conn))
}

#[tauri::command]
pub fn guardar_config_respaldo_auto(
    db: State<Database>,
    config: BackupAutoConfigInput,
) -> Result<BackupAutoConfig, String> {
    db.licencia.validar()?;
    let intervalo = config.intervalo_horas.unwrap_or(24).clamp(1, 168);
    let retencion = config.retencion.unwrap_or(7).clamp(1, 60);
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    guardar_config(&conn, KEY_ACTIVO, if config.activo { "1" } else { "0" })?;
    guardar_config(&conn, KEY_INTERVALO, &intervalo.to_string())?;
    guardar_config(&conn, KEY_RETENCION, &retencion.to_string())?;
    Ok(leer_auto_config(&conn))
}

#[tauri::command]
pub fn crear_respaldo_auto_ahora(app: AppHandle, db: State<Database>) -> Result<String, String> {
    db.licencia.validar()?;
    crear_respaldo_auto_en(&app, &db)
}

#[tauri::command]
pub fn listar_respaldos_auto(app: AppHandle, db: State<Database>) -> Result<Vec<BackupAutoItem>, String> {
    let _ = db;
    let dir = backup_dir(&app)?;
    let mut archivos = listar_archivos_auto(&dir);
    // Más recientes primero.
    archivos.reverse();
    let items = archivos
        .into_iter()
        .map(|(ruta, tamano, modificado)| {
            let dt: chrono::DateTime<Local> = modificado.into();
            BackupAutoItem {
                nombre: ruta
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                ruta: ruta.to_string_lossy().to_string(),
                tamano: tamano.min(MAX_BYTES_LISTADO),
                modificado: dt.format("%Y-%m-%d %H:%M:%S").to_string(),
            }
        })
        .collect();
    Ok(items)
}

#[tauri::command]
pub fn eliminar_respaldo_auto(app: AppHandle, db: State<Database>, nombre: String) -> Result<(), String> {
    db.licencia.validar()?;
    if !nombre_auto_valido(&nombre) {
        return Err("Nombre de respaldo inválido".to_string());
    }
    let ruta = backup_dir(&app)?.join(&nombre);
    if !ruta.exists() {
        return Err("El respaldo no existe".to_string());
    }
    fs::remove_file(&ruta).map_err(|e| e.to_string())?;
    Ok(())
}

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
    let destino_texto = file_path.to_string();
    let backup_path = file_path.as_path().map(|p| p.to_path_buf());
    let es_ruta_local = backup_path.is_some();

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    match backup_path {
        Some(path) => respaldar_conexion(&conn, &path)?,
        None => {
            // Android: el diálogo devuelve un URI content:// (SAF) en el que
            // SQLite no puede hacer VACUUM INTO. Se genera el respaldo en un
            // temporal y se copia al destino con el plugin fs.
            let app_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            let tmp_path = app_dir.join(format!(
                ".respaldo_export_{}_{}.db",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            let resultado = (|| -> Result<(), String> {
                respaldar_conexion(&conn, &tmp_path)?;
                let tamano = fs::metadata(&tmp_path).map(|m| m.len()).unwrap_or(0);
                if tamano == 0 {
                    return Err("El respaldo generado está vacío".to_string());
                }
                archivos::copiar(&app, &tmp_path.to_string_lossy(), &destino_texto)
            })();
            let _ = fs::remove_file(&tmp_path);
            resultado?;
        }
    }
    drop(conn);

    // En Android el destino es un URI content:// (poco legible en el aviso);
    // se devuelve el nombre del archivo, igual que en la exportación a PDF.
    Ok(if es_ruta_local { destino_texto } else { filename })
}

async fn restaurar_desde_ruta(
    app: &AppHandle,
    db: &Database,
    manager: &SyncManager,
    backup_path: &Path,
    etiqueta: &str,
) -> Result<String, String> {
    let app_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let live_path = app_dir.join("ventaboxinventory.db");
    if live_path.canonicalize().ok() == backup_path.canonicalize().ok() {
        return Err("No se puede restaurar la base de datos sobre sí misma".to_string());
    }

    // Validar el archivo antes de tocar la base actual. No basta con que
    // exista la tabla products: se comprueba integridad y tablas esenciales.
    let backup_conn = rusqlite::Connection::open(backup_path)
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
        respaldar_conexion(&conn, &safety)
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
                format!("Base de datos restaurada desde: {}", etiqueta),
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
    if manager.config().enabled {
        let m = manager.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            m.sync_now();
        });
    }

    Ok(format!("Base de datos restaurada correctamente desde: {}", etiqueta))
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
    let origen = file_path.to_string();

    match file_path.as_path().map(|p| p.to_path_buf()) {
        Some(path) => {
            restaurar_desde_ruta(&app, &db, &manager, &path, &origen).await
        }
        None => {
            // Android: el archivo elegido es un URI content://. Se copia a un
            // temporal local para poder abrirlo con SQLite y restaurar.
            let app_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
            let tmp_path = app_dir.join(format!(
                ".restaurar_{}_{}.db",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            if let Err(e) = archivos::copiar(&app, &origen, &tmp_path.to_string_lossy()) {
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("No se pudo leer el respaldo seleccionado: {}", e));
            }
            let tamano = fs::metadata(&tmp_path).map(|m| m.len()).unwrap_or(0);
            if tamano == 0 {
                let _ = fs::remove_file(&tmp_path);
                return Err("El archivo seleccionado está vacío".to_string());
            }
            let resultado = restaurar_desde_ruta(&app, &db, &manager, &tmp_path, &origen).await;
            let _ = fs::remove_file(&tmp_path);
            resultado
        }
    }
}

#[tauri::command]
pub async fn restaurar_respaldo_auto(
    app: tauri::AppHandle,
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    nombre: String,
) -> Result<String, String> {
    db.licencia.validar()?;
    if !nombre_auto_valido(&nombre) {
        return Err("Nombre de respaldo inválido".to_string());
    }
    let ruta = backup_dir(&app)?.join(&nombre);
    if !ruta.exists() {
        return Err("El respaldo no existe".to_string());
    }
    let etiqueta = ruta.to_string_lossy().to_string();
    restaurar_desde_ruta(&app, &db, &manager, &ruta, &etiqueta).await
}

/// Hilo que revisa cada minuto si toca crear un respaldo automático.
pub fn spawn_auto_backup(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));

        let (config, ultimo_ts) = {
            let db = app.state::<Database>();
            let Ok(conn) = db.conn.lock() else { continue };
            let cfg = leer_auto_config(&conn);
            let ts = leer_config(&conn, KEY_ULTIMO_TS)
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            (cfg, ts)
        };
        if !config.activo {
            continue;
        }

        let ahora = Local::now().timestamp();
        let intervalo_seg = config.intervalo_horas as i64 * 3600;
        if ultimo_ts > 0 && ahora.saturating_sub(ultimo_ts) < intervalo_seg {
            continue;
        }

        let db = app.state::<Database>();
        if db.licencia.validar().is_err() {
            continue;
        }
        let app_dir = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("."));
        match crear_respaldo_auto_en(&app, &db) {
            Ok(_) => {}
            Err(e) => applog::registrar_error(
                &app_dir,
                "RESPALDO",
                &format!("No se pudo crear el respaldo automático: {}", e),
            ),
        }
    });
}
