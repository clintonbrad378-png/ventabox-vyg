//! Comandos Tauri que expone el backend al frontend.

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};
use zeroize::Zeroizing;

use crate::history::{self, EntradaHistorial};
use crate::keys::{self, EstadoClave, KeyState};
use crate::license::{self, LicenciaEmitida, ResultadoValidacion, VENTABOX_PUBLIC_KEY_B64};

fn app_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos de la app: {}", e))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear el directorio de datos: {}", e))?;
    Ok(dir)
}

#[tauri::command]
pub fn estado_clave(app: AppHandle, state: State<'_, KeyState>) -> Result<EstadoClave, String> {
    let dir = app_dir(&app)?;
    keys::estado(&dir, &state)
}

#[tauri::command]
pub fn importar_clave(
    app: AppHandle,
    state: State<'_, KeyState>,
    seed_b64: String,
    pin: String,
    reemplazar: bool,
) -> Result<EstadoClave, String> {
    let dir = app_dir(&app)?;
    keys::importar(&dir, &state, &seed_b64, &pin, reemplazar)?;
    keys::estado(&dir, &state)
}

#[tauri::command]
pub fn desbloquear(
    app: AppHandle,
    state: State<'_, KeyState>,
    pin: String,
) -> Result<EstadoClave, String> {
    let dir = app_dir(&app)?;
    keys::desbloquear(&dir, &state, &pin)?;
    keys::estado(&dir, &state)
}

#[tauri::command]
pub fn bloquear(app: AppHandle, state: State<'_, KeyState>) -> Result<EstadoClave, String> {
    state.bloquear();
    let dir = app_dir(&app)?;
    keys::estado(&dir, &state)
}

#[tauri::command]
pub fn cambiar_pin(
    app: AppHandle,
    state: State<'_, KeyState>,
    pin_actual: String,
    pin_nuevo: String,
) -> Result<EstadoClave, String> {
    let dir = app_dir(&app)?;
    keys::cambiar_pin(&dir, &state, &pin_actual, &pin_nuevo)?;
    keys::estado(&dir, &state)
}

#[tauri::command]
pub fn borrar_clave(
    app: AppHandle,
    state: State<'_, KeyState>,
    pin: String,
) -> Result<EstadoClave, String> {
    let dir = app_dir(&app)?;
    keys::borrar(&dir, &state, &pin)?;
    keys::estado(&dir, &state)
}

/// Emite una licencia firmada y la guarda en el historial local.
#[tauri::command]
pub fn crear_licencia(
    app: AppHandle,
    state: State<'_, KeyState>,
    cliente: String,
    fingerprint: String,
    dias: u32,
    plan: Option<String>,
    cajas_extra: Option<u32>,
) -> Result<LicenciaEmitida, String> {
    let dir = app_dir(&app)?;
    let seed = Zeroizing::new(state.seed_actual()?);
    let plan = license::PlanLicencia::parse(plan.as_deref().unwrap_or("basico"))?;
    let cajas_extra = cajas_extra.unwrap_or(0);
    let emitida =
        license::crear_licencia_con_plan(&cliente, &fingerprint, dias, &seed, plan, cajas_extra)?;
    if let Err(e) = history::agregar(&dir, &emitida, dias) {
        // El historial es una comodidad: si falla, la licencia ya es válida.
        eprintln!("[licencias] no se pudo guardar en el historial: {}", e);
    }
    Ok(emitida)
}

/// Verifica firma, formato y vigencia de un `.lic`. Usa la clave pública de la
/// clave importada o, si todavía no hay ninguna, la de VentaBox actual.
#[tauri::command]
pub fn validar_licencia(
    app: AppHandle,
    state: State<'_, KeyState>,
    contenido: String,
) -> Result<ResultadoValidacion, String> {
    let dir = app_dir(&app)?;
    let estado = keys::estado(&dir, &state)?;
    let public_key = estado
        .public_key_b64
        .unwrap_or_else(|| VENTABOX_PUBLIC_KEY_B64.to_string());
    Ok(license::validar_licencia(&contenido, &public_key))
}

#[tauri::command]
pub fn listar_historial(app: AppHandle) -> Result<Vec<EntradaHistorial>, String> {
    Ok(history::listar(&app_dir(&app)?))
}

#[tauri::command]
pub fn borrar_historial(app: AppHandle, id: String) -> Result<(), String> {
    history::borrar(&app_dir(&app)?, &id)
}
