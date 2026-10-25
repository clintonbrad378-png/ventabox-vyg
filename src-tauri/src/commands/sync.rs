use serde::{Deserialize, Serialize};
use bcrypt::{hash, verify, DEFAULT_COST};
use tauri::State;
use tauri::async_runtime::spawn_blocking;

use crate::database::Database;
use crate::sync::{read_config, write_config, SyncConfig, SyncManager, SyncStatus, TimeoutResolver};

const CONFIG_KEY_URL: &str = "supabase_url";
const CONFIG_KEY_SERVICE: &str = "supabase_service_key";
const CONFIG_KEY_ENABLED: &str = "sync_enabled";
const CONFIG_KEY_INTERVAL: &str = "sync_interval_secs";
const CONFIG_KEY_PIN_HASH: &str = "consulta_pin_hash";
const CONFIG_KEY_PANEL_URL: &str = "panel_url";

#[derive(Debug, Serialize)]
pub struct SyncStateView {
    pub url: String,
    pub configured: bool,
    pub enabled: bool,
    pub interval_secs: u64,
    pub last_sync: String,
    pub last_error: Option<String>,
    pub synced_rows: u64,
    pub last_ok: bool,
    pub pin_guardado: bool,
}

#[derive(Debug, Deserialize)]
pub struct SupabaseConfigInput {
    pub url: String,
    pub service_key: String,
}

fn view(db: &Database, manager: &SyncManager) -> Result<SyncStateView, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    // Limpieza residual: en versiones anteriores se guardaba el PIN en texto
    // plano. Se borra si existe para no dejar datos sensibles en disco.
    let _ = conn.execute(
        "DELETE FROM app_config WHERE key='consulta_pin_plain'",
        [],
    );
    let get = |k: &str| read_config(&conn, k);
    let st = manager.status();
    Ok(SyncStateView {
        url: get(CONFIG_KEY_URL).unwrap_or_default(),
        configured: get(CONFIG_KEY_URL).map(|u| !u.is_empty()).unwrap_or(false)
            && get(CONFIG_KEY_SERVICE).map(|k| !k.is_empty()).unwrap_or(false),
        enabled: get(CONFIG_KEY_ENABLED).map(|v| v == "true").unwrap_or(false),
        interval_secs: get(CONFIG_KEY_INTERVAL)
            .and_then(|v| v.parse().ok())
            .unwrap_or(300),
        last_sync: st.last_sync,
        last_error: st.last_error,
        synced_rows: st.synced_rows,
        last_ok: st.last_ok,
        pin_guardado: get(CONFIG_KEY_PIN_HASH).is_some(),
    })
}

/// Verifica que la URL y la clave puedan hablar con PostgREST.
/// Se ejecuta en un hilo de trabajo (spawn_blocking), nunca en el main thread.
fn verify_connection(cfg: &SyncConfig) -> Result<(), String> {
    let url = format!(
        "{}/rest/v1/products?select=id&limit=1",
        cfg.url.trim_end_matches('/')
    );
    let agent = ureq::AgentBuilder::new()
        .resolver(TimeoutResolver::default())
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(20))
        .build();
    match agent
        .get(&url)
        .set("apikey", &cfg.service_key)
        .set("Authorization", &format!("Bearer {}", cfg.service_key))
        .call()
    {
        Ok(r) => {
            let status = r.status();
            if (200..300).contains(&status) {
                Ok(())
            } else {
                Err(format!(
                    "El proyecto respondió con estado {}. Verifica la URL y la clave.",
                    status
                ))
            }
        }
        Err(e) => Err(format!("No se pudo conectar con Supabase: {}", e)),
    }
}

#[tauri::command]
pub fn sync_status(db: State<Database>, manager: State<SyncManager>) -> Result<SyncStateView, String> {
    view(&db, &manager)
}

#[tauri::command]
pub async fn sync_configure(
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    input: SupabaseConfigInput,
) -> Result<SyncStateView, String> {
    db.licencia.validar()?;
    let url = input.url.trim().to_string();
    let key = input.service_key.trim().to_string();
    if url.is_empty() || key.is_empty() {
        return Err("La URL y la clave son obligatorias".to_string());
    }
    let es_local = url.starts_with("http://localhost")
        || url.starts_with("http://127.0.0.1")
        || url.starts_with("http://[::1]");
    if !url.starts_with("https://") && !es_local {
        return Err("La URL debe usar HTTPS (solo se permite HTTP en localhost)".to_string());
    }

    let test_cfg = SyncConfig {
        url: url.clone(),
        service_key: key.clone(),
        enabled: false,
        interval_secs: 0,
    };
    spawn_blocking(move || verify_connection(&test_cfg))
        .await
        .map_err(|e| e.to_string())??;

    // El lock se libera antes de `view()`: el Mutex no es reentrante y
    // `view()` vuelve a bloquearlo (deadlock que congelaba la app).
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        write_config(&conn, CONFIG_KEY_URL, &url)?;
        write_config(&conn, CONFIG_KEY_SERVICE, &key)?;
    }

    let mut cfg = manager.config();
    cfg.url = url;
    cfg.service_key = key;
    manager.reconfigure(cfg);
    view(&db, &manager)
}

#[tauri::command]
pub async fn sync_set_enabled(
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    enabled: bool,
) -> Result<SyncStateView, String> {
    db.licencia.validar()?;
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        write_config(&conn, CONFIG_KEY_ENABLED, if enabled { "true" } else { "false" })?;
    }

    let mut cfg = manager.config();
    cfg.enabled = enabled;
    manager.reconfigure(cfg);

    if enabled {
        let m = manager.inner().clone();
        let _ = spawn_blocking(move || m.sync_now())
            .await
            .map_err(|e| e.to_string())?;
    }
    view(&db, &manager)
}

#[tauri::command]
pub async fn sync_set_interval(
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    seconds: u64,
) -> Result<SyncStateView, String> {
    db.licencia.validar()?;
    if !(30..=3600).contains(&seconds) {
        return Err("El intervalo debe estar entre 30 y 3600 segundos".to_string());
    }
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        write_config(&conn, CONFIG_KEY_INTERVAL, &seconds.to_string())?;
    }

    let mut cfg = manager.config();
    cfg.interval_secs = seconds;
    manager.reconfigure(cfg);
    view(&db, &manager)
}

#[tauri::command]
pub async fn sync_now(manager: State<'_, SyncManager>) -> Result<SyncStatus, String> {
    let m = manager.inner().clone();
    spawn_blocking(move || m.sync_now())
        .await
        .map_err(|e| e.to_string())
}

/// Borra el historial (ventas, mermas, movimientos, cierres de día) del rango
/// `[desde, hasta)` (fechas `YYYY-MM-DD`) en la nube y en la app. La nube se
/// limpia primero; si algo falla no se toca la local.
#[tauri::command]
pub async fn sync_limpiar_historial(
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    desde: String,
    hasta: String,
) -> Result<String, String> {
    db.licencia.validar()?;
    let m = manager.inner().clone();
    spawn_blocking(move || m.limpiar_historial(&desde, &hasta))
        .await
        .map_err(|e| format!("Error interno: {}", e))?
}

#[tauri::command]
pub fn get_panel_url(db: State<Database>) -> Result<Option<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(read_config(&conn, CONFIG_KEY_PANEL_URL))
}

#[tauri::command]
pub fn set_panel_url(db: State<Database>, url: String) -> Result<(), String> {
    db.licencia.validar()?;
    let url = url.trim();
    if !url.is_empty()
        && !url.starts_with("https://")
        && !url.starts_with("http://localhost")
        && !url.starts_with("http://127.0.0.1")
    {
        return Err("La URL del panel debe usar HTTPS".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    write_config(&conn, CONFIG_KEY_PANEL_URL, url)
}

/// Verifica el PIN contra un hash bcrypt (`$2b$...`). Si el hash es
/// legacy (SHA-256 sin salt de versiones anteriores), se compara con SHA-256
/// y se devuelve `(true, true)` para que el llamador lo migre a bcrypt.
fn verify_pin_hash(pin: &str, stored: &str) -> Result<(bool, bool), String> {
    if stored.starts_with("$2") {
        verify(pin, stored).map(|ok| (ok, false)).map_err(|e| e.to_string())
    } else {
        // Legacy SHA-256: migrar a bcrypt si coincide.
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(pin.as_bytes());
        let input_hash = format!("{:x}", hasher.finalize());
        Ok((input_hash == stored, true))
    }
}

/// Guarda el PIN de consulta: hash bcrypt local + hash en Supabase (tabla consulta_pin).
/// Migración automática: si el hash almacenado es legacy SHA-256, se borra y se exige re-ingreso.
#[tauri::command]
pub async fn remote_set_pin(
    db: State<'_, Database>,
    manager: State<'_, SyncManager>,
    pin: String,
) -> Result<(), String> {
    db.licencia.validar()?;
    if pin.len() < 4 {
        return Err("El PIN debe tener al menos 4 dígitos".to_string());
    }
    if !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err("El PIN debe contener solo dígitos".to_string());
    }

    // Verificar si hay un hash legacy y validar migración
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let existing_hash: Option<String> = conn.query_row(
            "SELECT value FROM app_config WHERE key=?1",
            rusqlite::params![CONFIG_KEY_PIN_HASH],
            |row| row.get(0),
        ).ok();

        if let Some(stored_hash) = existing_hash {
            if !stored_hash.starts_with("$2") {
                // Hash legacy SHA-256: validar que el PIN proporcionado coincida
                let (ok, _legacy) = verify_pin_hash(&pin, &stored_hash)?;
                if !ok {
                    return Err("El PIN no coincide con el hash legacy almacenado. Contacte al administrador.".to_string());
                }
                // Coincide: se migrará a bcrypt abajo
            }
        }
    }

    // Hashear con bcrypt
    let bcrypt_hash = hash(&pin, DEFAULT_COST).map_err(|e| e.to_string())?;

    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        write_config(&conn, CONFIG_KEY_PIN_HASH, &bcrypt_hash)?;
        // Limpieza: nunca se guarda el PIN en texto plano. Se borra el
        // residuo de versiones anteriores si existiera.
        conn.execute(
            "DELETE FROM app_config WHERE key='consulta_pin_plain'",
            [],
        ).map_err(|e| e.to_string())?;
    }

    let cfg = manager.config();
    if cfg.url.trim().is_empty() || cfg.service_key.trim().is_empty() {
        return Ok(());
    }

    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let url = format!(
        "{}/rest/v1/consulta_pin?on_conflict=id",
        cfg.url.trim_end_matches('/')
    );
    let body = serde_json::json!([{
        "id": "current",
        "pin_hash": bcrypt_hash,
        "updated_at": now,
    }]);
    let key = cfg.service_key.clone();

    let result = spawn_blocking(move || {
        ureq::AgentBuilder::new()
            .resolver(TimeoutResolver::default())
            .timeout_connect(std::time::Duration::from_secs(8))
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .post(&url)
            .set("apikey", &key)
            .set("Authorization", &format!("Bearer {}", key))
            .set("Content-Type", "application/json")
            .set("Prefer", "resolution=merge-duplicates,return=minimal")
            .send_json(&body)
    })
    .await
    .map_err(|e| format!("Error interno: {}", e))?;

    match result {
        Ok(r) if (200..300).contains(&r.status()) => Ok(()),
        Ok(r) => Err(format!(
            "PIN guardado localmente, pero no se pudo subir a la nube (estado {}). Verifica el acceso online.",
            r.status()
        )),
        Err(e) => Err(format!(
            "PIN guardado localmente, pero no se pudo subir a la nube: {}. Reintenta cuando haya internet.",
            e
        )),
    }
}
