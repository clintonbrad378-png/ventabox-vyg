use std::fs;
use std::path::PathBuf;

use crate::fingerprint::get_fingerprint;
use crate::license::{validar_licencia, LicenseError};
use tauri::AppHandle;
use tauri::Manager;

#[derive(serde::Serialize)]
pub struct LicenseState {
    pub activa: bool,
    pub cliente: Option<String>,
    pub expira: Option<String>,
    pub error: Option<String>,
}

#[tauri::command]
pub fn obtener_fingerprint() -> Result<String, String> {
    get_fingerprint()
}

#[tauri::command]
pub fn obtener_estado_licencia(app: AppHandle) -> LicenseState {
    match get_licencia_path(&app) {
        Ok(path) => match validar_licencia(path.to_str().unwrap_or("")) {
            Ok(data) => LicenseState {
                activa: true,
                cliente: Some(data.cliente),
                expira: Some(data.expira),
                error: None,
            },
            Err(e) => LicenseState {
                activa: false,
                cliente: None,
                expira: None,
                error: Some(error_to_string(e)),
            },
        },
        Err(e) => LicenseState {
            activa: false,
            cliente: None,
            expira: None,
            error: Some(e),
        },
    }
}

#[tauri::command]
pub fn activar_licencia(app: AppHandle, ruta: String) -> Result<LicenseState, String> {
    match validar_licencia(&ruta) {
        Ok(data) => {
            let destino = get_licencia_path(&app)
                .map_err(|e| format!("No se pudo determinar la ruta de licencia: {}", e))?;
            if let Some(parent) = destino.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("No se pudo crear directorio: {}", e))?;
            }
            fs::copy(&ruta, &destino)
                .map_err(|e| format!("No se pudo copiar la licencia: {}", e))?;

            Ok(LicenseState {
                activa: true,
                cliente: Some(data.cliente),
                expira: Some(data.expira),
                error: None,
            })
        }
        Err(e) => Ok(LicenseState {
            activa: false,
            cliente: None,
            expira: None,
            error: Some(error_to_string(e)),
        }),
    }
}

fn get_licencia_path(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = app.path().app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos: {}", e))?;
    Ok(app_dir.join("licencia.lic"))
}

fn error_to_string(e: LicenseError) -> String {
    match e {
        LicenseError::ArchivoNoEncontrado => "No se encontró archivo de licencia".into(),
        LicenseError::FormatoInvalido => "El archivo de licencia tiene un formato inválido".into(),
        LicenseError::FirmaInvalida => "La firma de la licencia no es válida".into(),
        LicenseError::FingerprintNoCoincide => "Esta licencia no corresponde a este equipo".into(),
        LicenseError::Expirada => "La licencia ha expirado".into(),
        LicenseError::ClavePublicaInvalida => "Error interno: clave pública inválida".into(),
        LicenseError::FingerprintNoObtenido => "No se pudo obtener el identificador del equipo".into(),
    }
}
