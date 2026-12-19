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
    /// Bloqueado por el límite del Plan Básico (los datos se conservan).
    pub bloqueado: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WarehouseInventoryItem {
    pub id: i64,
    pub warehouse_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub descripcion: String,
    pub cantidad: f64,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub stock_minimo: f64,
    pub updated_at: String,
}

#[tauri::command]
pub fn listar_almacenes(db: State<Database>) -> Result<Vec<Warehouse>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, nombre, COALESCE(bloqueado,0), created_at FROM warehouses ORDER BY nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(Warehouse {
            id: row.get(0)?,
            nombre: row.get(1)?,
            bloqueado: row.get::<_, i64>(2)? != 0,
            created_at: row.get(3)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[tauri::command]
pub fn crear_almacen(db: State<Database>, nombre: String) -> Result<Warehouse, String> {
    let es_pro = db.licencia.validar()?.es_pro();
    if nombre.trim().is_empty() {
        return Err("El nombre del almacén es obligatorio".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        // Plan Básico: como máximo 1 almacén extra activo.
        crate::plan::validar_limite_almacenes(conn, es_pro)?;
        conn.execute(
            "INSERT INTO warehouses (nombre, created_at, bloqueado) VALUES (?1, ?2, 0)",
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
        Ok(Warehouse { id, nombre: nombre.trim().to_string(), bloqueado: false, created_at: now })
    })
}

/// Elige cuál almacén extra queda activo en Plan Básico; el resto se bloquea
/// (sin borrar datos) hasta una nueva renovación Pro.
#[tauri::command]
pub fn activar_almacen_plan(db: State<Database>, id: i64) -> Result<(), String> {
    let es_pro = db.licencia.validar()?.es_pro();
    db.with_transaction(|conn| crate::plan::activar_almacen(conn, es_pro, id))
}

#[tauri::command]
pub fn eliminar_almacen(db: State<Database>, id: i64) -> Result<(), String> {
    let data = db.licencia.validar()?;
    let es_pro = data.es_pro();
    let cajas_extra = data.cajas_extra;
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

        // Si se borra el único almacén extra activo, el Plan Básico debe
        // habilitar otro de los bloqueados sin perder sus datos.
        crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;

        Ok(())
    })
}

#[tauri::command]
pub fn listar_inventario_almacen(db: State<Database>, warehouse_id: i64) -> Result<Vec<WarehouseInventoryItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_almacen_operable(&conn, warehouse_id)?;
    let mut stmt = conn.prepare(
        "SELECT wi.id, wi.warehouse_id, p.id, p.nombre, COALESCE(p.categoria,''),
                COALESCE(p.descripcion,''), wi.cantidad, COALESCE(p.cantidad_general, 0),
                p.unidad_medida, p.precio_unitario, COALESCE(p.stock_minimo,0), wi.updated_at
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
            descripcion: row.get(5)?,
            cantidad: row.get(6)?,
            cantidad_general: row.get(7)?,
            unidad_medida: row.get(8)?,
            precio_unitario: row.get(9)?,
            stock_minimo: row.get(10)?,
            updated_at: row.get(11)?,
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
        crate::commands::history::capturar_inicio_dia(conn)?;

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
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

        // Se conserva la fila aunque quede en 0: mantiene el producto en el
        // catálogo del almacén y evita perder su información al volver a entrar.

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
pub struct WarehouseToNegocioInput {
    pub warehouse_id: i64,
    pub negocio_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

/// Distribuye stock desde un almacén hacia un punto de venta (negocio de la cadena).
/// Descuenta de `warehouse_inventory` y suma en `negocio_inventory`,
/// registrando el movimiento como `transfer_negocio` con el almacén de origen.
#[tauri::command]
pub fn transferir_desde_almacen_a_negocio(
    db: State<Database>,
    input: WarehouseToNegocioInput,
) -> Result<String, String> {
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

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;
        let (nombre_negocio,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![input.negocio_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

        let (nombre, cant_almacen, um): (String, f64, String) = conn.query_row(
            "SELECT p.nombre, COALESCE(wi.cantidad, 0), p.unidad_medida
             FROM warehouse_inventory wi
             JOIN products p ON p.id = wi.product_id
             WHERE wi.warehouse_id=?1 AND wi.product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado en el almacén".to_string())?;

        if cant_almacen < cantidad {
            return Err(format!(
                "Stock insuficiente en '{}': disponible {} {}, solicitado {}",
                nombre_almacen, cant_almacen, um, cantidad
            ));
        }

        conn.execute(
            "UPDATE warehouse_inventory SET cantidad = cantidad - ?1, updated_at=?2 WHERE warehouse_id=?3 AND product_id=?4",
            rusqlite::params![cantidad, now, input.warehouse_id, input.product_id],
        ).map_err(|e| e.to_string())?;

        // La fila en 0 se conserva para no perder el catálogo del almacén.

        conn.execute(
            "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, unidad_medida, ?6 FROM products WHERE id = ?2
             ON CONFLICT(negocio_id, product_id) DO UPDATE SET
                cantidad     = cantidad + excluded.cantidad,
                precio_venta = excluded.precio_venta,
                stock_minimo = excluded.stock_minimo,
                updated_at   = excluded.updated_at",
            rusqlite::params![
                input.negocio_id,
                input.product_id,
                cantidad,
                precio_venta,
                stock_minimo.unwrap_or(0.0),
                now
            ],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('transfer_negocio', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!(
                    "Distribución desde '{}': {} {} de '{}' al negocio '{}' (P.Venta: ${:.2})",
                    nombre_almacen, cantidad, um, nombre, nombre_negocio, precio_venta
                ),
                input.product_id, cantidad, um, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!(
            "{} {} de '{}' distribuido al negocio '{}' desde '{}'",
            cantidad, um, nombre, nombre_negocio, nombre_almacen
        ))
    })
}

#[derive(Debug, Deserialize)]
pub struct WarehouseEntryInput {
    pub warehouse_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub nuevo_costo: Option<f64>,
    pub distribuidor_id: Option<i64>,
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

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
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

        // El costo se registra antes de sumar el stock: la ponderación usa la
        // existencia previa a esta compra.
        let costo_compra = nuevo_costo.unwrap_or(costo_anterior);
        crate::commands::pricing::registrar_compra_costo(
            conn, input.product_id, costo_compra, cantidad, &now,
        )?;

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

        // Si se indicó distribuidor, se registra la compra (historial + catálogo).
        if let Some(dist_id) = input.distribuidor_id {
            let costo_final = nuevo_costo.unwrap_or(costo_anterior);
            let fecha_hoy = Local::now().format("%Y-%m-%d").to_string();
            crate::commands::distribuidores::registrar_compra_interna(
                conn, dist_id, None, &fecha_hoy, "", "", &[(input.product_id, cantidad, costo_final)], &now,
            )?;
        }

        Ok(format!("Entraron {} {} de '{}' al almacén '{}'", cantidad, um, nombre, nombre_almacen))
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProductoAlmacenDisponible {
    pub id: i64,
    pub nombre: String,
    pub categoria: String,
    pub descripcion: String,
    pub cantidad_general: f64,
    pub cantidad_en_almacen: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub stock_minimo: f64,
}

#[tauri::command]
pub fn listar_productos_para_almacen(db: State<Database>, warehouse_id: i64) -> Result<Vec<ProductoAlmacenDisponible>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_almacen_operable(&conn, warehouse_id)?;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.nombre, COALESCE(p.categoria,''), COALESCE(p.descripcion,''),
                p.cantidad_general, COALESCE(wi.cantidad, 0),
                p.unidad_medida, p.precio_unitario, COALESCE(p.stock_minimo, 0)
         FROM products p
         LEFT JOIN warehouse_inventory wi ON wi.product_id = p.id AND wi.warehouse_id = ?1
         WHERE p.activo = 1
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![warehouse_id], |row| {
        Ok(ProductoAlmacenDisponible {
            id: row.get(0)?,
            nombre: row.get(1)?,
            categoria: row.get(2)?,
            descripcion: row.get(3)?,
            cantidad_general: row.get(4)?,
            cantidad_en_almacen: row.get(5)?,
            unidad_medida: row.get(6)?,
            precio_unitario: row.get(7)?,
            stock_minimo: row.get(8)?,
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
    let stock_minimo = input.stock_minimo.map(r2).unwrap_or(0.0);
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
    // Mismo normalizado que el inventario general: primera letra en mayúscula
    // y sin duplicados (insensible a mayúsculas).
    let nombre_normalizado = {
        let trimmed = input.nombre.trim();
        let mut chars = trimmed.chars();
        match chars.next() {
            None => String::new(),
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        }
    };

    db.with_transaction(|conn| {
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        crate::commands::products::check_nombre_duplicado(conn, &nombre_normalizado, None)?;

        conn.execute(
            "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8)",
            rusqlite::params![nombre_normalizado, desc, cat, precio_unitario, input.unidad_medida, stock_minimo, now, now],
        ).map_err(|e| e.to_string())?;

        let product_id = conn.last_insert_rowid();

        // Existencia inicial del almacén con su costo (stock previo = 0).
        crate::commands::pricing::registrar_compra_costo(
            conn, product_id, precio_unitario, cantidad_general, &now,
        )?;

        conn.execute(
            "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![warehouse_id, product_id, cantidad_general, now, now],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se creó el producto '{}' en el almacén '{}' ({})", nombre_normalizado, nombre_almacen, input.unidad_medida),
                product_id, cantidad_general, input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(WarehouseProductResult {
            id: product_id,
            product_id,
            nombre: nombre_normalizado,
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
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
        let (nombre, costo, cantidad): (String, f64, f64) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, COALESCE(wi.cantidad, 0)
             FROM products p
             LEFT JOIN warehouse_inventory wi ON wi.product_id=p.id AND wi.warehouse_id=?2
             WHERE p.id=?1",
            rusqlite::params![product_id, warehouse_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|e| e.to_string())?;

        // Si aún queda existencia, quitarla del almacén sin registrarla como
        // merma haría desaparecer stock del negocio. Se registra la pérdida.
        if cantidad > 0.0 {
            conn.execute(
                "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'almacen', 1, ?5)",
                rusqlite::params![
                    product_id,
                    cantidad,
                    costo,
                    format!("Eliminado del almacén #{}", warehouse_id),
                    now
                ],
            ).map_err(|e| e.to_string())?;
        }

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
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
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
