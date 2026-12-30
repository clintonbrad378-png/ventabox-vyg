mod applog;
mod archivos;
mod database;
mod commands;
mod excel;
mod fingerprint;
mod license;
mod pdf;
mod plan;
mod sync;
mod util;
mod vuelve_y_gana;

use database::Database;
use sync::{new_manager, spawn_scheduler};
use tauri::Manager;

use commands::lan::{spawn_auto_envio, LanServerState};

#[cfg(mobile)]
fn puente_bt() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("impresora_bt")
        .setup(|app, api| {
            let handle = api.register_android_plugin(
                "com.jrr.ventaboxinventory",
                "ImpresoraBtPlugin",
            )?;
            app.manage(commands::escpos::MotorBt { puente: Some(handle) });
            Ok(())
        })
        .build()
}

#[cfg(not(mobile))]
fn puente_bt() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("impresora_bt")
        .setup(|app, _api| {
            app.manage(commands::escpos::MotorBt { puente: None });
            Ok(())
        })
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(puente_bt())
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
            let sync_manager = new_manager(app_dir, &db);
            spawn_scheduler(sync_manager.clone());
            app.manage(db);
            app.manage(sync_manager);
            app.manage(LanServerState::default());
            app.manage(vuelve_y_gana::sesion::SesionDuenoVyg::default());
            // Envío automático de ventas por WiFi (al conectar o por periodo).
            spawn_auto_envio(app.handle().clone());
            // Respaldo automático periódico de la base de datos.
            commands::backup::spawn_auto_backup(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::products::listar_productos,
            commands::products::crear_producto,
            commands::products::editar_producto,
            commands::products::eliminar_producto,
            commands::products::descontinuar_sin_stock,
            commands::products::listar_categorias,
            commands::unidades::listar_unidades_medida,
            commands::unidades::crear_unidad_medida,
            commands::medios::listar_medios,
            commands::medios::crear_medio,
            commands::medios::editar_medio,
            commands::medios::eliminar_medio,
            commands::medios::marcar_medio_comprado,
            commands::medios::desmarcar_medio_comprado,
            commands::medios::total_medios,
            commands::inventory::listar_inventario_general_disponible,
            commands::inventory::listar_inventario_tienda,
            commands::inventory::transferir_a_tienda,
            commands::inventory::crear_producto_y_transferir_a_tienda,
            commands::inventory::ajustar_stock_tienda,
            commands::inventory::entrar_producto,
            commands::inventory::entrar_a_tienda,
            commands::inventory::eliminar_de_tienda,
            commands::inventory::descontinuar_sin_stock_tienda,
            commands::sales::crear_venta,
            commands::sales::deshacer_venta,
            commands::sales::cobrar_venta_credito,
            commands::sales::listar_ventas_credito,
            commands::sales::editar_venta_credito,
            commands::sales::cancelar_venta_credito,
            commands::movements::listar_movimientos,
            commands::movements::limpiar_movimientos,
            commands::movements::deshacer_movimiento,
            commands::history::listar_resumen_dias,
            commands::history::listar_ventas_del_dia,
            commands::history::listar_ventas_hoy,
            commands::history::limpiar_historial_ventas,
            commands::history::resumen_caja,
            commands::history::existencias_dia,
            commands::dashboard::obtener_dashboard,
            commands::dashboard::resetear_ventas_dia,
            commands::dashboard::cerrar_dia,
            commands::reports::obtener_reporte,
            commands::license::obtener_fingerprint,
            commands::license::obtener_estado_licencia,
            commands::license::activar_licencia,
            commands::license::generar_licencia_demo,
            commands::license::estado_cajas,
            commands::error_log::registrar_error_app,
            commands::error_log::obtener_errores_recientes,
            commands::warehouses::listar_almacenes,
            commands::warehouses::crear_almacen,
            commands::warehouses::activar_almacen_plan,
            commands::warehouses::eliminar_almacen,
            commands::warehouses::listar_inventario_almacen,
            commands::warehouses::resumen_diario_almacen,
            commands::warehouses::transferir_desde_almacen,
            commands::warehouses::transferir_desde_almacen_a_negocio,
            commands::warehouses::entrar_a_almacen,
            commands::warehouses::listar_productos_para_almacen,
            commands::warehouses::crear_producto_en_almacen,
            commands::warehouses::eliminar_producto_de_almacen,
            commands::warehouses::descontinuar_sin_stock_almacen,
            commands::settings::get_password_enabled,
            commands::settings::set_password_enabled,
            commands::settings::has_password,
            commands::settings::set_password,
            commands::settings::verify_password,
            commands::settings::get_tarjeta_codigo,
            commands::settings::set_tarjeta_codigo,
            commands::settings::get_transferencia_limite,
            commands::settings::set_transferencia_limite,
            commands::settings::get_business_name,
            commands::settings::set_business_name,
            commands::settings::get_ticket_logo,
            commands::settings::set_ticket_logo,
            commands::settings::get_print_width,
            commands::settings::set_print_width,
            commands::settings::obtener_config_pagos,
            commands::settings::guardar_config_pagos,
            commands::settings::obtener_config_moneda,
            commands::settings::guardar_config_moneda,
            commands::pdf::exportar_pdf,
            commands::excel::exportar_excel,
            commands::escpos::imprimir_ticket_escpos,
            commands::escpos::probar_impresora_escpos,
            commands::escpos::get_ticket_printer,
            commands::escpos::set_ticket_printer,
            commands::escpos::set_ticket_printer_bt,
            commands::escpos::ble_listar_impresoras,
            commands::backup::crear_respaldo,
            commands::backup::restaurar_respaldo,
            commands::backup::obtener_config_respaldo_auto,
            commands::backup::guardar_config_respaldo_auto,
            commands::backup::crear_respaldo_auto_ahora,
            commands::backup::listar_respaldos_auto,
            commands::backup::eliminar_respaldo_auto,
            commands::backup::restaurar_respaldo_auto,
            commands::clientes::listar_clientes,
            commands::clientes::crear_cliente,
            commands::clientes::editar_cliente,
            commands::clientes::eliminar_cliente,
            commands::caja::estado_caja,
            commands::caja::abrir_caja,
            commands::caja::registrar_movimiento_caja,
            commands::caja::cerrar_caja,
            commands::caja::listar_sesiones_caja,
            commands::waste::registrar_merma,
            commands::waste::listar_mermas,
            commands::import::importar_productos,
            commands::qr_image::save_qr_image,
            commands::qr_image::get_qr_image,
            commands::qr_image::delete_qr_image,
            commands::sync::sync_status,
            commands::sync::sync_configure,
            commands::sync::sync_set_enabled,
            commands::sync::sync_set_interval,
            commands::sync::sync_now,
            commands::sync::sync_limpiar_historial,
            commands::sync::remote_set_pin,
            commands::sync::get_panel_url,
            commands::sync::set_panel_url,
            commands::expenses::crear_gasto,
            commands::expenses::editar_gasto,
            commands::expenses::eliminar_gasto,
            commands::expenses::listar_gastos,
            commands::expenses::obtener_resumen_gastos,
            commands::expenses::obtener_gastos_recurrentes_activos,
            commands::expenses::generar_gastos_recurrentes_mes,
            commands::expenses::obtener_ganancia_neta_periodo,
            commands::expenses::obtener_evolucion_mensual,
            commands::expenses::toggle_incluir_en_calculo_gasto,
            commands::expenses::toggle_incluir_en_calculo_merma,
            commands::cadena::listar_negocios,
            commands::cadena::crear_negocio,
            commands::cadena::activar_negocio_plan,
            commands::cadena::editar_negocio,
            commands::cadena::eliminar_negocio,
            commands::cadena::listar_inventario_negocio,
            commands::cadena::transferir_a_negocio,
            commands::cadena::entrar_a_negocio,
            commands::cadena::eliminar_producto_de_negocio,
            commands::cadena::descontinuar_sin_stock_negocio,
            commands::cadena::registrar_venta_negocio,
            commands::cadena::listar_ventas_negocio,
            commands::cadena::deshacer_venta_negocio,
            commands::cadena::editar_venta_negocio,
            commands::cadena::registrar_gasto_negocio,
            commands::cadena::listar_gastos_negocio,
            commands::cadena::eliminar_gasto_negocio,
            commands::cadena::registrar_merma_negocio,
            commands::cadena::listar_mermas_negocio,
            commands::cadena::eliminar_merma_negocio,
            commands::cadena::obtener_config_negocio,
            commands::cadena::guardar_config_negocio,
            commands::cadena::obtener_resumen_pagos_negocio,
            commands::cadena::obtener_resumen_gastos_negocio,
            commands::cadena::obtener_evolucion_mensual_negocio,
            commands::cadena::obtener_analitica_cadena,
            commands::cadena::obtener_top_productos_negocio,
            commands::cadena::obtener_dashboard_cadena,
            commands::access::listar_usuarios,
            commands::access::crear_usuario,
            commands::access::editar_usuario,
            commands::access::establecer_pin_usuario,
            commands::access::eliminar_usuario,
            commands::access::verificar_pin_usuario,
            commands::access::obtener_permisos_usuario,
            commands::access::guardar_permisos_usuario,
            commands::access::obtener_accesos_usuario,
            commands::empleados::listar_empleados,
            commands::empleados::crear_empleado,
            commands::empleados::editar_empleado,
            commands::empleados::eliminar_empleado,
            commands::empleados::generar_salarios_mes,
            commands::empleados::resumen_salarios,
            commands::empleados::listar_salarios_periodo,
            commands::distribuidores::listar_distribuidores,
            commands::distribuidores::crear_distribuidor,
            commands::distribuidores::editar_distribuidor,
            commands::distribuidores::eliminar_distribuidor,
            commands::distribuidores::catalogo_distribuidor,
            commands::distribuidores::registrar_compra,
            commands::distribuidores::historial_compras,
            commands::distribuidores::ranking_distribuidores,
            commands::pricing::get_ponderar_costo,
            commands::pricing::set_ponderar_costo,
            commands::pricing::recalcular_costos_ponderados,
            commands::pricing::historial_costos,
            commands::lan::lan_servidor_iniciar,
            commands::lan::lan_servidor_detener,
            commands::lan::lan_servidor_estado,
            commands::lan::lan_guardar_servidor,
            commands::lan::lan_obtener_servidor,
            commands::lan::lan_probar_conexion,
            commands::lan::lan_enviar_ventas,
            commands::lan::lan_ventas_pendientes,
            commands::lan::lan_sincronizar_catalogo,
            commands::lan::lan_descubrir_servidor,
            commands::lan::lan_dispositivos_conectados,
            commands::lan::lan_listar_puntos,
            commands::lan::lan_asignar_punto,
            commands::lan::activar_wifi_punto_plan,
            commands::lan::lan_eliminar_punto,
            commands::lan::lan_obtener_auto,
            commands::lan::lan_guardar_auto,
            vuelve_y_gana::comandos::vyg_iniciar_sesion_dueno,
            vuelve_y_gana::comandos::vyg_cerrar_sesion_dueno,
            vuelve_y_gana::comandos::vyg_estado_sesion_dueno,
            vuelve_y_gana::comandos::vyg_obtener_minisecciones_usuario,
            vuelve_y_gana::comandos::vyg_guardar_minisecciones_usuario,
            vuelve_y_gana::comandos::vyg_obtener_config_modulo,
            vuelve_y_gana::comandos::vyg_configurar_modulo,
            vuelve_y_gana::comandos::vyg_buscar_cliente,
            vuelve_y_gana::comandos::vyg_registrar_cliente,
            vuelve_y_gana::comandos::vyg_listar_clientes,
            vuelve_y_gana::comandos::vyg_listar_premios,
            vuelve_y_gana::comandos::vyg_activar_premio,
            vuelve_y_gana::comandos::vyg_canjear,
            vuelve_y_gana::comandos::vyg_buscar_clientes_por_nombre,
            vuelve_y_gana::comandos::vyg_editar_cliente,
            vuelve_y_gana::comandos::vyg_corregir_puntos,
            vuelve_y_gana::comandos::vyg_listar_avisos_pendientes,
            vuelve_y_gana::comandos::vyg_resolver_aviso,
            vuelve_y_gana::comandos::vyg_marcar_producto_sin_puntos,
            vuelve_y_gana::comandos::vyg_quitar_producto_sin_puntos,
            vuelve_y_gana::comandos::vyg_listar_productos_sin_puntos,
            vuelve_y_gana::comandos::vyg_listar_clientes_por_vencer,
            vuelve_y_gana::comandos::vyg_obtener_panel,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("No se pudo iniciar VentaBox: {}", error);
            std::process::exit(1);
        });
}
