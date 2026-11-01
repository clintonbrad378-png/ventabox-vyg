use sha2::{Sha256, Digest};
use bcrypt::{hash, verify, DEFAULT_COST};
use rusqlite::OptionalExtension;
use tauri::State;
use serde::{Deserialize, Serialize};
use crate::database::Database;

pub(crate) fn get_config_str(conn: &rusqlite::Connection, key: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        rusqlite::params![key],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub(crate) fn set_config_str(conn: &rusqlite::Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
        rusqlite::params![key, value],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Verifica la contraseña contra un hash bcrypt (`$2b$...`). Si el hash es
/// legacy (SHA-256 sin salt de versiones anteriores), se compara con SHA-256
/// y se devuelve `(true, true)` para que el llamador lo migre a bcrypt.
fn verify_password_hash(password: &str, stored: &str) -> Result<(bool, bool), String> {
    if stored.starts_with("$2") {
        verify(password, stored).map(|ok| (ok, false)).map_err(|e| e.to_string())
    } else {
        // Legacy SHA-256: migrar a bcrypt si coincide.
        let mut hasher = Sha256::new();
        hasher.update(password.as_bytes());
        let input_hash = format!("{:x}", hasher.finalize());
        Ok((input_hash == stored, true))
    }
}

#[tauri::command]
pub fn get_password_enabled(db: State<Database>) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='password_enabled'",
        [],
        |row| row.get(0),
    ).optional().map_err(|e| e.to_string())?;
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
    ).optional().map_err(|e| e.to_string())?;
    Ok(val.is_some())
}

#[tauri::command]
pub fn set_password(db: State<Database>, password: String) -> Result<(), String> {
    db.licencia.validar()?;
    if password.len() < 4 {
        return Err("La contraseña debe tener al menos 4 caracteres".to_string());
    }
    if password.len() > 72 {
        return Err("La contraseña no puede superar los 72 caracteres".to_string());
    }
    let hashed = hash(&password, DEFAULT_COST).map_err(|e| e.to_string())?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('password_hash', ?1)",
        rusqlite::params![hashed],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn verify_password(db: State<Database>, password: String) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let stored: Option<String> = conn.query_row(
        "SELECT value FROM app_config WHERE key='password_hash'",
        [],
        |row| row.get(0),
    ).optional().map_err(|e| e.to_string())?;
    match stored {
        Some(stored_hash) => {
            let (ok, legacy) = verify_password_hash(&password, &stored_hash)?;
            // Migración automática: si era un hash SHA-256 legacy y la
            // contraseña coincide, se re-hashea con bcrypt y se guarda.
            if ok && legacy {
                if let Ok(new_hash) = hash(&password, DEFAULT_COST) {
                    let _ = conn.execute(
                        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('password_hash', ?1)",
                        rusqlite::params![new_hash],
                    );
                }
            }
            Ok(ok)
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
    ).optional().map_err(|e| e.to_string())?;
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
    get_config_str(&conn, "tarjeta_codigo")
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
    let val = get_config_str(&conn, "transferencia_limite")?;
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

#[tauri::command]
pub fn get_business_name(db: State<Database>) -> Result<String, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(get_config_str(&conn, "business_name")?.unwrap_or_else(|| "VentaBox Inventario".to_string()))
}

#[tauri::command]
pub fn set_business_name(db: State<Database>, name: String) -> Result<(), String> {
    db.licencia.validar()?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("El nombre del negocio no puede estar vacío".to_string());
    }
    if trimmed.len() > 60 {
        return Err("El nombre del negocio no puede superar los 60 caracteres".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "business_name", trimmed)
}

/// Logo del negocio para los tickets: se guarda como base64 (PNG o JPG)
/// en app_config. Devuelve Option para distinguir "sin logo" de error.
#[tauri::command]
pub fn get_ticket_logo(db: State<Database>) -> Result<Option<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    get_config_str(&conn, "ticket_logo")
}

#[tauri::command]
pub fn set_ticket_logo(db: State<Database>, logo: Option<String>) -> Result<(), String> {
    db.licencia.validar()?;
    let b64 = match logo {
        Some(s) => {
            let s = s.trim().to_string();
            if s.is_empty() {
                return Ok(()); // vacio = quitar el logo
            }
            // quita el encabezado "data:image/...;base64," si viene de un FileReader
            let payload = match s.find(',') {
                Some(pos) => s[pos + 1..].to_string(),
                None => s,
            };
            let bytes = {
                use base64::Engine as _;
                base64::engine::general_purpose::STANDARD
                    .decode(&payload)
                    .map_err(|_| "El logo debe codificarse en base64 (PNG o JPG)".to_string())?
            };
            if bytes.len() > 2_000_000 {
                return Err("El logo no puede superar los 2 MB".to_string());
            }
            // valida que sea una imagen decodificable
            image::load_from_memory(&bytes)
                .map_err(|_| "El logo debe ser una imagen PNG o JPG válida".to_string())?;
            payload
        }
        None => String::new(),
    };
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    if b64.is_empty() {
        // quitar: borra la clave
        conn.execute("DELETE FROM app_config WHERE key='ticket_logo'", [])
            .map_err(|e| e.to_string())?;
        Ok(())
    } else {
        set_config_str(&conn, "ticket_logo", &b64)
    }
}

#[tauri::command]
pub fn get_print_width(db: State<Database>) -> Result<i64, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let val = get_config_str(&conn, "print_width")?;
    Ok(val.and_then(|v| v.parse().ok()).unwrap_or(80))
}

#[tauri::command]
pub fn set_print_width(db: State<Database>, width: i64) -> Result<(), String> {
    db.licencia.validar()?;
    if width != 58 && width != 80 {
        return Err("El ancho del papel debe ser 58mm u 80mm".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "print_width", &width.to_string())
}
