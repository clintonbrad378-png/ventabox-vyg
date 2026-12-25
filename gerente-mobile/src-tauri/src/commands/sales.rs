use chrono::Local;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::commands::settings;
use crate::util::r2;

/// Metadatos del pago guardados en la venta / abono: método específico
/// (Transfermóvil, EnZona, MLC, Zelle...), referencia, comisión y conversión
/// a moneda extranjera cuando aplica.
struct PagoMetadata {
    metodo_pago: String,
    referencia_pago: String,
    comision_pago: f64,
    moneda_pago: String,
    tasa_cambio: f64,
    monto_moneda_extranjera: f64,
}

impl PagoMetadata {
    fn vacio() -> Self {
        Self {
            metodo_pago: String::new(),
            referencia_pago: String::new(),
            comision_pago: 0.0,
            moneda_pago: String::new(),
            tasa_cambio: 0.0,
            monto_moneda_extranjera: 0.0,
        }
    }
}

fn resolver_datos_pago(
    conn: &rusqlite::Connection,
    modo_pago: &str,
    metodo_pago: Option<&str>,
    referencia_pago: Option<&str>,
    comision_pago: Option<f64>,
    monto_transferencia: f64,
) -> Result<PagoMetadata, String> {
    if modo_pago == "credito" {
        return Ok(PagoMetadata::vacio());
    }
    let config_moneda = settings::leer_config_moneda(conn)?;
    let config_pagos = settings::leer_config_pagos(conn)?;
    let base = config_moneda.moneda_base.to_uppercase();

    // Cobros solo en efectivo (o casos antiguos sin transferencia).
    if modo_pago == "efectivo" || monto_transferencia <= 0.005 {
        return Ok(PagoMetadata {
            metodo_pago: "efectivo".to_string(),
            referencia_pago: String::new(),
            comision_pago: 0.0,
            moneda_pago: base,
            tasa_cambio: 1.0,
            monto_moneda_extranjera: 0.0,
        });
    }

    let mut metodo = metodo_pago.unwrap_or("").trim().to_lowercase();
    if metodo.is_empty() {
        metodo = "transferencia".to_string();
    }
    if !["transferencia", "transfermovil", "enzona", "mlc", "zelle"].contains(&metodo.as_str()) {
        return Err("Método de pago inválido".to_string());
    }

    let referencia = referencia_pago.unwrap_or("").trim().to_string();
    if referencia.chars().count() > 120 {
        return Err("La referencia de pago no puede superar 120 caracteres".to_string());
    }
    if metodo != "transferencia" && referencia.is_empty() {
        return Err("La referencia del pago es obligatoria para este método".to_string());
    }

    let comision = match comision_pago {
        Some(valor) => {
            if !valor.is_finite() || valor < 0.0 {
                return Err("La comisión no puede ser negativa".to_string());
            }
            r2(valor)
        }
        None => {
            let pct = settings::comision_metodo(&config_pagos, &metodo);
            r2(monto_transferencia * pct / 100.0)
        }
    };

    let moneda_metodo = match metodo.as_str() {
        "mlc" => "MLC",
        "zelle" => "USD",
        _ => base.as_str(),
    };
    let (moneda_pago, tasa_cambio, monto_moneda_extranjera) =
        if moneda_metodo.eq_ignore_ascii_case(&base) {
            (base.clone(), 1.0, 0.0)
        } else {
            let tasa = settings::tasa_para_moneda(&config_moneda, moneda_metodo);
            if !(tasa > 0.0) || !tasa.is_finite() {
                return Err(format!(
                    "Configura la tasa de cambio de {} en Ajustes",
                    moneda_metodo
                ));
            }
            (
                moneda_metodo.to_string(),
                tasa,
                r2(monto_transferencia / tasa),
            )
        };

    Ok(PagoMetadata {
        metodo_pago: metodo,
        referencia_pago: referencia,
        comision_pago: comision,
        moneda_pago,
        tasa_cambio,
        monto_moneda_extranjera,
    })
}

/// Devuelve unidades al stock de tienda conservando el precio de venta real
/// de la operación. Si la fila desapareció, la recrea con ese precio (antes se
/// usaba `products.precio_unitario`, que es el COSTO, como precio de venta).
pub(crate) fn restaurar_stock_tienda(
    conn: &rusqlite::Connection,
    product_id: i64,
    cantidad: f64,
    precio_venta: f64,
    now: &str,
) -> Result<bool, String> {
    let updated = conn
        .execute(
            "UPDATE store_inventory SET cantidad = cantidad + ?1, updated_at = ?2 WHERE product_id = ?3",
            rusqlite::params![cantidad, now, product_id],
        )
        .map_err(|e| e.to_string())?;
    if updated > 0 {
        return Ok(true);
    }
    let inserted = conn
        .execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
             SELECT ?1, ?2, 0, ?3, COALESCE(p.unidad_medida, 'Unidades'), ?4, ''
             FROM products p WHERE p.id = ?1",
            rusqlite::params![product_id, cantidad, precio_venta, now],
        )
        .map_err(|e| e.to_string())?;
    Ok(inserted > 0)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Sale {
    pub id: i64,
    pub total: f64,
    pub dependiente: String,
    pub created_at: String,
    pub modo_pago: String,
    pub monto_transferencia: f64,
    pub monto_efectivo: f64,
    #[serde(default)]
    pub metodo_pago: String,
    #[serde(default)]
    pub referencia_pago: String,
    #[serde(default)]
    pub comision_pago: f64,
    #[serde(default)]
    pub moneda_pago: String,
    #[serde(default)]
    pub tasa_cambio: f64,
    #[serde(default)]
    pub monto_moneda_extranjera: f64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SaleItem {
    pub id: i64,
    pub sale_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub precio_unitario: f64,
    pub subtotal: f64,
    pub precio_costo: f64,
    pub ganancia: f64,
}

#[derive(Debug, Deserialize)]
pub struct CartItem {
    pub product_id: i64,
    pub cantidad: f64,
}

#[derive(Debug, Deserialize)]
pub struct SaleInput {
    pub items: Vec<CartItem>,
    pub dependiente: Option<String>,
    pub modo_pago: Option<String>,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
    pub cliente: Option<String>,
    #[serde(default)]
    pub cliente_id: Option<i64>,
    #[serde(default)]
    pub metodo_pago: Option<String>,
    #[serde(default)]
    pub referencia_pago: Option<String>,
    #[serde(default)]
    pub comision_pago: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct SaleResult {
    pub sale: Sale,
    pub items: Vec<SaleItem>,
}

fn validar_items_venta(items: &[CartItem]) -> Result<(), String> {
    if items.is_empty() {
        return Err("El carrito está vacío".to_string());
    }
    let mut productos_vistos = std::collections::HashSet::new();
    for item in items {
        if !productos_vistos.insert(item.product_id) {
            return Err(format!(
                "El producto #{} aparece duplicado en la venta",
                item.product_id
            ));
        }
    }
    Ok(())
}

#[tauri::command]
pub fn crear_venta(db: State<Database>, input: SaleInput) -> Result<SaleResult, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| crear_venta_en(conn, input))
}

fn crear_venta_en(conn: &rusqlite::Connection, input: SaleInput) -> Result<SaleResult, String> {
    validar_items_venta(&input.items)?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    crate::commands::history::capturar_inicio_dia(conn)?;
    let dependiente = input.dependiente.unwrap_or_default();
    let mut cliente = input.cliente.unwrap_or_default();
    let mut cliente_id = input.cliente_id;

    // En móviles las ventas entran a la cola de envío por WiFi hasta que
    // el gerente las reciba en la computadora (subida_lan = 0). En
    // escritorio el equipo solo recibe, así que quedan marcadas como
    // enviadas (1) para no ensuciar la cola.
    #[cfg(mobile)]
    let subida_lan = 0;
    #[cfg(not(mobile))]
    let subida_lan = 1;

    let mut total = 0.0;
    let mut sale_items_data: Vec<(i64, f64, f64, f64, f64, f64, String)> = Vec::new();

    for item in &input.items {
        let cantidad = r2(item.cantidad);
        if !(cantidad > 0.0) {
            return Err("La cantidad debe ser mayor a 0".to_string());
        }

        let (nombre, precio_costo, precio_venta, stock_actual, um): (String, f64, f64, f64, String) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, COALESCE(si.precio_venta, p.precio_unitario),
                    COALESCE(si.cantidad, 0), COALESCE(si.unidad_medida, p.unidad_medida)
             FROM products p
             LEFT JOIN store_inventory si ON si.product_id = p.id
             WHERE p.id=?1",
            rusqlite::params![item.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).map_err(|_| format!("Producto con ID {} no encontrado", item.product_id))?;

        if stock_actual < cantidad {
            return Err(format!("Stock insuficiente de '{}': disponible {} {}, solicitado {}",
                nombre, stock_actual, um, cantidad));
        }

        let subtotal = r2(precio_venta * cantidad);
        let ganancia = r2((precio_venta - precio_costo) * cantidad);
        total = r2(total + subtotal);

        sale_items_data.push((item.product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia, nombre));
    }

    let modo_pago = input
        .modo_pago
        .unwrap_or_else(|| "efectivo".to_string())
        .trim()
        .to_lowercase();
    if !["efectivo", "transferencia", "mixto", "credito"].contains(&modo_pago.as_str()) {
        return Err("Modo de pago inválido".to_string());
    }

    let (monto_transferencia, monto_efectivo, estado) = if modo_pago == "credito" {
        // Resolver el cliente registrado (por id o por nombre) y validar
        // su límite de crédito antes de descontar stock.
        let revisar_limite = |conn: &rusqlite::Connection, cid: i64, limite: f64, nombre_cli: &str| -> Result<(), String> {
            if limite <= 0.0 {
                return Ok(());
            }
            let deuda: f64 = conn
                .query_row(
                    "SELECT COALESCE(SUM(total - COALESCE(monto_pagado,0)),0) FROM sales
                     WHERE cliente_id=?1 AND COALESCE(estado,'completada')='pendiente'",
                    rusqlite::params![cid],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if deuda + total > limite + 0.01 {
                return Err(format!(
                    "El cliente '{}' supera su límite de crédito (${:.2}). Deuda actual: ${:.2}, esta venta: ${:.2}",
                    nombre_cli, limite, deuda, total
                ));
            }
            Ok(())
        };

        if let Some(cid) = cliente_id {
            let info: Option<(String, f64)> = conn
                .query_row(
                    "SELECT nombre, COALESCE(limite_credito,0) FROM clientes WHERE id=?1 AND activo=1",
                    rusqlite::params![cid],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            let Some((nombre_cli, limite)) = info else {
                return Err("El cliente seleccionado no existe o está inactivo".to_string());
            };
            if cliente.trim().is_empty() {
                cliente = nombre_cli;
            }
            revisar_limite(conn, cid, limite, cliente.trim())?;
        } else if !cliente.trim().is_empty() {
            let existente: Option<(i64, f64)> = conn
                .query_row(
                    "SELECT id, COALESCE(limite_credito,0) FROM clientes
                     WHERE lower(nombre)=lower(?1) AND activo=1 LIMIT 1",
                    rusqlite::params![cliente.trim()],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            if let Some((cid, limite)) = existente {
                cliente_id = Some(cid);
                revisar_limite(conn, cid, limite, cliente.trim())?;
            }
        }
        if cliente.trim().is_empty() {
            return Err("El nombre del cliente es obligatorio para ventas a crédito".to_string());
        }
        (0.0, 0.0, "pendiente")
    } else {
        let mut monto_transferencia = r2(input.monto_transferencia.unwrap_or(0.0).max(0.0));
        let mut monto_efectivo = r2(input.monto_efectivo.unwrap_or(0.0).max(0.0));

        if input.monto_transferencia.is_some_and(|v| v < 0.0)
            || input.monto_efectivo.is_some_and(|v| v < 0.0)
        {
            return Err("Los montos de pago no pueden ser negativos".to_string());
        }

        // Los clientes antiguos/LAN podían mandar 0 en ambos montos:
        // se completa el monto correspondiente al modo de pago.
        if monto_transferencia + monto_efectivo <= 0.005 {
            match modo_pago.as_str() {
                "efectivo" => monto_efectivo = total,
                "transferencia" => monto_transferencia = total,
                _ => {}
            }
        }
        let suma = r2(monto_transferencia + monto_efectivo);
        if (suma - total).abs() > 0.01 {
            return Err(format!(
                "Los montos de pago ({:.2}) no coinciden con el total ({:.2})",
                suma, total
            ));
        }
        (monto_transferencia, monto_efectivo, "completada")
    };

    let meta = resolver_datos_pago(
        conn,
        &modo_pago,
        input.metodo_pago.as_deref(),
        input.referencia_pago.as_deref(),
        input.comision_pago,
        monto_transferencia,
    )?;

    let cliente = cliente.trim().to_string();
    let monto_pagado_inicial = if modo_pago == "credito" { 0.0 } else { total };
    conn.execute(
        "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, cliente_id, monto_pagado,
            metodo_pago, referencia_pago, comision_pago, moneda_pago, tasa_cambio, monto_moneda_extranjera, created_at, subida_lan)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        rusqlite::params![
            total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, cliente_id, monto_pagado_inicial,
            meta.metodo_pago, meta.referencia_pago, meta.comision_pago, meta.moneda_pago, meta.tasa_cambio, meta.monto_moneda_extranjera,
            now, subida_lan
        ],
    ).map_err(|e| e.to_string())?;
    let sale_id = conn.last_insert_rowid();

    let mut items_result = Vec::new();

    for (product_id, cantidad, precio, subtotal, precio_costo, ganancia, nombre) in &sale_items_data {
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![sale_id, product_id, cantidad, precio, subtotal, precio_costo, ganancia],
        ).map_err(|e| e.to_string())?;

        let item_id = conn.last_insert_rowid();

        let stock_actualizado = conn.execute(
            "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
            rusqlite::params![cantidad, now, product_id],
        ).map_err(|e| e.to_string())?;
        if stock_actualizado != 1 {
            return Err(format!(
                "No se pudo descontar el stock del producto '{}' (#{})",
                nombre, product_id
            ));
        }

        // Se conserva la fila aunque quede en 0 para no perder precio de
        // venta, stock mínimo, unidad u origen. Los listados filtran > 0.

        let descripcion = if modo_pago == "credito" {
            format!("Venta a crédito #{}: se vendió {}x '{}' (ganancia: ${:.2}) - Cliente: {}", sale_id, cantidad, nombre, ganancia, cliente)
        } else {
            format!("Venta #{}: se vendió {}x '{}' (ganancia: ${:.2})", sale_id, cantidad, nombre, ganancia)
        };
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('sale', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                descripcion,
                product_id, cantidad, sale_id, now
            ],
        ).map_err(|e| e.to_string())?;

        items_result.push(SaleItem {
            id: item_id,
            sale_id,
            product_id: *product_id,
            nombre: nombre.clone(),
            cantidad: *cantidad,
            precio_unitario: *precio,
            subtotal: *subtotal,
            precio_costo: *precio_costo,
            ganancia: *ganancia,
        });
    }

    Ok(SaleResult {
        sale: Sale {
            id: sale_id,
            total,
            dependiente,
            created_at: now,
            modo_pago,
            monto_transferencia,
            monto_efectivo,
            metodo_pago: meta.metodo_pago,
            referencia_pago: meta.referencia_pago,
            comision_pago: meta.comision_pago,
            moneda_pago: meta.moneda_pago,
            tasa_cambio: meta.tasa_cambio,
            monto_moneda_extranjera: meta.monto_moneda_extranjera,
        },
        items: items_result,
    })
}

/// Deshace una venta concreta: restaura el stock de tienda de cada ítem,
/// elimina la venta (y sus movimientos `sale`) y retira su total de los
/// registros de caja. Deja un movement `undo` como auditoría.
/// No permite deshacer ventas a crédito (pendientes, cobradas o con
/// abonos/deuda registrados).
#[tauri::command]
pub fn deshacer_venta(db: State<Database>, sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| deshacer_venta_en(conn, sale_id))
}

fn deshacer_venta_en(conn: &rusqlite::Connection, sale_id: i64) -> Result<String, String> {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    crate::commands::history::capturar_inicio_dia(conn)?;

    let (total, created_at, modo_pago, estado, monto_pagado): (f64, String, String, String, f64) = conn
        .query_row(
            "SELECT total, created_at, COALESCE(modo_pago, 'efectivo'), COALESCE(estado, 'completada'),
                    COALESCE(monto_pagado, 0)
             FROM sales WHERE id=?1",
            rusqlite::params![sale_id],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )
        .map_err(|_| "La venta no existe o ya fue deshecha".to_string())?;

    // Ningún abono de crédito puede borrarse en cascada al deshacer la venta:
    // dejaría movimientos `credit_payment` huérfanos. Tampoco se deshacen
    // ventas a crédito (pendientes o cobradas) ni ventas con deuda pendiente.
    let abonos: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM credit_payments WHERE sale_id = ?1",
            rusqlite::params![sale_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if abonos > 0 {
        return Err(format!(
            "No se puede deshacer la venta #{}: tiene abonos de crédito registrados. Use la función de cancelar crédito si está pendiente.",
            sale_id
        ));
    }
    if modo_pago.trim().eq_ignore_ascii_case("credito")
        || estado.trim().eq_ignore_ascii_case("pendiente")
    {
        return Err(format!(
            "No se puede deshacer la venta #{}: es una venta a crédito. Use la función de cancelar crédito si está pendiente.",
            sale_id
        ));
    }
    // Cualquier importe pendiente (total > monto_pagado) es deuda: la venta
    // no puede deshacerse mientras el cliente tenga saldo pendiente.
    let tiene_deuda = (total - monto_pagado) > 0.005;
    if tiene_deuda {
        return Err(format!(
            "No se puede deshacer la venta #{}: tiene deuda pendiente (${:.2} de ${:.2} cobrados). Use la función de cancelar crédito si está pendiente.",
            sale_id, monto_pagado, total
        ));
    }

    let items: Vec<(i64, i64, f64, f64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT si.id, si.product_id, si.cantidad, COALESCE(si.precio_unitario, 0), p.nombre
             FROM sale_items si
             JOIN products p ON p.id = si.product_id
             WHERE si.sale_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![sale_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        }).map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    for (_, product_id, cantidad, precio_venta, nombre) in &items {
        let restaurado = restaurar_stock_tienda(conn, *product_id, *cantidad, *precio_venta, &now)?;
        if !restaurado {
            let desc = format!(
                "No se pudo restaurar stock del producto '{}' (#{}) al deshacer la venta #{} (ya no existe en el inventario)",
                nombre, product_id, sale_id
            );
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, created_at) VALUES ('warning', ?1, ?2, ?3, ?4)",
                rusqlite::params![desc, product_id, cantidad, now],
            ).map_err(|e| e.to_string())?;
        }
    }

    let movement_ids: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT id FROM movements WHERE tipo = 'sale' AND referencia_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![sale_id], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    conn.execute(
        "DELETE FROM sale_items WHERE sale_id = ?1",
        rusqlite::params![sale_id],
    ).map_err(|e| e.to_string())?;

    conn.execute(
        "DELETE FROM sales WHERE id = ?1",
        rusqlite::params![sale_id],
    ).map_err(|e| e.to_string())?;

    conn.execute(
        "DELETE FROM movements WHERE tipo = 'sale' AND referencia_id = ?1",
        rusqlite::params![sale_id],
    ).map_err(|e| e.to_string())?;

    // La nube conserva lo que se borra localmente salvo que se registre el
    // borrado. Se hace por fila concreta, nunca reemplazando la tabla.
    for (item_id, _, _, _, _) in &items {
        crate::sync::registrar_tombstone_id(conn, "sale_items", *item_id)?;
    }
    crate::sync::registrar_tombstone_id(conn, "sales", sale_id)?;
    for movement_id in movement_ids {
        crate::sync::registrar_tombstone_id(conn, "movements", movement_id)?;
    }

    // Si la venta era de hoy y el día estaba cerrado, se reabre para que
    // los totales del día queden consistentes (igual que resetear_ventas_dia).
    if created_at.starts_with(&Local::now().format("%Y-%m-%d").to_string()) {
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        conn.execute(
            "DELETE FROM day_closures WHERE fecha = ?1",
            rusqlite::params![hoy],
        ).map_err(|e| e.to_string())?;
        crate::sync::registrar_tombstone(conn, "day_closures", &hoy)?;
    }

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('undo', ?1, ?2)",
        rusqlite::params![
            format!("Se deshizo la venta #{}: se restauró el stock y se retiraron ${:.2} de la caja", sale_id, total),
            now
        ],
    ).map_err(|e| e.to_string())?;

    Ok(format!(
        "Venta #{} deshecha: stock restaurado y ${:.2} retirados de la caja",
        sale_id, total
    ))
}

#[derive(Debug, Deserialize)]
pub struct CobrarCreditoInput {
    pub sale_id: i64,
    pub modo_pago: String,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
    /// Importe del abono. Si se omite se cobra el resto completo (compatibilidad).
    #[serde(default)]
    pub monto: Option<f64>,
    #[serde(default)]
    pub metodo_pago: Option<String>,
    #[serde(default)]
    pub referencia_pago: Option<String>,
    #[serde(default)]
    pub comision_pago: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct CobrarCreditoResult {
    pub sale_id: i64,
    pub total: f64,
    pub modo_pago: String,
    pub monto_transferencia: f64,
    pub monto_efectivo: f64,
    pub monto_pagado: f64,
    pub restante: f64,
    pub estado: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct CreditoPago {
    pub id: i64,
    pub monto: f64,
    pub modo_pago: String,
    pub monto_efectivo: f64,
    pub monto_transferencia: f64,
    pub created_at: String,
    pub metodo_pago: String,
    pub referencia_pago: String,
    pub comision_pago: f64,
    pub moneda_pago: String,
    pub tasa_cambio: f64,
    pub monto_moneda_extranjera: f64,
}

/// Cobrar (total o parcialmente) una venta a crédito pendiente.
/// Cada abono queda en `credit_payments`; cuando se cubre el total la venta
/// pasa a `completada`.
#[tauri::command]
pub fn cobrar_venta_credito(db: State<Database>, input: CobrarCreditoInput) -> Result<CobrarCreditoResult, String> {
    db.licencia.validar()?;

    let modo_pago = input.modo_pago.trim().to_lowercase();
    let mut monto_transferencia = r2(input.monto_transferencia.unwrap_or(0.0));
    let mut monto_efectivo = r2(input.monto_efectivo.unwrap_or(0.0));

    if input.monto_transferencia.unwrap_or(0.0) < 0.0 || input.monto_efectivo.unwrap_or(0.0) < 0.0 {
        return Err("Los montos de pago no pueden ser negativos".to_string());
    }

    if modo_pago != "efectivo" && modo_pago != "transferencia" && modo_pago != "mixto" {
        return Err("Modo de pago inválido".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (total, estado, cliente, cliente_id, dependiente, pagado_previo): (
            f64, String, String, Option<i64>, String, f64,
        ) = conn.query_row(
            "SELECT total, COALESCE(estado,'completada'), COALESCE(cliente,''), cliente_id,
                    COALESCE(dependiente,''), COALESCE(monto_pagado,0)
             FROM sales WHERE id=?1",
            rusqlite::params![input.sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?)),
        ).map_err(|_| "La venta no existe".to_string())?;

        if estado != "pendiente" {
            return Err("Esta venta no está pendiente de cobro".to_string());
        }

        let restante_previo = r2((total - pagado_previo).max(0.0));
        if restante_previo <= 0.005 {
            return Err("Esta venta ya está cobrada en su totalidad".to_string());
        }
        let monto_pago = r2(input.monto.unwrap_or(restante_previo));
        if !(monto_pago > 0.0) {
            return Err("El monto del abono debe ser mayor a 0".to_string());
        }
        if monto_pago > restante_previo + 0.01 {
            return Err(format!(
                "El abono (${:.2}) supera lo que resta por cobrar (${:.2})",
                monto_pago, restante_previo
            ));
        }
        let monto_pago = if monto_pago > restante_previo { restante_previo } else { monto_pago };

        // Si no especifican el reparto, se completa con el modo de pago.
        if monto_transferencia + monto_efectivo <= 0.005 {
            match modo_pago.as_str() {
                "efectivo" => monto_efectivo = monto_pago,
                "transferencia" => monto_transferencia = monto_pago,
                _ => {}
            }
        }
        if modo_pago == "mixto" {
            let suma = r2(monto_transferencia + monto_efectivo);
            if (suma - monto_pago).abs() > 0.01 {
                return Err(format!(
                    "Los montos de pago ({:.2}) no coinciden con el abono ({:.2})",
                    suma, monto_pago
                ));
            }
        } else if modo_pago == "efectivo" && (monto_efectivo - monto_pago).abs() > 0.01 {
            return Err(format!(
                "El monto en efectivo ({:.2}) no coincide con el abono ({:.2})",
                monto_efectivo, monto_pago
            ));
        } else if modo_pago == "transferencia" && (monto_transferencia - monto_pago).abs() > 0.01 {
            return Err(format!(
                "El monto de transferencia ({:.2}) no coincide con el abono ({:.2})",
                monto_transferencia, monto_pago
            ));
        }

        let meta = resolver_datos_pago(
            conn,
            &modo_pago,
            input.metodo_pago.as_deref(),
            input.referencia_pago.as_deref(),
            input.comision_pago,
            monto_transferencia,
        )?;

        conn.execute(
            "INSERT INTO credit_payments
                (sale_id, cliente_id, dependiente, monto, modo_pago, monto_efectivo, monto_transferencia,
                 metodo_pago, referencia_pago, comision_pago, moneda_pago, tasa_cambio, monto_moneda_extranjera, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                input.sale_id, cliente_id, dependiente, monto_pago, modo_pago,
                monto_efectivo, monto_transferencia,
                meta.metodo_pago, meta.referencia_pago, meta.comision_pago,
                meta.moneda_pago, meta.tasa_cambio, meta.monto_moneda_extranjera, now
            ],
        ).map_err(|e| e.to_string())?;

        let nuevo_pagado = r2(pagado_previo + monto_pago);
        let nuevo_restante = r2((total - nuevo_pagado).max(0.0));
        let completada = nuevo_restante <= 0.005;
        let nuevo_estado = if completada { "completada" } else { "pendiente" };

        if completada {
            // La venta completada guarda los montos acumulados de todos sus
            // abonos (efectivo/transferencia) para que reportes y sincronía
            // sigan viendo el cobro completo. Caja usa credit_payments por día.
            let (pagos_ef, pagos_tr): (f64, f64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(monto_efectivo),0), COALESCE(SUM(monto_transferencia),0)
                     FROM credit_payments WHERE sale_id=?1",
                    rusqlite::params![input.sale_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|e| e.to_string())?;
            conn.execute(
                "UPDATE sales SET estado = 'completada', monto_pagado = ?1, modo_pago = ?2,
                    monto_transferencia = ?3, monto_efectivo = ?4,
                    metodo_pago = ?5, referencia_pago = ?6, comision_pago = ?7,
                    moneda_pago = ?8, tasa_cambio = ?9, monto_moneda_extranjera = ?10
                 WHERE id = ?11",
                rusqlite::params![
                    nuevo_pagado, modo_pago, r2(pagos_tr), r2(pagos_ef),
                    meta.metodo_pago, meta.referencia_pago, meta.comision_pago,
                    meta.moneda_pago, meta.tasa_cambio, meta.monto_moneda_extranjera,
                    input.sale_id
                ],
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE sales SET monto_pagado = ?1 WHERE id = ?2",
                rusqlite::params![nuevo_pagado, input.sale_id],
            ).map_err(|e| e.to_string())?;
        }

        let etiqueta = if completada { "Cobro" } else { "Abono" };
        let descripcion = if cliente.is_empty() {
            format!(
                "{} de venta a crédito #{}: {} (${:.2}). Restan ${:.2}",
                etiqueta, input.sale_id, modo_pago, monto_pago, nuevo_restante
            )
        } else {
            format!(
                "{} de venta a crédito #{} (Cliente: {}): {} (${:.2}). Restan ${:.2}",
                etiqueta, input.sale_id, cliente, modo_pago, monto_pago, nuevo_restante
            )
        };
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, referencia_id, created_at)
             VALUES ('credit_payment', ?1, ?2, ?3)",
            rusqlite::params![descripcion, input.sale_id, now],
        ).map_err(|e| e.to_string())?;

        Ok(CobrarCreditoResult {
            sale_id: input.sale_id,
            total,
            modo_pago,
            monto_transferencia,
            monto_efectivo,
            monto_pagado: nuevo_pagado,
            restante: nuevo_restante,
            estado: nuevo_estado.to_string(),
        })
    })
}

#[derive(Debug, Serialize, Clone)]
pub struct VentaCredito {
    pub id: i64,
    pub total: f64,
    pub dependiente: String,
    pub cliente: String,
    pub cliente_id: Option<i64>,
    pub telefono: String,
    pub monto_pagado: f64,
    pub restante: f64,
    pub created_at: String,
    pub items: Vec<SaleItem>,
    pub pagos: Vec<CreditoPago>,
}

/// Consulta de ventas a crédito pendientes. Se resuelve el cliente por id
/// o, en ventas antiguas sin id, por nombre enlazando tablas: SQLite no
/// resuelve de forma fiable columnas externas dentro del ORDER BY de una
/// subconsulta correlacionada.
const SQL_VENTAS_CREDITO: &str =
    "SELECT s.id, s.total, COALESCE(s.dependiente, ''), COALESCE(s.cliente, ''), s.created_at,
            COALESCE(s.monto_pagado, 0),
            COALESCE(s.cliente_id, cn.id),
            COALESCE(ca.telefono, cn.telefono, '')
     FROM sales s
     LEFT JOIN clientes ca ON ca.id = s.cliente_id AND ca.activo = 1
     LEFT JOIN clientes cn ON cn.id = (
         SELECT c.id FROM clientes c
         WHERE s.cliente_id IS NULL
           AND lower(c.nombre) = lower(COALESCE(s.cliente, ''))
           AND c.activo = 1
         LIMIT 1
     )
     WHERE COALESCE(s.estado,'completada') = 'pendiente'
     ORDER BY s.created_at DESC";

/// Listar ventas a crédito pendientes de cobro
#[tauri::command]
pub fn listar_ventas_credito(db: State<Database>) -> Result<Vec<VentaCredito>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    listar_ventas_credito_en(&conn)
}

fn listar_ventas_credito_en(conn: &rusqlite::Connection) -> Result<Vec<VentaCredito>, String> {
    let mut stmt = conn.prepare(SQL_VENTAS_CREDITO).map_err(|e| e.to_string())?;

    struct SaleRow {
        id: i64,
        total: f64,
        dependiente: String,
        cliente: String,
        created_at: String,
        monto_pagado: f64,
        cliente_id: Option<i64>,
        telefono: String,
    }

    let sales: Vec<SaleRow> = stmt.query_map([], |row| {
        Ok(SaleRow {
            id: row.get(0)?,
            total: row.get(1)?,
            dependiente: row.get(2)?,
            cliente: row.get(3)?,
            created_at: row.get(4)?,
            monto_pagado: row.get(5)?,
            cliente_id: row.get(6)?,
            telefono: row.get(7)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut result = Vec::new();
    for sale in sales {
        let mut stmt2 = conn.prepare(
            "SELECT si.id, si.product_id, p.nombre, si.cantidad, si.precio_unitario, si.subtotal,
                    COALESCE(si.precio_costo, 0), COALESCE(si.ganancia, 0)
             FROM sale_items si
             JOIN products p ON p.id = si.product_id
             WHERE si.sale_id = ?1"
        ).map_err(|e| e.to_string())?;

        let items: Vec<SaleItem> = stmt2.query_map(rusqlite::params![sale.id], |row| {
            Ok(SaleItem {
                id: row.get(0)?,
                sale_id: sale.id,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                cantidad: row.get(3)?,
                precio_unitario: row.get(4)?,
                subtotal: row.get(5)?,
                precio_costo: row.get(6)?,
                ganancia: row.get(7)?,
            })
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

        let mut stmt3 = conn.prepare(
            "SELECT id, monto, modo_pago, monto_efectivo, monto_transferencia, created_at,
                    COALESCE(metodo_pago, ''), COALESCE(referencia_pago, ''), COALESCE(comision_pago, 0),
                    COALESCE(moneda_pago, ''), COALESCE(tasa_cambio, 0), COALESCE(monto_moneda_extranjera, 0)
             FROM credit_payments WHERE sale_id=?1 ORDER BY id DESC"
        ).map_err(|e| e.to_string())?;
        let pagos: Vec<CreditoPago> = stmt3.query_map(rusqlite::params![sale.id], |row| {
            Ok(CreditoPago {
                id: row.get(0)?,
                monto: row.get(1)?,
                modo_pago: row.get(2)?,
                monto_efectivo: row.get(3)?,
                monto_transferencia: row.get(4)?,
                created_at: row.get(5)?,
                metodo_pago: row.get(6)?,
                referencia_pago: row.get(7)?,
                comision_pago: row.get(8)?,
                moneda_pago: row.get(9)?,
                tasa_cambio: row.get(10)?,
                monto_moneda_extranjera: row.get(11)?,
            })
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

        let monto_pagado = r2(sale.monto_pagado);
        let restante = r2((sale.total - monto_pagado).max(0.0));
        result.push(VentaCredito {
            id: sale.id,
            total: sale.total,
            dependiente: sale.dependiente,
            cliente: sale.cliente,
            cliente_id: sale.cliente_id,
            telefono: sale.telefono,
            monto_pagado,
            restante,
            created_at: sale.created_at,
            items,
            pagos,
        });
    }

    Ok(result)
}

#[derive(Debug, Deserialize)]
pub struct EditarCreditoItem {
    pub product_id: i64,
    pub cantidad: f64,
}

#[derive(Debug, Deserialize)]
pub struct EditarCreditoInput {
    pub sale_id: i64,
    pub items: Vec<EditarCreditoItem>,
}

fn validar_items_credito(items: &[EditarCreditoItem]) -> Result<(), String> {
    if items.is_empty() {
        return Err("Debe haber al menos un item en la venta".to_string());
    }
    let mut productos_vistos = std::collections::HashSet::new();
    for item in items {
        if !productos_vistos.insert(item.product_id) {
            return Err(format!(
                "El producto #{} aparece duplicado en la venta",
                item.product_id
            ));
        }
    }
    Ok(())
}

/// Edita los items de una venta a crédito pendiente: restaura stock de items quitados,
/// descuenta stock de items nuevos/actualizados, recalcula total.
#[tauri::command]
pub fn editar_venta_credito(db: State<Database>, input: EditarCreditoInput) -> Result<SaleResult, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| editar_venta_credito_en(conn, &input))
}

fn editar_venta_credito_en(
    conn: &rusqlite::Connection,
    input: &EditarCreditoInput,
) -> Result<SaleResult, String> {
    validar_items_credito(&input.items)?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let (estado, _cliente, dependiente, created_at, pagado): (String, String, String, String, f64) = conn.query_row(
        "SELECT COALESCE(estado,'completada'), COALESCE(cliente, ''), COALESCE(dependiente, ''), created_at,
                COALESCE(monto_pagado, 0) FROM sales WHERE id=?1",
        rusqlite::params![input.sale_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
    ).map_err(|_| "La venta no existe".to_string())?;

    if estado != "pendiente" {
        return Err("Solo se pueden editar ventas a crédito pendientes".to_string());
    }
    if pagado > 0.005 {
        return Err("No se puede editar una venta a crédito que ya tiene abonos registrados".to_string());
    }

    let current_items: Vec<(i64, i64, f64, f64, f64)> = {
        let mut stmt = conn.prepare(
            "SELECT id, product_id, cantidad, COALESCE(precio_unitario, 0), COALESCE(precio_costo, 0)
             FROM sale_items WHERE sale_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![input.sale_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        }).map_err(|e| e.to_string())?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };

    // item_id, cantidad, precio_unitario, precio_costo
    let mut current_map: std::collections::HashMap<i64, (i64, f64, f64, f64)> =
        std::collections::HashMap::new();
    for (item_id, product_id, cantidad, precio_unitario, precio_costo) in current_items {
        current_map.insert(product_id, (item_id, cantidad, precio_unitario, precio_costo));
    }

    let mut new_items_data: Vec<(i64, f64, f64, f64, f64, f64, f64, String)> = Vec::new();
    let mut total = 0.0;

    for item in &input.items {
        let cantidad = r2(item.cantidad);
        if !(cantidad > 0.0) {
            return Err("La cantidad debe ser mayor a 0".to_string());
        }

        let (nombre, costo_actual, precio_actual, stock_actual, um): (String, f64, f64, f64, String) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, COALESCE(si.precio_venta, p.precio_unitario),
                    COALESCE(si.cantidad, 0), COALESCE(si.unidad_medida, p.unidad_medida)
             FROM products p
             LEFT JOIN store_inventory si ON si.product_id = p.id
             WHERE p.id=?1",
            rusqlite::params![item.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).map_err(|_| format!("Producto con ID {} no encontrado", item.product_id))?;

        let existing = current_map.remove(&item.product_id);
        let cant_anterior = existing.map(|(_, c, _, _)| c).unwrap_or(0.0);
        let diff = cantidad - cant_anterior;

        if diff > 0.0 {
            if stock_actual < diff {
                return Err(format!("Stock insuficiente de '{}': disponible {} {}, necesitas {} más",
                    nombre, stock_actual, um, diff));
            }
        }

        // Conservar el precio pactado original del crédito; solo los
        // productos nuevos usan el precio actual de la tienda.
        let (precio_venta, precio_costo) = match existing {
            Some((_, _, precio, costo)) => (precio, costo),
            None => (precio_actual, costo_actual),
        };

        let subtotal = r2(precio_venta * cantidad);
        let ganancia = r2((precio_venta - precio_costo) * cantidad);
        total = r2(total + subtotal);

        // Store: product_id, cantidad_nueva, precio_venta, subtotal, precio_costo, ganancia, diff, nombre
        new_items_data.push((item.product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia, diff, nombre));
    }

    for (product_id, (item_id, cant_anterior, precio_venta, _costo)) in current_map {
        let nombre: String = conn
            .query_row(
                "SELECT p.nombre FROM products p WHERE p.id=?1",
                rusqlite::params![product_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or_else(|| format!("Producto #{}", product_id));

        let restaurado = restaurar_stock_tienda(conn, product_id, cant_anterior, precio_venta, &now)?;
        if !restaurado {
            return Err(format!(
                "No se pudo restaurar el stock del producto '{}' (#{}) al editar la venta a crédito #{}",
                nombre, product_id, input.sale_id
            ));
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('credit_edit_restore', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Edición crédito #{}: se devolvió {}x '{}' al stock", input.sale_id, cant_anterior, nombre),
                product_id, cant_anterior, input.sale_id, now
            ],
        ).map_err(|e| e.to_string())?;

        let eliminados = conn
            .execute(
                "DELETE FROM sale_items WHERE id = ?1",
                rusqlite::params![item_id],
            )
            .map_err(|e| e.to_string())?;
        if eliminados != 1 {
            return Err(format!(
                "No se pudo eliminar el ítem #{} (producto '{}') de la venta a crédito #{}",
                item_id, nombre, input.sale_id
            ));
        }
        crate::sync::registrar_tombstone_id(conn, "sale_items", item_id)?;
    }

    for (product_id, cantidad_nueva, precio, subtotal, precio_costo, ganancia, diff, nombre) in &new_items_data {
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM sale_items WHERE sale_id=?1 AND product_id=?2",
                rusqlite::params![input.sale_id, product_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;

        if let Some(item_id) = existing {
            let actualizados = conn
                .execute(
                    "UPDATE sale_items SET cantidad=?1, precio_unitario=?2, subtotal=?3, precio_costo=?4, ganancia=?5 WHERE id=?6",
                    rusqlite::params![cantidad_nueva, precio, subtotal, precio_costo, ganancia, item_id],
                )
                .map_err(|e| e.to_string())?;
            if actualizados != 1 {
                return Err(format!(
                    "No se pudo actualizar el ítem #{} (producto '{}') de la venta a crédito #{}",
                    item_id, nombre, input.sale_id
                ));
            }

            // Only adjust stock by the delta (diff), not the full quantity
            if *diff != 0.0 {
                let stock_actualizado = conn
                    .execute(
                        "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                        rusqlite::params![diff, now, product_id],
                    )
                    .map_err(|e| e.to_string())?;
                if stock_actualizado != 1 {
                    return Err(format!(
                        "No se pudo actualizar el stock del producto '{}' (#{}) al editar la venta a crédito #{}",
                        nombre, product_id, input.sale_id
                    ));
                }
            }

            let action_desc = if *diff > 0.0 {
                format!("Edición crédito #{}: aumentado {}x '{}' (total: {})", input.sale_id, diff, nombre, cantidad_nueva)
            } else if *diff < 0.0 {
                format!("Edición crédito #{}: reducido {}x '{}' (total: {})", input.sale_id, diff.abs(), nombre, cantidad_nueva)
            } else {
                format!("Edición crédito #{}: sin cambio en cantidad '{}' (total: {})", input.sale_id, nombre, cantidad_nueva)
            };
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
                 VALUES ('credit_edit', ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    action_desc,
                    product_id, diff, input.sale_id, now
                ],
            ).map_err(|e| e.to_string())?;
        } else {
            let insertados = conn
                .execute(
                    "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    rusqlite::params![input.sale_id, product_id, cantidad_nueva, precio, subtotal, precio_costo, ganancia],
                )
                .map_err(|e| e.to_string())?;
            if insertados != 1 {
                return Err(format!(
                    "No se pudo agregar el producto '{}' (#{}) a la venta a crédito #{}",
                    nombre, product_id, input.sale_id
                ));
            }

            // New item: subtract full quantity
            let stock_actualizado = conn
                .execute(
                    "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                    rusqlite::params![cantidad_nueva, now, product_id],
                )
                .map_err(|e| e.to_string())?;
            if stock_actualizado != 1 {
                return Err(format!(
                    "No se pudo descontar el stock del producto '{}' (#{}) al editar la venta a crédito #{}",
                    nombre, product_id, input.sale_id
                ));
            }

            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
                 VALUES ('credit_edit', ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    format!("Edición crédito #{}: agregado {}x '{}'", input.sale_id, cantidad_nueva, nombre),
                    product_id, cantidad_nueva, input.sale_id, now
                ],
            ).map_err(|e| e.to_string())?;
        }
    }

    let venta_actualizada = conn
        .execute(
            "UPDATE sales SET total = ?1 WHERE id = ?2",
            rusqlite::params![total, input.sale_id],
        )
        .map_err(|e| e.to_string())?;
    if venta_actualizada != 1 {
        return Err(format!(
            "No se pudo actualizar el total de la venta a crédito #{}",
            input.sale_id
        ));
    }

    let items_result: Vec<SaleItem> = {
        let mut stmt = conn.prepare(
            "SELECT si.id, si.product_id, p.nombre, si.cantidad, si.precio_unitario, si.subtotal,
                    COALESCE(si.precio_costo, 0), COALESCE(si.ganancia, 0)
             FROM sale_items si
             JOIN products p ON p.id = si.product_id
             WHERE si.sale_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![input.sale_id], |row| {
            Ok(SaleItem {
                id: row.get(0)?,
                sale_id: input.sale_id,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                cantidad: row.get(3)?,
                precio_unitario: row.get(4)?,
                subtotal: row.get(5)?,
                precio_costo: row.get(6)?,
                ganancia: row.get(7)?,
            })
        }).map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    Ok(SaleResult {
        sale: Sale {
            id: input.sale_id,
            total,
            dependiente,
            created_at,
            modo_pago: "credito".to_string(),
            monto_transferencia: 0.0,
            monto_efectivo: 0.0,
            metodo_pago: String::new(),
            referencia_pago: String::new(),
            comision_pago: 0.0,
            moneda_pago: String::new(),
            tasa_cambio: 0.0,
            monto_moneda_extranjera: 0.0,
        },
        items: items_result,
    })
}

/// Cancela una venta a crédito pendiente: restaura todo el stock de los items,
/// elimina la venta y sus items, registra movement de cancelación.
#[tauri::command]
pub fn cancelar_venta_credito(db: State<Database>, sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| cancelar_venta_credito_en(conn, sale_id))
}

fn cancelar_venta_credito_en(
    conn: &rusqlite::Connection,
    sale_id: i64,
) -> Result<String, String> {
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let (estado, cliente, total, pagado): (String, String, f64, f64) = conn.query_row(
        "SELECT COALESCE(estado, 'completada'), COALESCE(cliente, ''), total, COALESCE(monto_pagado,0)
         FROM sales WHERE id=?1",
        rusqlite::params![sale_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    ).map_err(|_| "La venta no existe".to_string())?;

    if estado != "pendiente" {
        return Err("Solo se pueden cancelar ventas a crédito pendientes".to_string());
    }
    if pagado > 0.005 {
        return Err("No se puede cancelar una venta a crédito que ya tiene abonos registrados".to_string());
    }

    let items: Vec<(i64, i64, f64, f64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT si.id, si.product_id, si.cantidad, COALESCE(si.precio_unitario, 0), p.nombre
             FROM sale_items si
             JOIN products p ON p.id = si.product_id
             WHERE si.sale_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![sale_id], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?))
        }).map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    for (_, product_id, cantidad, precio_venta, nombre) in &items {
        let restaurado = restaurar_stock_tienda(conn, *product_id, *cantidad, *precio_venta, &now)?;
        if !restaurado {
            return Err(format!(
                "No se pudo restaurar el stock del producto '{}' (#{}) al cancelar la venta a crédito #{}",
                nombre, product_id, sale_id
            ));
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('credit_cancel', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Cancelación crédito #{}: se restauró {}x '{}' al stock", sale_id, cantidad, nombre),
                product_id, cantidad, sale_id, now
            ],
        ).map_err(|e| e.to_string())?;
    }

    let movement_ids: Vec<i64> = {
        let mut stmt = conn.prepare(
            "SELECT id FROM movements WHERE tipo = 'sale' AND referencia_id = ?1"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![sale_id], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let items_eliminados = conn
        .execute(
            "DELETE FROM sale_items WHERE sale_id = ?1",
            rusqlite::params![sale_id],
        )
        .map_err(|e| e.to_string())?;
    if items_eliminados != items.len() {
        return Err(format!(
            "No se pudieron eliminar todos los ítems de la venta a crédito #{} (esperados {}, eliminados {})",
            sale_id, items.len(), items_eliminados
        ));
    }

    let venta_eliminada = conn
        .execute(
            "DELETE FROM sales WHERE id = ?1",
            rusqlite::params![sale_id],
        )
        .map_err(|e| e.to_string())?;
    if venta_eliminada != 1 {
        return Err(format!(
            "No se pudo eliminar la venta a crédito #{}",
            sale_id
        ));
    }

    let movimientos_eliminados = conn
        .execute(
            "DELETE FROM movements WHERE tipo = 'sale' AND referencia_id = ?1",
            rusqlite::params![sale_id],
        )
        .map_err(|e| e.to_string())?;
    if movimientos_eliminados != movement_ids.len() {
        return Err(format!(
            "No se pudieron eliminar todos los movimientos de la venta a crédito #{} (esperados {}, eliminados {})",
            sale_id, movement_ids.len(), movimientos_eliminados
        ));
    }

    for (item_id, _, _, _, _) in &items {
        crate::sync::registrar_tombstone_id(conn, "sale_items", *item_id)?;
    }
    crate::sync::registrar_tombstone_id(conn, "sales", sale_id)?;
    for movement_id in movement_ids {
        crate::sync::registrar_tombstone_id(conn, "movements", movement_id)?;
    }

    let desc = if cliente.is_empty() {
        format!("Venta a crédito #{} cancelada: stock restaurado (${:.2})", sale_id, total)
    } else {
        format!("Venta a crédito #{} (Cliente: {}) cancelada: stock restaurado (${:.2})", sale_id, cliente, total)
    };
    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('credit_cancel', ?1, ?2)",
        rusqlite::params![desc, now],
    ).map_err(|e| e.to_string())?;

    Ok(format!("Venta a crédito #{} cancelada: stock restaurado (${:.2})", sale_id, total))
}

#[cfg(test)]
mod tests_pagos {
    use super::*;

    fn conn_con_config() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_config (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        ).unwrap();
        conn
    }

    #[test]
    fn efectivo_no_aplica_comision_ni_conversion() {
        let conn = conn_con_config();
        let meta = resolver_datos_pago(&conn, "efectivo", Some("zelle"), Some("x"), None, 0.0).unwrap();
        assert_eq!(meta.metodo_pago, "efectivo");
        assert_eq!(meta.referencia_pago, "");
        assert_eq!(meta.comision_pago, 0.0);
        assert_eq!(meta.moneda_pago, "CUP");
        assert_eq!(meta.tasa_cambio, 1.0);
        assert_eq!(meta.monto_moneda_extranjera, 0.0);
    }

    #[test]
    fn transfermovil_calcula_comision_y_exige_referencia() {
        let conn = conn_con_config();
        settings::set_config_str(&conn, "comision_transfermovil", "2.5").unwrap();
        let err = resolver_datos_pago(&conn, "mixto", Some("transfermovil"), None, None, 1000.0)
            .err()
            .expect("debe exigir referencia");
        assert!(err.contains("referencia"));

        let meta = resolver_datos_pago(
            &conn,
            "mixto",
            Some("transfermovil"),
            Some("  REF-99  "),
            None,
            1000.0,
        )
        .unwrap();
        assert_eq!(meta.metodo_pago, "transfermovil");
        assert_eq!(meta.referencia_pago, "REF-99");
        assert_eq!(meta.comision_pago, 25.0);
        assert_eq!(meta.moneda_pago, "CUP");
        assert_eq!(meta.tasa_cambio, 1.0);
        assert_eq!(meta.monto_moneda_extranjera, 0.0);
    }

    #[test]
    fn zelle_convierte_a_usd_y_requiere_tasa() {
        let conn = conn_con_config();
        settings::set_config_str(&conn, "comision_zelle", "3").unwrap();
        let err = resolver_datos_pago(&conn, "mixto", Some("zelle"), Some("Z-1"), None, 4000.0)
            .err()
            .expect("sin tasa debe fallar");
        assert!(err.contains("tasa de cambio de USD"));

        settings::set_config_str(&conn, "tasa_usd", "400").unwrap();
        let meta = resolver_datos_pago(&conn, "mixto", Some("zelle"), Some("Z-1"), None, 4000.0)
            .unwrap();
        assert_eq!(meta.metodo_pago, "zelle");
        assert_eq!(meta.comision_pago, 120.0);
        assert_eq!(meta.moneda_pago, "USD");
        assert_eq!(meta.tasa_cambio, 400.0);
        assert_eq!(meta.monto_moneda_extranjera, 10.0);
    }

    #[test]
    fn mlc_usa_tasa_mlc_y_rechaza_metodo_invalido() {
        let conn = conn_con_config();
        settings::set_config_str(&conn, "tasa_mlc", "250").unwrap();
        let meta = resolver_datos_pago(&conn, "mixto", Some("mlc"), Some("MLC-7"), None, 1000.0)
            .unwrap();
        assert_eq!(meta.moneda_pago, "MLC");
        assert_eq!(meta.tasa_cambio, 250.0);
        assert_eq!(meta.monto_moneda_extranjera, 4.0);

        assert!(resolver_datos_pago(&conn, "mixto", Some("bitcoin"), Some("x"), None, 100.0).is_err());
    }

    #[test]
    fn base_distinta_no_marca_monto_extranjero_para_zelle() {
        let conn = conn_con_config();
        settings::set_config_str(&conn, "moneda_base", "USD").unwrap();
        let meta = resolver_datos_pago(&conn, "mixto", Some("zelle"), Some("Z-2"), Some(1.5), 100.0)
            .unwrap();
        assert_eq!(meta.metodo_pago, "zelle");
        assert_eq!(meta.moneda_pago, "USD");
        assert_eq!(meta.tasa_cambio, 1.0);
        assert_eq!(meta.monto_moneda_extranjera, 0.0);
        assert_eq!(meta.comision_pago, 1.5);
    }
}

#[cfg(test)]
mod tests_credito {
    use super::*;
    use crate::database::Database;

    fn db_temporal(nombre: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vb_credito_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    #[test]
    fn lista_creditos_por_id_y_por_nombre_legacy() {
        let (db, dir) = db_temporal("listar");
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO clientes (nombre, telefono, activo, created_at, updated_at)
             VALUES ('Ana Pérez', '555-0101', 1, '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        let cliente_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, estado, cliente, cliente_id, monto_pagado, created_at)
             VALUES (100.0, 'Juan', 'credito', 'pendiente', 'Ana Pérez', ?1, 20.0, '2026-01-02 10:00:00')",
            rusqlite::params![cliente_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, estado, cliente, cliente_id, monto_pagado, created_at)
             VALUES (50.0, 'Juan', 'credito', 'pendiente', 'ana pérez', NULL, 0.0, '2026-01-01 09:00:00')",
            [],
        )
        .unwrap();

        let ventas = listar_ventas_credito_en(&conn).unwrap();
        assert_eq!(ventas.len(), 2);

        let con_id = ventas.iter().find(|v| v.total == 100.0).unwrap();
        assert_eq!(con_id.cliente_id, Some(cliente_id));
        assert_eq!(con_id.telefono, "555-0101");
        assert_eq!(con_id.restante, 80.0);

        let legacy = ventas.iter().find(|v| v.total == 50.0).unwrap();
        assert_eq!(legacy.cliente_id, Some(cliente_id));
        assert_eq!(legacy.telefono, "555-0101");

        drop(conn);
        let _ = std::fs::remove_dir_all(dir);
    }
}
#[cfg(test)]
mod tests_ventas {
    use super::*;
    use crate::database::Database;
    use rusqlite::Connection;

    fn db_temporal(nombre: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vb_ventas_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    fn insertar_producto(conn: &Connection, nombre: &str, stock: f64) -> i64 {
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
             VALUES (?1, 10.0, 0, 'Unidades', 1, '2026-01-01 00:00:00', '2026-01-01 00:00:00')",
            rusqlite::params![nombre],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, ?2, 0, 10.0, 'Unidades', '2026-01-01 00:00:00')",
            rusqlite::params![id, stock],
        )
        .unwrap();
        id
    }

    fn insertar_venta(
        conn: &Connection,
        total: f64,
        modo_pago: &str,
        estado: &str,
        monto_pagado: f64,
        cliente: &str,
    ) -> i64 {
        conn.execute(
            "INSERT INTO sales (total, modo_pago, estado, cliente, monto_pagado, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                total,
                modo_pago,
                estado,
                cliente,
                monto_pagado,
                "2026-01-01 10:00:00"
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn validar_items_venta_rechaza_duplicados_y_vacios() {
        let vacios: Vec<CartItem> = Vec::new();
        assert!(validar_items_venta(&vacios).is_err());
        let items = vec![
            CartItem {
                product_id: 1,
                cantidad: 1.0,
            },
            CartItem {
                product_id: 1,
                cantidad: 2.0,
            },
        ];
        let err = validar_items_venta(&items)
            .expect_err("debe rechazar el producto duplicado");
        assert!(err.contains("duplicado"));
        let items = vec![
            CartItem {
                product_id: 1,
                cantidad: 1.0,
            },
            CartItem {
                product_id: 2,
                cantidad: 1.0,
            },
        ];
        assert!(validar_items_venta(&items).is_ok());
    }

    #[test]
    fn crear_venta_rechaza_productos_duplicados_en_la_misma_venta() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let input = SaleInput {
            items: vec![
                CartItem {
                    product_id: 1,
                    cantidad: 1.0,
                },
                CartItem {
                    product_id: 1,
                    cantidad: 2.0,
                },
            ],
            dependiente: None,
            modo_pago: None,
            monto_transferencia: None,
            monto_efectivo: None,
            cliente: None,
            cliente_id: None,
            metodo_pago: None,
            referencia_pago: None,
            comision_pago: None,
        };
        let err = crear_venta_en(&conn, input)
            .expect_err("debe rechazar la venta con productos duplicados");
        assert!(err.contains("duplicado"));
    }

    #[test]
    fn crear_venta_rechaza_stock_insuficiente() {
        let (db, dir) = db_temporal("crear_stock");
        let conn = db.conn.lock().unwrap();
        let product_id = insertar_producto(&conn, "Producto A", 5.0);
        let input = SaleInput {
            items: vec![CartItem {
                product_id,
                cantidad: 10.0,
            }],
            dependiente: None,
            modo_pago: None,
            monto_transferencia: None,
            monto_efectivo: Some(100.0),
            cliente: None,
            cliente_id: None,
            metodo_pago: None,
            referencia_pago: None,
            comision_pago: None,
        };
        let err = crear_venta_en(&conn, input)
            .expect_err("debe rechazar por stock insuficiente");
        assert!(err.contains("Stock insuficiente"));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deshacer_venta_rechaza_si_hay_abonos_de_credito() {
        let (db, dir) = db_temporal("deshacer_abonos");
        let conn = db.conn.lock().unwrap();
        let sale_id = insertar_venta(&conn, 50.0, "efectivo", "completada", 50.0, "");
        conn.execute(
            "INSERT INTO credit_payments (sale_id, monto, created_at) VALUES (?1, 10.0, '2026-01-01 10:00:00')",
            rusqlite::params![sale_id],
        )
        .unwrap();
        let err = deshacer_venta_en(&conn, sale_id)
            .expect_err("debe rechazar");
        assert!(err.contains("abonos"));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deshacer_venta_rechaza_ventas_a_credito() {
        let (db, dir) = db_temporal("deshacer_credito");
        let conn = db.conn.lock().unwrap();
        let pendiente = insertar_venta(&conn, 50.0, "credito", "pendiente", 0.0, "Ana");
        let err = deshacer_venta_en(&conn, pendiente)
            .expect_err("debe rechazar la venta pendiente a crédito");
        assert!(err.contains("es una venta a crédito"));

        let completada = insertar_venta(&conn, 50.0, "credito", "completada", 50.0, "Ana");
        let err = deshacer_venta_en(&conn, completada)
            .expect_err("debe rechazar la venta completada a crédito");
        assert!(err.contains("es una venta a crédito"));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deshacer_venta_rechaza_venta_con_deuda_pendiente() {
        let (db, dir) = db_temporal("deshacer_deuda");
        let conn = db.conn.lock().unwrap();
        let sale_id = insertar_venta(&conn, 100.0, "efectivo", "completada", 30.0, "Ana");
        let err = deshacer_venta_en(&conn, sale_id)
            .expect_err("debe rechazar por deuda pendiente");
        assert!(err.contains("tiene deuda"));

        // También aplica cuando no hay cliente registrado.
        let sale_id2 = insertar_venta(&conn, 100.0, "efectivo", "completada", 0.0, "");
        let err = deshacer_venta_en(&conn, sale_id2)
            .expect_err("debe rechazar por deuda pendiente");
        assert!(err.contains("tiene deuda"));
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deshacer_venta_permitido_si_esta_completamente_pagada() {
        let (db, dir) = db_temporal("deshacer_ok");
        let conn = db.conn.lock().unwrap();
        let sale_id = insertar_venta(&conn, 50.0, "efectivo", "completada", 50.0, "");
        let res = deshacer_venta_en(&conn, sale_id);
        assert!(
            res.is_ok(),
            "la venta completada y totalmente pagada debe poder deshacerse"
        );
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editar_venta_credito_registra_tombstone_para_item_quitado() {
        let (db, dir) = db_temporal("editar_tombstone");
        let conn = db.conn.lock().unwrap();

        let p1 = insertar_producto(&conn, "Producto A", 8.0);
        let p2 = insertar_producto(&conn, "Producto B", 7.0);
        let sale_id = insertar_venta(&conn, 50.0, "credito", "pendiente", 0.0, "Ana");

        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, 2.0, 10.0, 20.0, 5.0, 10.0)",
            rusqlite::params![sale_id, p1],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, 3.0, 10.0, 30.0, 5.0, 15.0)",
            rusqlite::params![sale_id, p2],
        )
        .unwrap();
        let item_p2 = conn.last_insert_rowid();

        // Se conserva p1 (x2) y se quita p2.
        let input = EditarCreditoInput {
            sale_id,
            items: vec![EditarCreditoItem {
                product_id: p1,
                cantidad: 2.0,
            }],
        };
        let result = editar_venta_credito_en(&conn, &input)
            .expect("la edición debe tener éxito");
        assert_eq!(result.sale.total, 20.0);
        assert_eq!(result.items.len(), 1);

        // p2 ya no está en los items de la venta.
        let n_p2: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sale_items WHERE sale_id=?1 AND product_id=?2",
            rusqlite::params![sale_id, p2],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(n_p2, 0);

        // El ítem quitado tiene tombstone de sync.
        let n_tomb: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_tombstones WHERE tabla='sale_items' AND clave=?1",
            rusqlite::params![item_p2.to_string()],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(n_tomb, 1);

        // El stock de p2 se restauró (7 + 3 = 10).
        let stock_p2: f64 = conn.query_row(
            "SELECT cantidad FROM store_inventory WHERE product_id=?1",
            rusqlite::params![p2],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(stock_p2, 10.0);

        // El ítem de p1 sigue existiendo.
        let n_p1: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sale_items WHERE sale_id=?1 AND product_id=?2",
            rusqlite::params![sale_id, p1],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(n_p1, 1);

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn editar_venta_credito_error_al_recuperar_stock_hereda_rollback() {
        let (db, dir) = db_temporal("editar_rollback");
        let p1;
        let sale_id;
        {
            let conn = db.conn.lock().unwrap();
            // Se desactiva el FK para poder insertar un sale_item cuyo
            // producto no existe (fallo de restaurar_stock_tienda).
            conn.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
            p1 = insertar_producto(&conn, "Producto A", 5.0);
            sale_id = insertar_venta(&conn, 10.0, "credito", "pendiente", 0.0, "Ana");
            conn.execute(
                "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
                 VALUES (?1, 999, 2.0, 5.0, 10.0, 1.0, 8.0)",
                rusqlite::params![sale_id],
            )
            .unwrap();
        }
        let input = EditarCreditoInput {
            sale_id,
            items: vec![EditarCreditoItem {
                product_id: p1,
                cantidad: 1.0,
            }],
        };
        let result = db.with_transaction(|conn| editar_venta_credito_en(conn, &input));
        let err = result
            .expect_err("la edición debe fallar al no poder restaurar el stock");
        assert!(err.contains("No se pudo restaurar el stock"));

        // El rollback debe dejar la venta y su item original intactos.
        let conn = db.conn.lock().unwrap();
        let n_items: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sale_items WHERE sale_id=?1",
            rusqlite::params![sale_id],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(n_items, 1);
        let n_tombstones: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_tombstones WHERE tabla='sale_items'",
            [],
            |row| row.get(0),
        )
        .unwrap();
        assert_eq!(n_tombstones, 0);
        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
