use sha2::{Sha256, Digest};
use tauri::State;
use crate::database::Database;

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
