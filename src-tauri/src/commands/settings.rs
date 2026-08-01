use sha2::{Sha256, Digest};
use tauri::State;
use serde::{Deserialize, Serialize};
use crate::database::Database;

fn get_config_str(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        rusqlite::params![key],
        |row| row.get(0),
    ).ok()
}

fn set_config_str(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
        rusqlite::params![key, value],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

fn hash_password(password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[tauri::command]
pub fn get_password_enabled(db: State<Database>) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='password_enabled'",
        [],
        |row| row.get(0),
    ).ok();
    Ok(val.map(|v| v == "true").unwrap_or(false))
}

#[tauri::command]
pub fn set_password_enabled(db: State<Database>, enabled: bool) -> Result<(), String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('password_enabled', ?1)",
        rusqlite::params![if enabled { "true" } else { "false" }],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn has_password(db: State<Database>) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='password_hash'",
        [],
        |row| row.get(0),
    ).ok();
    Ok(val.is_some())
}

#[tauri::command]
pub fn set_password(db: State<Database>, password: String) -> Result<(), String> {
    db.licencia.validar()?;
    if password.len() < 4 {
        return Err("La contraseña debe tener al menos 4 caracteres".to_string());
    }
    let hash = hash_password(&password);
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('password_hash', ?1)",
        rusqlite::params![hash],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn verify_password(db: State<Database>, password: String) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let hash: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='password_hash'",
        [],
        |row| row.get(0),
    ).ok();
    match hash {
        Some(stored_hash) => {
            let input_hash = hash_password(&password);
            Ok(input_hash == stored_hash)
        }
        None => Ok(false),
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EnterKeyConfig {
    pub action: String,
}

#[tauri::command]
pub fn get_enter_key_action(db: State<Database>) -> Result<EnterKeyConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='enter_key_action'",
        [],
        |row| row.get(0),
    ).ok();
    let action = val.unwrap_or_else(|| "cobrar".to_string());
    Ok(EnterKeyConfig { action })
}

#[tauri::command]
pub fn set_enter_key_action(db: State<Database>, action: String) -> Result<(), String> {
    db.licencia.validar()?;
    if action != "cobrar" && action != "imprimir_factura" {
        return Err("Acción inválida. Debe ser 'cobrar' o 'imprimir_factura'".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('enter_key_action', ?1)",
        rusqlite::params![action],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_tarjeta_codigo(db: State<Database>) -> Result<Option<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(get_config_str(&conn, "tarjeta_codigo"))
}

#[tauri::command]
pub fn set_tarjeta_codigo(db: State<Database>, codigo: String) -> Result<(), String> {
    db.licencia.validar()?;
    if codigo.trim().is_empty() {
        return Err("El código de tarjeta no puede estar vacío".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "tarjeta_codigo", codigo.trim())
}

#[tauri::command]
pub fn get_transferencia_limite(db: State<Database>) -> Result<i64, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val = get_config_str(&conn, "transferencia_limite");
    Ok(val.and_then(|v| v.parse().ok()).unwrap_or(1500))
}

#[tauri::command]
pub fn set_transferencia_limite(db: State<Database>, limite: i64) -> Result<(), String> {
    db.licencia.validar()?;
    if limite < 0 {
        return Err("El límite no puede ser negativo".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "transferencia_limite", &limite.to_string())
}
