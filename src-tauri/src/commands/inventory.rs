use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::State;
use crate::database::Database;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct StoreItem {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub precio_unitario: f64,
    pub precio_venta: f64,
    pub cantidad: f64,
    pub stock_minimo: f64,
    pub unidad_medida: String,
    pub updated_at: String,
    pub origen_almacen: String,
}

#[derive(Debug, Deserialize)]
pub struct TransferInput {
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GeneralInventoryItem {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
}

#[tauri::command]
pub fn listar_inventario_general_disponible(db: State<Database>) -> Result<Vec<GeneralInventoryItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    // NOTA: p.id se selecciona dos veces con alias (id, product_id) porque:
    // - El struct GeneralInventoryItem expone ambos campos `id` y `product_id` por compatibilidad
    // - El frontend usa `product_id` (p.id) para identificar el producto en transferencias
    // - Históricamente ambos leían row.get(0). Se mantiene así para no romper la API.
    // - Si se desacopla el struct en el futuro, se debe actualizar el frontend.
    let mut stmt = conn.prepare(
        "SELECT p.id as id, p.id as product_id, p.nombre, p.cantidad_general, p.unidad_medida, p.precio_unitario
         FROM products p
         WHERE p.activo = 1 AND p.cantidad_general > 0
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(GeneralInventoryItem {
            id: row.get(0)?,
            product_id: row.get(1)?,
            nombre: row.get(2)?,
            cantidad_general: row.get(3)?,
            unidad_medida: row.get(4)?,
            precio_unitario: row.get(5)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[tauri::command]
pub fn listar_inventario_tienda(db: State<Database>) -> Result<Vec<StoreItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
         "SELECT si.id, si.product_id, p.nombre, p.precio_unitario,
                 COALESCE(si.precio_venta, p.precio_unitario), si.cantidad, si.stock_minimo,
                 COALESCE(si.unidad_medida, p.unidad_medida), si.updated_at,
                 COALESCE(p.categoria, ''),
                 COALESCE(si.origen_almacen, '')
          FROM store_inventory si
          JOIN products p ON p.id = si.product_id AND p.activo = 1
          WHERE si.cantidad > 0
          ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(StoreItem {
            id: row.get(0)?,
            product_id: row.get(1)?,
            nombre: row.get(2)?,
            categoria: row.get(9)?,
            precio_unitario: row.get(3)?,
            precio_venta: row.get(4)?,
            cantidad: row.get(5)?,
            stock_minimo: row.get(6)?,
            unidad_medida: row.get(7)?,
            updated_at: row.get(8)?,
            origen_almacen: row.get(10)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[tauri::command]
pub fn transferir_a_tienda(db: State<Database>, input: TransferInput) -> Result<StoreItem, String> {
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

        let (nombre, cant_gral, um, _precio_costo): (String, f64, String, f64) = conn.query_row(
            "SELECT nombre, cantidad_general, unidad_medida, precio_unitario FROM products WHERE id=?1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|e| e.to_string())?;

        if cant_gral < cantidad {
            return Err(format!("Stock insuficiente en inventario general de '{}': disponible {} {}, solicitado {}",
                nombre, cant_gral, um, cantidad));
        }

        conn.execute(
            "UPDATE products SET cantidad_general = cantidad_general - ?1, updated_at = ?2 WHERE id=?3",
            rusqlite::params![cantidad, now, input.product_id],
        ).map_err(|e| e.to_string())?;

        let existing: Option<(i64, f64, f64)> = conn.query_row(
            "SELECT id, cantidad, precio_venta FROM store_inventory WHERE product_id=?1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).ok();

        if let Some((inv_id, cant_actual, _precio_actual)) = existing {
            conn.execute(
                "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, stock_minimo=?3, updated_at=?4 WHERE id=?5",
                rusqlite::params![
                    r2(cant_actual + cantidad),
                    precio_venta,
                    stock_minimo.unwrap_or(0.0),
                    now,
                    inv_id
                ],
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
                rusqlite::params![input.product_id, cantidad, stock_minimo.unwrap_or(0.0), precio_venta, um, now],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('transfer', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se transfirieron {} {} de '{}' a tienda (P.Venta: ${:.2})", cantidad, um, nombre, precio_venta),
                input.product_id, cantidad, um, now
            ],
        ).map_err(|e| e.to_string())?;

        let row = conn.query_row(
            "SELECT si.id, si.product_id, p.nombre, p.precio_unitario,
                    COALESCE(si.precio_venta, p.precio_unitario), si.cantidad, si.stock_minimo,
                    COALESCE(si.unidad_medida, p.unidad_medida), si.updated_at,
                    COALESCE(p.categoria, ''),
                    COALESCE(si.origen_almacen, '')
             FROM store_inventory si JOIN products p ON p.id = si.product_id
             WHERE si.product_id=?1",
            rusqlite::params![input.product_id],
            |row| Ok(StoreItem {
                id: row.get(0)?,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                categoria: row.get(9)?,
                precio_unitario: row.get(3)?,
                precio_venta: row.get(4)?,
                cantidad: row.get(5)?,
                stock_minimo: row.get(6)?,
                unidad_medida: row.get(7)?,
                updated_at: row.get(8)?,
                origen_almacen: row.get(10)?,
            }),
        ).map_err(|e| e.to_string())?;

        Ok(row)
    })
}

#[tauri::command]
pub fn ajustar_stock_tienda(db: State<Database>, id: i64, cantidad: f64, precio_venta: Option<f64>, stock_minimo: Option<f64>) -> Result<Option<StoreItem>, String> {
    db.licencia.validar()?;
    let cantidad = r2(cantidad);
    let precio_venta = precio_venta.map(r2);
    let stock_minimo = stock_minimo.map(r2);
    if !(cantidad >= 0.0) {
        return Err("La cantidad no puede ser negativa".to_string());
    }
    if let Some(pv) = precio_venta {
        if !(pv > 0.0) {
            return Err("El precio de venta debe ser mayor a 0".to_string());
        }
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (cantidad_anterior, precio_anterior, nombre, product_id, um, _categoria, _origen_almacen): (f64, f64, String, i64, String, String, String) = conn.query_row(
            "SELECT si.cantidad, COALESCE(si.precio_venta, p.precio_unitario), p.nombre, si.product_id, COALESCE(si.unidad_medida, p.unidad_medida),
                    COALESCE(p.categoria, ''), COALESCE(si.origen_almacen, '')
             FROM store_inventory si JOIN products p ON p.id = si.product_id
             WHERE si.id=?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
        ).map_err(|e| e.to_string())?;

        let delta = r2(cantidad - cantidad_anterior);
        let pv_final = r2(precio_venta.unwrap_or(precio_anterior));

        conn.execute(
            "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, updated_at=?3 WHERE id=?4",
            rusqlite::params![cantidad, pv_final, now, id],
        ).map_err(|e| e.to_string())?;

        if let Some(sm) = stock_minimo {
            conn.execute(
                "UPDATE store_inventory SET stock_minimo=?1, updated_at=?2 WHERE id=?3",
                rusqlite::params![sm, now, id],
            ).map_err(|e| e.to_string())?;
        }

        let mut desc = format!("Se ajustó stock de '{}': {} → {} {} ({:+} {})", nombre, cantidad_anterior, cantidad, um, delta, um);
        if let Some(pv) = precio_venta {
            if (pv - precio_anterior).abs() > f64::EPSILON {
                desc.push_str(&format!(" | Precio: ${:.2} → ${:.2}", precio_anterior, pv));
            }
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('stock_adjust', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![desc, product_id, delta, um, now],
        ).map_err(|e| e.to_string())?;

        // Si el stock queda en 0, la fila ya no debe aparecer en tienda:
        // se elimina y se devuelve None para que el frontend la quite del estado local.
        if cantidad == 0.0 {
            conn.execute(
                "DELETE FROM store_inventory WHERE id=?1",
                rusqlite::params![id],
            ).map_err(|e| e.to_string())?;
            return Ok(None);
        }

        let row = conn.query_row(
            "SELECT si.id, si.product_id, p.nombre, p.precio_unitario,
                    COALESCE(si.precio_venta, p.precio_unitario), si.cantidad, si.stock_minimo,
                    COALESCE(si.unidad_medida, p.unidad_medida), si.updated_at,
                    COALESCE(p.categoria, ''),
                    COALESCE(si.origen_almacen, '')
             FROM store_inventory si JOIN products p ON p.id = si.product_id
             WHERE si.id=?1",
            rusqlite::params![id],
            |row| Ok(StoreItem {
                id: row.get(0)?,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                categoria: row.get(9)?,
                precio_unitario: row.get(3)?,
                precio_venta: row.get(4)?,
                cantidad: row.get(5)?,
                stock_minimo: row.get(6)?,
                unidad_medida: row.get(7)?,
                updated_at: row.get(8)?,
                origen_almacen: row.get(10)?,
            }),
        ).map_err(|e| e.to_string())?;

        Ok(Some(row))
    })
}

#[derive(Debug, Deserialize)]
pub struct EntryInput {
    pub product_id: i64,
    pub cantidad: f64,
    pub nuevo_costo: Option<f64>,
    pub distribuidor_id: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct StoreEntryInput {
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: Option<f64>,
    pub nuevo_costo: Option<f64>,
    pub stock_minimo: Option<f64>,
    pub distribuidor_id: Option<i64>,
}

#[tauri::command]
pub fn entrar_a_tienda(db: State<Database>, input: StoreEntryInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = input.precio_venta.map(r2);
    let nuevo_costo = input.nuevo_costo.map(r2);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if let Some(pv) = precio_venta {
        if !(pv > 0.0) {
            return Err("El precio de venta debe ser mayor a 0".to_string());
        }
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (nombre, um, costo_anterior, pv_actual): (String, String, f64, f64) = conn.query_row(
            "SELECT p.nombre, p.unidad_medida, p.precio_unitario,
                    COALESCE(si.precio_venta, p.precio_unitario)
             FROM products p
             LEFT JOIN store_inventory si ON si.product_id = p.id
             WHERE p.id=?1 AND p.activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|_| "Producto no encontrado o inactivo".to_string())?;

        let precio_venta = precio_venta.unwrap_or(pv_actual);
        let pv_anterior = {
            let exists: bool = conn.query_row(
                "SELECT COUNT(*) FROM store_inventory WHERE product_id=?1",
                rusqlite::params![input.product_id],
                |row| row.get::<_, i64>(0),
            ).unwrap_or(0) > 0;
            if exists { Some(pv_actual) } else { None }
        };

        if let Some(costo) = nuevo_costo {
            conn.execute(
                "UPDATE products SET precio_unitario = ?1, updated_at = ?2 WHERE id=?3",
                rusqlite::params![costo, now, input.product_id],
            ).map_err(|e| e.to_string())?;
            // Observación de costo: sin distribuidor la registra esta entrada;
            // con distribuidor la registra registrar_compra_interna (abajo).
            if input.distribuidor_id.is_none() {
                crate::commands::pricing::registrar_observacion_costo(
                    conn, input.product_id, costo, cantidad, &now,
                )?;
                crate::commands::pricing::aplicar_ponderacion(conn, input.product_id, &now)?;
            }
        }

        let existing: Option<(i64, f64)> = conn.query_row(
            "SELECT id, cantidad FROM store_inventory WHERE product_id=?1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if let Some((inv_id, cant_actual)) = existing {
            conn.execute(
                "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, updated_at=?3 WHERE id=?4",
                rusqlite::params![r2(cant_actual + cantidad), precio_venta, now, inv_id],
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
                 VALUES (?1, ?2, 0, ?3, ?4, '')",
                rusqlite::params![input.product_id, cantidad, precio_venta, now],
            ).map_err(|e| e.to_string())?;
        }

        let data = json!({
            "destino": "tienda",
            "costo_anterior": costo_anterior,
            "precio_venta_anterior": pv_anterior,
        });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Entraron {} {} de '{}' al inventario de tienda (P.Venta: ${:.2})", cantidad, um, nombre, precio_venta),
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

        Ok(format!("Entraron {} {} de '{}' al inventario de tienda", cantidad, um, nombre))
    })
}

#[tauri::command]
pub fn entrar_producto(db: State<Database>, input: EntryInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let nuevo_costo = input.nuevo_costo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let (nombre, um, costo_anterior): (String, String, f64) = conn.query_row(
            "SELECT nombre, unidad_medida, precio_unitario FROM products WHERE id=?1 AND activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado o inactivo".to_string())?;

        conn.execute(
            "UPDATE products SET cantidad_general = cantidad_general + ?1, updated_at = ?2 WHERE id=?3",
            rusqlite::params![cantidad, now, input.product_id],
        ).map_err(|e| e.to_string())?;

        if let Some(costo) = nuevo_costo {
            conn.execute(
                "UPDATE products SET precio_unitario = ?1, updated_at = ?2 WHERE id=?3",
                rusqlite::params![costo, now, input.product_id],
            ).map_err(|e| e.to_string())?;
            // Observación de costo: sin distribuidor la registra esta entrada;
            // con distribuidor la registra registrar_compra_interna (abajo).
            if input.distribuidor_id.is_none() {
                crate::commands::pricing::registrar_observacion_costo(
                    conn, input.product_id, costo, cantidad, &now,
                )?;
                crate::commands::pricing::aplicar_ponderacion(conn, input.product_id, &now)?;
            }
        }

        let data = json!({
            "destino": "general",
            "costo_anterior": costo_anterior,
        });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Entraron {} {} de '{}' al inventario general", cantidad, um, nombre),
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

        Ok(format!("Entraron {} {} de '{}' al inventario general", cantidad, um, nombre))
    })
}

#[tauri::command]
pub fn descontinuar_sin_stock_tienda(db: State<Database>) -> Result<i64, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let products: Vec<(i64, String)> = {
            let mut stmt = conn.prepare(
                "SELECT si.product_id, p.nombre FROM store_inventory si
                 JOIN products p ON p.id = si.product_id
                 WHERE si.cantidad <= 0"
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?))
            }).map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };

        let count = products.len() as i64;
        if count == 0 { return Ok(0); }

        conn.execute(
            "DELETE FROM store_inventory WHERE cantidad <= 0",
            [],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('bulk_delete', ?1, ?2)",
            rusqlite::params![format!("Limpieza: {} producto(s) sin stock eliminados de tienda", count), now],
        ).map_err(|e| e.to_string())?;

        Ok(count)
    })
}

#[tauri::command]
pub fn eliminar_de_tienda(db: State<Database>, product_id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let nombre: String = conn.query_row(
            "SELECT nombre FROM products WHERE id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).map_err(|_| "Producto no encontrado".to_string())?;

        conn.execute(
            "DELETE FROM store_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at)
             VALUES ('delete', ?1, ?2, ?3)",
            rusqlite::params![
                format!("Se eliminó '{}' del inventario tienda", nombre),
                product_id, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[derive(Debug, Deserialize)]
pub struct CreateProductAndTransferInput {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub categoria: Option<String>,
    pub precio_unitario: f64,
    pub cantidad: f64,
    pub unidad_medida: String,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

/// Crea un producto y lo transfiere a tienda en una sola transacción.
/// Si algo falla a mitad, no queda el producto creado sin transferir
/// (antes eran dos comandos separados y podía quedar huérfano).
#[tauri::command]
pub fn crear_producto_y_transferir_a_tienda(db: State<Database>, input: CreateProductAndTransferInput) -> Result<StoreItem, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = r2(input.precio_venta);
    let precio_unitario = r2(input.precio_unitario);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if !(precio_venta > 0.0) {
        return Err("El precio de venta debe ser mayor a 0".to_string());
    }

    let product_input = crate::commands::products::ProductInput {
        nombre: input.nombre.clone(),
        descripcion: input.descripcion.clone(),
        categoria: input.categoria.clone(),
        precio_unitario,
        cantidad_general: cantidad,
        unidad_medida: input.unidad_medida.clone(),
        stock_minimo,
    };
    crate::commands::products::validate_product_input(&product_input)?;

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        crate::commands::products::check_nombre_duplicado(conn, &input.nombre.trim(), None)?;

        conn.execute(
            "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0.0, ?5, ?6, ?7, ?8)",
            rusqlite::params![input.nombre.trim(), input.descripcion.unwrap_or_default(), input.categoria.unwrap_or_default(), precio_unitario, input.unidad_medida, stock_minimo.unwrap_or(0.0), now, now],
        ).map_err(|e| e.to_string())?;

        let product_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se creó el producto '{}' ({})", input.nombre, input.unidad_medida),
                product_id, cantidad, input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
            rusqlite::params![product_id, cantidad, stock_minimo.unwrap_or(0.0), precio_venta, input.unidad_medida, now],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('transfer', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se transfirieron {} {} de '{}' a tienda (P.Venta: ${:.2})", cantidad, input.unidad_medida, input.nombre, precio_venta),
                product_id, cantidad, input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        let row = conn.query_row(
            "SELECT si.id, si.product_id, p.nombre, p.precio_unitario,
                    COALESCE(si.precio_venta, p.precio_unitario), si.cantidad, si.stock_minimo,
                    COALESCE(si.unidad_medida, p.unidad_medida), si.updated_at,
                    COALESCE(p.categoria, ''),
                    COALESCE(si.origen_almacen, '')
             FROM store_inventory si JOIN products p ON p.id = si.product_id
             WHERE si.product_id=?1",
            rusqlite::params![product_id],
            |row| Ok(StoreItem {
                id: row.get(0)?,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                categoria: row.get(9)?,
                precio_unitario: row.get(3)?,
                precio_venta: row.get(4)?,
                cantidad: row.get(5)?,
                stock_minimo: row.get(6)?,
                unidad_medida: row.get(7)?,
                updated_at: row.get(8)?,
                origen_almacen: row.get(10)?,
            }),
        ).map_err(|e| e.to_string())?;

        Ok(row)
    })
}