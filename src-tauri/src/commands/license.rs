use std::fs;
use std::path::{Path, PathBuf};

use crate::database::Database;
use crate::fingerprint::get_fingerprint;
use crate::license::{
    LicenseData, default_demo_path, default_licencia_path, demo_disponible, dias_restantes,
    error_to_string, generar_demo, validar_licencia,
};
use tauri::AppHandle;
use tauri::Manager;
use tauri::State;

#[derive(serde::Serialize)]
pub struct LicenseState {
    pub activa: bool,
    pub cliente: Option<String>,
    pub emitida: Option<String>,
    pub expira: Option<String>,
    pub dias_restantes: Option<i64>,
    pub es_demo: bool,
    pub demo_disponible: bool,
    pub error: Option<String>,
}

fn estado_ok(data: &LicenseData, app_dir: &Path) -> LicenseState {
    LicenseState {
        activa: true,
        cliente: Some(data.cliente.clone()),
        emitida: Some(data.emitida.clone()),
        expira: Some(data.expira.clone()),
        dias_restantes: dias_restantes(&data.expira),
        es_demo: data.fingerprint_method.as_deref() == Some("demo"),
        demo_disponible: demo_disponible(app_dir),
        error: None,
    }
}

fn estado_error(app_dir: &Path, error: String) -> LicenseState {
    LicenseState {
        activa: false,
        cliente: None,
        emitida: None,
        expira: None,
        dias_restantes: None,
        es_demo: false,
        demo_disponible: demo_disponible(app_dir),
        error: Some(error),
    }
}

fn dir_datos(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos: {}", e))
}

#[tauri::command]
pub fn obtener_fingerprint() -> Result<String, String> {
    get_fingerprint()
}

#[tauri::command]
pub fn obtener_estado_licencia(app: AppHandle, db: State<Database>) -> LicenseState {
    let app_dir = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
    match db.licencia.validar() {
        Ok(data) => estado_ok(&data, &app_dir),
        Err(e) => estado_error(&app_dir, e),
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

            // Si el usuario elige la licencia que ya está instalada, copiarla
            // sobre sí misma podría truncarla. En ese caso se omite la copia.
            let misma_ruta = match (fs::canonicalize(&ruta), fs::canonicalize(&destino)) {
                (Ok(origen), Ok(destino)) => origen == destino,
                _ => false,
            };
            if !misma_ruta {
                // Se lee primero y se escribe en un temporal para no destruir
                // la licencia vigente si la copia falla a mitad de camino.
                let contenido = fs::read(&ruta)
                    .map_err(|e| format!("No se pudo leer la licencia: {}", e))?;
                let temporal = destino.with_extension("lic.tmp");
                fs::write(&temporal, contenido)
                    .map_err(|e| format!("No se pudo escribir la licencia: {}", e))?;
                if fs::rename(&temporal, &destino).is_err() {
                    // Windows no reemplaza un archivo existente con rename.
                    let _ = fs::remove_file(&destino);
                    fs::rename(&temporal, &destino).map_err(|e| {
                        let _ = fs::remove_file(&temporal);
                        format!("No se pudo instalar la licencia: {}", e)
                    })?;
                }
            }

            // La licencia real reemplaza a la demo (si existía).
            // La marca de demo usada se conserva: la prueba sigue siendo una sola vez.
            let _ = fs::remove_file(default_demo_path(destino.parent().unwrap_or(Path::new("."))));

            db.licencia.invalidar();

            let estado = estado_ok(&data, destino.parent().unwrap_or(Path::new(".")));
            Ok(estado)
        }
        Err(e) => {
            let app_dir = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
            Ok(estado_error(&app_dir, error_to_string(e)))
        }
    }
}

/// Genera la licencia demo de 7 días atada a este equipo (una sola vez).
/// No requiere archivo externo: es para pruebas sin pedirte una licencia.
#[tauri::command]
pub fn generar_licencia_demo(app: AppHandle, db: State<Database>) -> Result<LicenseState, String> {
    let app_dir = dir_datos(&app)?;
    match generar_demo(&app_dir) {
        Ok(data) => {
            db.licencia.invalidar();
            Ok(estado_ok(&data, &app_dir))
        }
        Err(e) => Ok(estado_error(&app_dir, error_to_string(e))),
    }
}

fn get_licencia_path(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = dir_datos(app)?;
    Ok(default_licencia_path(&app_dir))
}
