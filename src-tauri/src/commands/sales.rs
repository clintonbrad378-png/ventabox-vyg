use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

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
        let dependiente = input.dependiente.unwrap_or_default();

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

        let modo_pago = input.modo_pago.unwrap_or_else(|| "efectivo".to_string());
        let monto_transferencia = r2(input.monto_transferencia.unwrap_or(0.0));
        let monto_efectivo = r2(input.monto_efectivo.unwrap_or(total));

        if !(monto_transferencia >= 0.0) {
            return Err("El monto de transferencia no puede ser negativo".to_string());
        }
        if !(monto_efectivo >= 0.0) {
            return Err("El monto en efectivo no puede ser negativo".to_string());
        }
        if modo_pago == "mixto" {
            let suma = monto_transferencia + monto_efectivo;
            if (suma - total).abs() > 0.01 {
                return Err(format!(
                    "Los montos de pago ({:.2}) no coinciden con el total ({:.2})",
                    suma, total
                ));
            }
        }

        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![total, dependiente, modo_pago, monto_transferencia, monto_efectivo, now],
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

            conn.execute(
                "DELETE FROM store_inventory WHERE product_id=?1 AND cantidad <= 0",
                rusqlite::params![product_id],
            ).map_err(|e| e.to_string())?;

            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
                 VALUES ('sale', ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    format!("Venta #{}: se vendió {}x '{}' (ganancia: ${:.2})", sale_id, cantidad, nombre, ganancia),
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
#[tauri::command]
pub fn deshacer_venta(db: State<Database>, sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (total, created_at): (f64, String) = conn.query_row(
            "SELECT total, created_at FROM sales WHERE id=?1",
            rusqlite::params![sale_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(|_| "La venta no existe o ya fue deshecha".to_string())?;

        let items: Vec<(i64, f64, String)> = {
            let mut stmt = conn.prepare(
                "SELECT si.product_id, si.cantidad, p.nombre
                 FROM sale_items si
                 JOIN products p ON p.id = si.product_id
                 WHERE si.sale_id = ?1"
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(rusqlite::params![sale_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            }).map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };

        for (product_id, cantidad, nombre) in &items {
            let updated = conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad + ?1, updated_at = ?2 WHERE product_id = ?3",
                rusqlite::params![cantidad, now, product_id],
            ).map_err(|e| e.to_string())?;

            if updated == 0 {
                let inserted = conn.execute(
                    "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                     SELECT ?1, ?2, 0, p.precio_unitario, p.unidad_medida, ?3, ''
                     FROM products p WHERE p.id = ?1",
                    rusqlite::params![product_id, cantidad, now],
                ).map_err(|e| e.to_string())?;

                if inserted == 0 {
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
        }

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

        // Si la venta era de hoy y el día estaba cerrado, se reabre para que
        // los totales del día queden consistentes (igual que resetear_ventas_dia).
        if created_at.starts_with(&Local::now().format("%Y-%m-%d").to_string()) {
            conn.execute(
                "DELETE FROM day_closures WHERE fecha = ?1",
                rusqlite::params![Local::now().format("%Y-%m-%d").to_string()],
            ).map_err(|e| e.to_string())?;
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