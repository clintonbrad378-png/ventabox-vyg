use std::fs;
use std::path::PathBuf;

use crate::database::Database;
use crate::fingerprint::get_fingerprint;
use crate::license::{default_licencia_path, error_to_string, validar_licencia};
use tauri::AppHandle;
use tauri::Manager;
use tauri::State;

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
pub fn obtener_estado_licencia(db: State<Database>) -> LicenseState {
    match db.licencia.validar() {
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
            error: Some(e),
        },
    }
}

#[tauri::command]
pub fn activar_licencia(app: AppHandle, db: State<Database>, ruta: String) -> Result<LicenseState, String> {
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

            db.licencia.invalidar();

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
    Ok(default_licencia_path(&app_dir))
}
