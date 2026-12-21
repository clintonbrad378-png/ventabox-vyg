use std::path::PathBuf;

use crate::applog;
use tauri::AppHandle;
use tauri::Manager;

/// Graba un error capturado en el frontend (React, IPC…) en `errores.log`,
/// para que ningún error quede solo en la consola del navegador.
#[tauri::command]
pub fn registrar_error_app(app: AppHandle, origen: String, mensaje: String) {
    let app_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let origen = origen.trim();
    let categoria = if origen.is_empty() {
        "APP".to_string()
    } else {
        format!("APP/{}", origen)
    };
    applog::registrar_error(&app_dir, &categoria, &mensaje);
}

/// Últimos errores registrados (los más recientes primero), para mostrarlos
/// en Configuración > Licencia.
#[tauri::command]
pub fn obtener_errores_recientes(app: AppHandle, limite: Option<usize>) -> Vec<String> {
    let app_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let limite = limite.unwrap_or(30).min(200);
    applog::leer_recientes(&app_dir, limite)
}
