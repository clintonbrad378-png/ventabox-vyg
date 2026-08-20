use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;
use crate::database::Database;
use crate::commands::products::ProductInput;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Warehouse {
    pub id: i64,
    pub nombre: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WarehouseInventoryItem {
    pub id: i64,
    pub warehouse_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub cantidad: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub updated_at: String,
}

#[tauri::command]
pub fn listar_almacenes(db: State<Database>) -> Result<Vec<Warehouse>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, nombre, created_at FROM warehouses ORDER BY nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(Warehouse {
            id: row.get(0)?,
            nombre: row.get(1)?,
            created_at: row.get(2)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[tauri::command]
pub fn crear_almacen(db: State<Database>, nombre: String) -> Result<Warehouse, String> {
    db.licencia.validar()?;
    if nombre.trim().is_empty() {
        return Err("El nombre del almacén es obligatorio".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        conn.execute(
            "INSERT INTO warehouses (nombre, created_at) VALUES (?1, ?2)",
            rusqlite::params![nombre.trim(), now],
        ).map_err(|e| {
            let msg = e.to_string();
            if msg.contains("UNIQUE") {
                format!("Ya existe un almacén con el nombre '{}'", nombre)
            } else {
                msg
            }
        })?;

        let id = conn.last_insert_rowid();
        Ok(Warehouse { id, nombre: nombre.trim().to_string(), created_at: now })
    })
}

#[tauri::command]
pub fn eliminar_almacen(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad > 0",
            rusqlite::params![id],
            |row| row.get(0),
        ).unwrap_or(0);

        conn.execute("DELETE FROM warehouse_inventory WHERE warehouse_id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM warehouses WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('delete', ?1, ?2)",
            rusqlite::params![
                format!("Se eliminó el almacén '{}' con {} producto(s) con stock", nombre_almacen, count),
                now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[tauri::command]
pub fn listar_inventario_almacen(db: State<Database>, warehouse_id: i64) -> Result<Vec<WarehouseInventoryItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT wi.id, wi.warehouse_id, p.id, p.nombre, COALESCE(p.categoria,''),
                wi.cantidad, p.unidad_medida, p.precio_unitario, wi.updated_at
         FROM warehouse_inventory wi
         JOIN products p ON p.id = wi.product_id AND p.activo = 1
         WHERE wi.warehouse_id = ?1 AND wi.cantidad > 0
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![warehouse_id], |row| {
        Ok(WarehouseInventoryItem {
            id: row.get(0)?,
            warehouse_id: row.get(1)?,
            product_id: row.get(2)?,
            nombre: row.get(3)?,
            categoria: row.get(4)?,
            cantidad: row.get(5)?,
            unidad_medida: row.get(6)?,
            precio_unitario: row.get(7)?,
            updated_at: row.get(8)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[derive(Debug, Deserialize)]
pub struct WarehouseTransferInput {
    pub warehouse_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

#[tauri::command]
pub fn transferir_desde_almacen(db: State<Database>, input: WarehouseTransferInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = r2(input.precio_venta);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if !(precio_venta > 0.0) {
        return Err("El precio de venta debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let (nombre, cant_almacen, um): (String, f64, String) = conn.query_row(
            "SELECT p.nombre, COALESCE(wi.cantidad, 0), p.unidad_medida
             FROM warehouse_inventory wi
             JOIN products p ON p.id = wi.product_id
             WHERE wi.warehouse_id=?1 AND wi.product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado en el almacén".to_string())?;

        if cant_almacen < cantidad {
            return Err(format!("Stock insuficiente en '{}': disponible {} {}, solicitado {}",
                nombre, cant_almacen, um, cantidad));
        }

        conn.execute(
            "UPDATE warehouse_inventory SET cantidad = cantidad - ?1, updated_at=?2 WHERE warehouse_id=?3 AND product_id=?4",
            rusqlite::params![cantidad, now, input.warehouse_id, input.product_id],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "DELETE FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2 AND cantidad <= 0",
            rusqlite::params![input.warehouse_id, input.product_id],
        ).map_err(|e| e.to_string())?;

        let existing: Option<(i64, f64)> = conn.query_row(
            "SELECT id, cantidad FROM store_inventory WHERE product_id=?1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if let Some((inv_id, cant_actual)) = existing {
            conn.execute(
                "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, updated_at=?3, origen_almacen=?4 WHERE id=?5",
                rusqlite::params![r2(cant_actual + cantidad), precio_venta, now, nombre_almacen, inv_id],
            ).map_err(|e| e.to_string())?;
            if let Some(sm) = stock_minimo {
                conn.execute(
                    "UPDATE store_inventory SET stock_minimo=?1, updated_at=?2 WHERE id=?3",
                    rusqlite::params![sm, now, inv_id],
                ).map_err(|e| e.to_string())?;
            }
        } else {
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, updated_at, origen_almacen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![input.product_id, cantidad, stock_minimo.unwrap_or(0.0), precio_venta, now, nombre_almacen],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('transfer', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Transferencia desde '{}': {} {} de '{}' a tienda (P.Venta: ${:.2})",
                    nombre_almacen, cantidad, um, nombre, precio_venta),
                input.product_id, cantidad, um, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!("Transferencia desde '{}' completada: {} {} de '{}'", nombre_almacen, cantidad, um, nombre))
    })
}

#[derive(Debug, Deserialize)]
pub struct WarehouseEntryInput {
    pub warehouse_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub nuevo_costo: Option<f64>,
}

#[tauri::command]
pub fn entrar_a_almacen(db: State<Database>, input: WarehouseEntryInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let nuevo_costo = input.nuevo_costo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let (nombre, um, costo_anterior): (String, String, f64) = conn.query_row(
            "SELECT nombre, unidad_medida, precio_unitario FROM products WHERE id=?1 AND activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado o inactivo".to_string())?;

        if let Some(costo) = nuevo_costo {
            conn.execute(
                "UPDATE products SET precio_unitario = ?1, updated_at = ?2 WHERE id=?3",
                rusqlite::params![costo, now, input.product_id],
            ).map_err(|e| e.to_string())?;
        }

        let existing: Option<(i64, f64)> = conn.query_row(
            "SELECT id, cantidad FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if let Some((inv_id, cant_actual)) = existing {
            conn.execute(
                "UPDATE warehouse_inventory SET cantidad=?1, updated_at=?2 WHERE id=?3",
                rusqlite::params![r2(cant_actual + cantidad), now, inv_id],
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![input.warehouse_id, input.product_id, cantidad, now, now],
            ).map_err(|e| e.to_string())?;
        }

        let data = json!({
            "destino": "almacen",
            "warehouse_id": input.warehouse_id,
            "costo_anterior": costo_anterior,
        });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Entraron {} {} de '{}' al almacén '{}'", cantidad, um, nombre, nombre_almacen),
                input.product_id, cantidad, um, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!("Entraron {} {} de '{}' al almacén '{}'", cantidad, um, nombre, nombre_almacen))
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProductoAlmacenDisponible {
    pub id: i64,
    pub nombre: String,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
}

#[tauri::command]
pub fn listar_productos_para_almacen(db: State<Database>, _warehouse_id: i64) -> Result<Vec<ProductoAlmacenDisponible>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.nombre, p.cantidad_general, p.unidad_medida, p.precio_unitario
         FROM products p
         WHERE p.activo = 1 AND (p.cantidad_general > 0)
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(ProductoAlmacenDisponible {
            id: row.get(0)?,
            nombre: row.get(1)?,
            cantidad_general: row.get(2)?,
            unidad_medida: row.get(3)?,
            precio_unitario: row.get(4)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WarehouseProductResult {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub warehouse_id: i64,
}

#[tauri::command]
pub fn crear_producto_en_almacen(db: State<Database>, warehouse_id: i64, input: ProductInput) -> Result<WarehouseProductResult, String> {
    db.licencia.validar()?;
    let precio_unitario = r2(input.precio_unitario);
    let cantidad_general = r2(input.cantidad_general);
    if input.nombre.trim().is_empty() {
        return Err("El nombre del producto es obligatorio".to_string());
    }
    if !(precio_unitario > 0.0) {
        return Err("El precio debe ser mayor a 0".to_string());
    }
    if !(cantidad_general >= 0.0) {
        return Err("La cantidad no puede ser negativa".to_string());
    }
    if input.unidad_medida.trim().is_empty() {
        return Err("La unidad de medida es obligatoria".to_string());
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let desc = input.descripcion.unwrap_or_default();
    let cat = input.categoria.unwrap_or_default();

    db.with_transaction(|conn| {
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        conn.execute(
            "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7)",
            rusqlite::params![input.nombre, desc, cat, precio_unitario, input.unidad_medida, now, now],
        ).map_err(|e| e.to_string())?;

        let product_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![warehouse_id, product_id, cantidad_general, now, now],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se creó el producto '{}' en el almacén '{}' ({})", input.nombre, nombre_almacen, input.unidad_medida),
                product_id, cantidad_general, input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(WarehouseProductResult {
            id: product_id,
            product_id,
            nombre: input.nombre,
            cantidad: cantidad_general,
            unidad_medida: input.unidad_medida,
            precio_unitario,
            warehouse_id,
        })
    })
}

#[tauri::command]
pub fn eliminar_producto_de_almacen(db: State<Database>, product_id: i64, warehouse_id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        let nombre: String = conn.query_row(
            "SELECT p.nombre FROM products p WHERE p.id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "DELETE FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2",
            rusqlite::params![warehouse_id, product_id],
        ).map_err(|e| e.to_string())?;

        let remaining: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).unwrap_or(0);

        if remaining == 0 {
            conn.execute(
                "UPDATE products SET activo=0, updated_at=?1 WHERE id=?2",
                rusqlite::params![now, product_id],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at) VALUES ('delete', ?1, ?2, ?3)",
            rusqlite::params![format!("Se eliminó el producto '{}' del almacén", nombre), product_id, now],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[tauri::command]
pub fn descontinuar_sin_stock_almacen(db: State<Database>, warehouse_id: i64) -> Result<i64, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad <= 0",
            rusqlite::params![warehouse_id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        if count == 0 { return Ok(0); }

        conn.execute(
            "DELETE FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad <= 0",
            rusqlite::params![warehouse_id],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('bulk_delete', ?1, ?2)",
            rusqlite::params![
                format!("Limpieza: {} producto(s) sin stock eliminados del almacén {}", count, warehouse_id),
                now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(count)
    })
}
