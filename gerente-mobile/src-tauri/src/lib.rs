mod applog;
mod archivos;
mod database;
mod commands;
mod fingerprint;
mod fotos;
mod license;
mod plan;
mod sync;
mod sync_ops;
mod util;

use commands::lan;
use database::Database;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            let app_dir = app.path().app_data_dir()?;
            // fingerprint.rs necesita saber dónde persistir el id del equipo
            // cuando no hay identificadores de hardware (Android y algunos
            // equipos Linux/contenedores). Se exporta antes de crear la BD.
            std::env::set_var("VENTABOX_DATA_DIR", &app_dir);
            let db = Database::new(app_dir.clone()).map_err(|e| {
                applog::registrar_error(
                    &app_dir,
                    "APP",
                    &format!("No se pudo inicializar la base de datos al arrancar: {}", e),
                );
                e
            })?;
            // Snapshot del stock de tienda al inicio del día (Mi Caja >
            // Existencias del día). Idempotente: solo inserta si falta.
            db.with_transaction(commands::history::capturar_inicio_dia)?;
            // Fotos de producto: tabla local del dispositivo (nunca viaja por WiFi).
            {
                let conn = db
                    .conn
                    .lock()
                    .map_err(|_| "No se pudo bloquear la base de datos".to_string())?;
                fotos::asegurar_tabla(&conn)?;
                sync_ops::asegurar_tablas(&conn)?;
            }
            app.manage(db);
            // Envío automático por WiFi (al reconectar o por periodo).
            lan::spawn_auto_envio(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::products::listar_categorias,
            commands::inventory::listar_inventario_tienda,
            commands::sales::crear_venta,
            commands::sales::deshacer_venta,
            commands::sales::cobrar_venta_credito,
            commands::sales::listar_ventas_credito,
            commands::sales::editar_venta_credito,
            commands::sales::cancelar_venta_credito,
            commands::clientes::listar_clientes,
            commands::clientes::crear_cliente,
            commands::clientes::editar_cliente,
            commands::clientes::eliminar_cliente,
            commands::caja::estado_caja,
            commands::caja::abrir_caja,
            commands::caja::registrar_movimiento_caja,
            commands::caja::cerrar_caja,
            commands::caja::listar_sesiones_caja,
            commands::history::resumen_caja,
            commands::history::existencias_dia,
            commands::settings::get_password_enabled,
            commands::settings::has_password,
            commands::settings::verify_password,
            commands::settings::get_business_name,
            commands::settings::get_transferencia_limite,
            commands::settings::obtener_config_pagos,
            commands::settings::obtener_config_moneda,
            commands::access::listar_usuarios,
            commands::access::verificar_pin_usuario,
            commands::access::obtener_accesos_usuario,
            commands::license::obtener_fingerprint,
            commands::license::obtener_estado_licencia,
            commands::license::activar_licencia,
            commands::license::generar_licencia_demo,
            commands::error_log::registrar_error_app,
            commands::error_log::obtener_errores_recientes,
            fotos::guardar_foto_producto,
            fotos::listar_fotos_productos,
            fotos::eliminar_foto_producto,
            fotos::resumen_fotos,
            commands::lan::lan_descubrir_servidor,
            commands::lan::lan_guardar_servidor,
            commands::lan::lan_obtener_servidor,
            commands::lan::lan_probar_conexion,
            commands::lan::lan_enviar_ventas,
            commands::lan::lan_ventas_pendientes,
            commands::lan::lan_sincronizar_catalogo,
            commands::lan::lan_obtener_auto,
            commands::lan::lan_guardar_auto,
            sync_ops::encolar_op,
            sync_ops::listar_ops_pendientes,
            sync_ops::descartar_op,
            sync_ops::aplicar_estado,
            sync_ops::estado_espejo,
            commands::lan::lan_sincronizar_estado,
            commands::lan::lan_enviar_ops,
            commands::lan::lan_operar_caja,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("No se pudo iniciar VentaBox Gerente: {}", error);
            std::process::exit(1);
        });
}
