mod commands;
mod history;
mod keys;
mod license;

use keys::KeyState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init());

    // El plugin de cámara solo existe en Android/iOS (en escritorio ni se
    // registra; el frontend oculta el botón de escaneo).
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());

    builder
        .manage(KeyState::default())
        .invoke_handler(tauri::generate_handler![
            commands::estado_clave,
            commands::importar_clave,
            commands::desbloquear,
            commands::bloquear,
            commands::cambiar_pin,
            commands::borrar_clave,
            commands::crear_licencia,
            commands::validar_licencia,
            commands::listar_historial,
            commands::borrar_historial,
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar VentaBox Licencias");
}
