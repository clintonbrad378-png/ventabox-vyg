use sha2::{Sha256, Digest};
use bcrypt::{hash, verify, DEFAULT_COST};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;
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
pub fn set_password_enabled(db: State<'_, Database>, enabled: bool) -> Result<(), String> {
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
pub fn set_password(db: State<'_, Database>, password: String) -> Result<(), String> {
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

#[tauri::command(async)]
pub async fn verify_password(db: State<'_, Database>, password: String) -> Result<bool, String> {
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

#[tauri::command]
pub fn get_tarjeta_codigo(db: State<Database>) -> Result<Option<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    get_config_str(&conn, "tarjeta_codigo")
}

#[tauri::command]
pub fn set_tarjeta_codigo(db: State<'_, Database>, codigo: String) -> Result<(), String> {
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
pub fn set_transferencia_limite(db: State<'_, Database>, limite: i64) -> Result<(), String> {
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
pub fn set_business_name(db: State<'_, Database>, name: String) -> Result<(), String> {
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
pub fn set_ticket_logo(db: State<'_, Database>, logo: Option<String>) -> Result<(), String> {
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
pub fn set_print_width(db: State<'_, Database>, width: i64) -> Result<(), String> {
    db.licencia.validar()?;
    if width != 58 && width != 80 {
        return Err("El ancho del papel debe ser 58mm u 80mm".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "print_width", &width.to_string())
}

// ---------------------------------------------------------------------------
// Métodos de pago (comisiones) y multimoneda / tasa de cambio
// ---------------------------------------------------------------------------

fn get_config_f64(conn: &rusqlite::Connection, key: &str, default: f64) -> Result<f64, String> {
    Ok(get_config_str(conn, key)?
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(default))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ConfigPagos {
    #[serde(default)]
    pub comision_transferencia: f64,
    #[serde(default)]
    pub comision_transfermovil: f64,
    #[serde(default)]
    pub comision_enzona: f64,
    #[serde(default)]
    pub comision_mlc: f64,
    #[serde(default)]
    pub comision_zelle: f64,
}

impl Default for ConfigPagos {
    fn default() -> Self {
        Self {
            comision_transferencia: 0.0,
            comision_transfermovil: 0.0,
            comision_enzona: 0.0,
            comision_mlc: 0.0,
            comision_zelle: 0.0,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ConfigMoneda {
    #[serde(default = "moneda_base_default")]
    pub moneda_base: String,
    #[serde(default)]
    pub tasa_usd: f64,
    #[serde(default)]
    pub tasa_mlc: f64,
    #[serde(default)]
    pub tasa_eur: f64,
}

fn moneda_base_default() -> String {
    "CUP".to_string()
}

impl Default for ConfigMoneda {
    fn default() -> Self {
        Self {
            moneda_base: moneda_base_default(),
            tasa_usd: 0.0,
            tasa_mlc: 0.0,
            tasa_eur: 0.0,
        }
    }
}

pub(crate) fn leer_config_pagos(conn: &rusqlite::Connection) -> Result<ConfigPagos, String> {
    Ok(ConfigPagos {
        comision_transferencia: get_config_f64(conn, "comision_transferencia", 0.0)?,
        comision_transfermovil: get_config_f64(conn, "comision_transfermovil", 0.0)?,
        comision_enzona: get_config_f64(conn, "comision_enzona", 0.0)?,
        comision_mlc: get_config_f64(conn, "comision_mlc", 0.0)?,
        comision_zelle: get_config_f64(conn, "comision_zelle", 0.0)?,
    })
}

pub(crate) fn leer_config_moneda(conn: &rusqlite::Connection) -> Result<ConfigMoneda, String> {
    let base = get_config_str(conn, "moneda_base")?
        .map(|v| v.trim().to_uppercase())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(moneda_base_default);
    Ok(ConfigMoneda {
        moneda_base: base,
        tasa_usd: get_config_f64(conn, "tasa_usd", 0.0)?,
        tasa_mlc: get_config_f64(conn, "tasa_mlc", 0.0)?,
        tasa_eur: get_config_f64(conn, "tasa_eur", 0.0)?,
    })
}

pub(crate) fn comision_metodo(config: &ConfigPagos, metodo: &str) -> f64 {
    match metodo {
        "transferencia" => config.comision_transferencia,
        "transfermovil" => config.comision_transfermovil,
        "enzona" => config.comision_enzona,
        "mlc" => config.comision_mlc,
        "zelle" => config.comision_zelle,
        _ => 0.0,
    }
}

pub(crate) fn tasa_para_moneda(config: &ConfigMoneda, moneda: &str) -> f64 {
    if moneda.eq_ignore_ascii_case(&config.moneda_base) {
        return 1.0;
    }
    match moneda.to_uppercase().as_str() {
        "USD" => config.tasa_usd,
        "MLC" => config.tasa_mlc,
        "EUR" => config.tasa_eur,
        _ => 0.0,
    }
}

fn validar_comision(nombre: &str, valor: f64) -> Result<f64, String> {
    if !valor.is_finite() || valor < 0.0 || valor > 100.0 {
        return Err(format!("La comisión de {} debe estar entre 0 y 100", nombre));
    }
    Ok((valor * 100.0).round() / 100.0)
}

fn validar_tasa(nombre: &str, valor: f64) -> Result<f64, String> {
    if !valor.is_finite() || valor < 0.0 || valor > 1_000_000_000.0 {
        return Err(format!("La tasa de {} no es válida", nombre));
    }
    Ok((valor * 1_000_000.0).round() / 1_000_000.0)
}

#[tauri::command]
pub fn obtener_config_pagos(db: State<Database>) -> Result<ConfigPagos, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    leer_config_pagos(&conn)
}

#[tauri::command]
pub fn guardar_config_pagos(db: State<'_, Database>, config: ConfigPagos) -> Result<ConfigPagos, String> {
    db.licencia.validar()?;
    let config = ConfigPagos {
        comision_transferencia: validar_comision("transferencia", config.comision_transferencia)?,
        comision_transfermovil: validar_comision("Transfermóvil", config.comision_transfermovil)?,
        comision_enzona: validar_comision("EnZona", config.comision_enzona)?,
        comision_mlc: validar_comision("MLC", config.comision_mlc)?,
        comision_zelle: validar_comision("Zelle", config.comision_zelle)?,
    };
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "comision_transferencia", &config.comision_transferencia.to_string())?;
    set_config_str(&conn, "comision_transfermovil", &config.comision_transfermovil.to_string())?;
    set_config_str(&conn, "comision_enzona", &config.comision_enzona.to_string())?;
    set_config_str(&conn, "comision_mlc", &config.comision_mlc.to_string())?;
    set_config_str(&conn, "comision_zelle", &config.comision_zelle.to_string())?;
    Ok(config)
}

#[tauri::command]
pub fn obtener_config_moneda(db: State<Database>) -> Result<ConfigMoneda, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    leer_config_moneda(&conn)
}

#[tauri::command]
pub fn guardar_config_moneda(db: State<'_, Database>, config: ConfigMoneda) -> Result<ConfigMoneda, String> {
    db.licencia.validar()?;
    let base = config.moneda_base.trim().to_uppercase();
    if !["CUP", "USD", "MLC", "EUR"].contains(&base.as_str()) {
        return Err("La moneda base debe ser CUP, USD, MLC o EUR".to_string());
    }
    let config = ConfigMoneda {
        moneda_base: base,
        tasa_usd: validar_tasa("USD", config.tasa_usd)?,
        tasa_mlc: validar_tasa("MLC", config.tasa_mlc)?,
        tasa_eur: validar_tasa("EUR", config.tasa_eur)?,
    };
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "moneda_base", &config.moneda_base)?;
    set_config_str(&conn, "tasa_usd", &config.tasa_usd.to_string())?;
    set_config_str(&conn, "tasa_mlc", &config.tasa_mlc.to_string())?;
    set_config_str(&conn, "tasa_eur", &config.tasa_eur.to_string())?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valida_y_redondea_comisiones_y_tasas() {
        assert_eq!(validar_comision("x", 2.555).unwrap(), 2.56);
        assert!(validar_comision("x", -0.1).is_err());
        assert!(validar_comision("x", 100.1).is_err());
        assert!(validar_comision("x", f64::NAN).is_err());
        assert_eq!(validar_tasa("USD", 400.1234567).unwrap(), 400.123457);
        assert!(validar_tasa("USD", -1.0).is_err());
        assert!(validar_tasa("USD", f64::INFINITY).is_err());
    }

    #[test]
    fn resuelve_comision_y_tasa_por_metodo_y_moneda() {
        let pagos = ConfigPagos {
            comision_transferencia: 1.0,
            comision_transfermovil: 2.0,
            comision_enzona: 3.0,
            comision_mlc: 4.0,
            comision_zelle: 5.0,
        };
        assert_eq!(comision_metodo(&pagos, "transfermovil"), 2.0);
        assert_eq!(comision_metodo(&pagos, "zelle"), 5.0);
        assert_eq!(comision_metodo(&pagos, "otro"), 0.0);

        let moneda = ConfigMoneda {
            moneda_base: "CUP".to_string(),
            tasa_usd: 400.0,
            tasa_mlc: 250.0,
            tasa_eur: 450.0,
        };
        assert_eq!(tasa_para_moneda(&moneda, "CUP"), 1.0);
        assert_eq!(tasa_para_moneda(&moneda, "usd"), 400.0);
        assert_eq!(tasa_para_moneda(&moneda, "MLC"), 250.0);
        assert_eq!(tasa_para_moneda(&moneda, "EUR"), 450.0);
        assert_eq!(tasa_para_moneda(&moneda, "USD"), 400.0);
    }
}
