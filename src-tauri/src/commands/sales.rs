use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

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
}

#[derive(Debug, Serialize)]
pub struct SaleResult {
    pub sale: Sale,
    pub items: Vec<SaleItem>,
}

#[tauri::command]
pub fn crear_venta(db: State<Database>, input: SaleInput) -> Result<SaleResult, String> {
    db.licencia.validar()?;
    if input.items.is_empty() {
        return Err("El carrito está vacío".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        crate::commands::history::capturar_inicio_dia(conn)?;
        let dependiente = input.dependiente.unwrap_or_default();
        let cliente = input.cliente.unwrap_or_default();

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

        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, created_at, subida_lan) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, now, subida_lan],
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

            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                rusqlite::params![cantidad, now, product_id],
            ).map_err(|e| e.to_string())?;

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
            sale: Sale { id: sale_id, total, dependiente, created_at: now, modo_pago, monto_transferencia, monto_efectivo },
            items: items_result,
        })
    })
}

/// Deshace una venta concreta: restaura el stock de tienda de cada ítem,
/// elimina la venta (y sus movimientos `sale`) y retira su total de los
/// registros de caja. Deja un movement `undo` como auditoría.
/// No permite deshacer ventas a crédito que ya han sido cobradas (estado = 'completada').
#[tauri::command]
pub fn deshacer_venta(db: State<Database>, sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        crate::commands::history::capturar_inicio_dia(conn)?;

        let (total, created_at, modo_pago, estado): (f64, String, String, String) = conn.query_row(
            "SELECT total, created_at, COALESCE(modo_pago, 'efectivo'), COALESCE(estado, 'completada') FROM sales WHERE id=?1",
            rusqlite::params![sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|_| "La venta no existe o ya fue deshecha".to_string())?;

        // Bloquear deshacer ventas a crédito ya cobradas
        if modo_pago == "credito" && estado == "completada" {
            return Err("No se puede deshacer una venta a crédito ya cobrada. Use la función de cancelar crédito si está pendiente.".to_string());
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
    })
}

#[derive(Debug, Deserialize)]
pub struct CobrarCreditoInput {
    pub sale_id: i64,
    pub modo_pago: String,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct CobrarCreditoResult {
    pub sale_id: i64,
    pub total: f64,
    pub modo_pago: String,
    pub monto_transferencia: f64,
    pub monto_efectivo: f64,
}

/// Cobrar una venta a crédito pendiente: actualiza estado a 'completada', registra montos de pago
#[tauri::command]
pub fn cobrar_venta_credito(db: State<Database>, input: CobrarCreditoInput) -> Result<CobrarCreditoResult, String> {
    db.licencia.validar()?;

    let modo_pago = input.modo_pago;
    let monto_transferencia = r2(input.monto_transferencia.unwrap_or(0.0));
    let monto_efectivo = r2(input.monto_efectivo.unwrap_or(0.0));

    if !(monto_transferencia >= 0.0) {
        return Err("El monto de transferencia no puede ser negativo".to_string());
    }
    if !(monto_efectivo >= 0.0) {
        return Err("El monto en efectivo no puede ser negativo".to_string());
    }

    if modo_pago != "efectivo" && modo_pago != "transferencia" && modo_pago != "mixto" {
        return Err("Modo de pago inválido".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (total, estado, cliente): (f64, String, String) = conn.query_row(
            "SELECT total, estado, COALESCE(cliente, '') FROM sales WHERE id=?1",
            rusqlite::params![input.sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "La venta no existe".to_string())?;

        if estado != "pendiente" {
            return Err("Esta venta no está pendiente de cobro".to_string());
        }

        if modo_pago == "mixto" {
            let suma = monto_transferencia + monto_efectivo;
            if (suma - total).abs() > 0.01 {
                return Err(format!(
                    "Los montos de pago ({:.2}) no coinciden con el total de la venta ({:.2})",
                    suma, total
                ));
            }
        } else if modo_pago == "efectivo" && (monto_efectivo - total).abs() > 0.01 {
            return Err(format!(
                "El monto en efectivo ({:.2}) no coincide con el total de la venta ({:.2})",
                monto_efectivo, total
            ));
        } else if modo_pago == "transferencia" && (monto_transferencia - total).abs() > 0.01 {
            return Err(format!(
                "El monto de transferencia ({:.2}) no coincide con el total de la venta ({:.2})",
                monto_transferencia, total
            ));
        }

        conn.execute(
            "UPDATE sales SET estado = 'completada', modo_pago = ?1, monto_transferencia = ?2, monto_efectivo = ?3 WHERE id = ?4",
            rusqlite::params![modo_pago, monto_transferencia, monto_efectivo, input.sale_id],
        ).map_err(|e| e.to_string())?;

        let descripcion = if cliente.is_empty() {
            format!("Cobro de venta a crédito #{}: {} (${:.2})", input.sale_id, modo_pago, total)
        } else {
            format!("Cobro de venta a crédito #{} (Cliente: {}): {} (${:.2})", input.sale_id, cliente, modo_pago, total)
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
        })
    })
}

#[derive(Debug, Serialize, Clone)]
pub struct VentaCredito {
    pub id: i64,
    pub total: f64,
    pub dependiente: String,
    pub cliente: String,
    pub created_at: String,
    pub items: Vec<SaleItem>,
}

/// Listar ventas a crédito pendientes de cobro
#[tauri::command]
pub fn listar_ventas_credito(db: State<Database>) -> Result<Vec<VentaCredito>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(
        "SELECT id, total, COALESCE(dependiente, ''), COALESCE(cliente, ''), created_at
         FROM sales
         WHERE estado = 'pendiente'
         ORDER BY created_at DESC"
    ).map_err(|e| e.to_string())?;

    struct SaleRow {
        id: i64,
        total: f64,
        dependiente: String,
        cliente: String,
        created_at: String,
    }

    let sales: Vec<SaleRow> = stmt.query_map([], |row| {
        Ok(SaleRow {
            id: row.get(0)?,
            total: row.get(1)?,
            dependiente: row.get(2)?,
            cliente: row.get(3)?,
            created_at: row.get(4)?,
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

        let items = stmt2.query_map(rusqlite::params![sale.id], |row| {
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

        result.push(VentaCredito {
            id: sale.id,
            total: sale.total,
            dependiente: sale.dependiente,
            cliente: sale.cliente,
            created_at: sale.created_at,
            items,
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

/// Edita los items de una venta a crédito pendiente: restaura stock de items quitados,
/// descuenta stock de items nuevos/actualizados, recalcula total.
#[tauri::command]
pub fn editar_venta_credito(db: State<Database>, input: EditarCreditoInput) -> Result<SaleResult, String> {
    db.licencia.validar()?;
    if input.items.is_empty() {
        return Err("Debe haber al menos un item en la venta".to_string());
    }
    let mut productos_vistos = std::collections::HashSet::new();
    for item in &input.items {
        if !productos_vistos.insert(item.product_id) {
            return Err(format!(
                "El producto #{} aparece duplicado en la venta",
                item.product_id
            ));
        }
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (estado, _cliente, dependiente, created_at): (String, String, String, String) = conn.query_row(
            "SELECT estado, COALESCE(cliente, ''), COALESCE(dependiente, ''), created_at FROM sales WHERE id=?1",
            rusqlite::params![input.sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|_| "La venta no existe".to_string())?;

        if estado != "pendiente" {
            return Err("Solo se pueden editar ventas a crédito pendientes".to_string());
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
            let (nombre,): (String,) = conn.query_row(
                "SELECT p.nombre FROM products p WHERE p.id=?1",
                rusqlite::params![product_id],
                |row| Ok((row.get(0)?,)),
            ).unwrap_or_else(|_| (format!("Producto #{}", product_id),));

            restaurar_stock_tienda(conn, product_id, cant_anterior, precio_venta, &now)?;

            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
                 VALUES ('credit_edit_restore', ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    format!("Edición crédito #{}: se devolvió {}x '{}' al stock", input.sale_id, cant_anterior, nombre),
                    product_id, cant_anterior, input.sale_id, now
                ],
            ).map_err(|e| e.to_string())?;

            conn.execute(
                "DELETE FROM sale_items WHERE id = ?1",
                rusqlite::params![item_id],
            ).map_err(|e| e.to_string())?;
        }

        for (product_id, cantidad_nueva, precio, subtotal, precio_costo, ganancia, diff, nombre) in &new_items_data {
            let existing = conn.query_row(
                "SELECT id FROM sale_items WHERE sale_id=?1 AND product_id=?2",
                rusqlite::params![input.sale_id, product_id],
                |row| row.get::<_, i64>(0),
            ).ok();

            if let Some(item_id) = existing {
                conn.execute(
                    "UPDATE sale_items SET cantidad=?1, precio_unitario=?2, subtotal=?3, precio_costo=?4, ganancia=?5 WHERE id=?6",
                    rusqlite::params![cantidad_nueva, precio, subtotal, precio_costo, ganancia, item_id],
                ).map_err(|e| e.to_string())?;

                // Only adjust stock by the delta (diff), not the full quantity
                if *diff != 0.0 {
                    conn.execute(
                        "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                        rusqlite::params![diff, now, product_id],
                    ).map_err(|e| e.to_string())?;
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
                conn.execute(
                    "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    rusqlite::params![input.sale_id, product_id, cantidad_nueva, precio, subtotal, precio_costo, ganancia],
                ).map_err(|e| e.to_string())?;

                // New item: subtract full quantity
                conn.execute(
                    "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                    rusqlite::params![cantidad_nueva, now, product_id],
                ).map_err(|e| e.to_string())?;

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

        conn.execute(
            "UPDATE sales SET total = ?1 WHERE id = ?2",
            rusqlite::params![total, input.sale_id],
        ).map_err(|e| e.to_string())?;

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
            sale: Sale { id: input.sale_id, total, dependiente, created_at, modo_pago: "credito".to_string(), monto_transferencia: 0.0, monto_efectivo: 0.0 },
            items: items_result,
        })
    })
}

/// Cancela una venta a crédito pendiente: restaura todo el stock de los items,
/// elimina la venta y sus items, registra movement de cancelación.
#[tauri::command]
pub fn cancelar_venta_credito(db: State<Database>, sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (estado, cliente, total): (String, String, f64) = conn.query_row(
            "SELECT COALESCE(estado, 'completada'), COALESCE(cliente, ''), total FROM sales WHERE id=?1",
            rusqlite::params![sale_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "La venta no existe".to_string())?;

        if estado != "pendiente" {
            return Err("Solo se pueden cancelar ventas a crédito pendientes".to_string());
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
            restaurar_stock_tienda(conn, *product_id, *cantidad, *precio_venta, &now)?;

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
    })
}