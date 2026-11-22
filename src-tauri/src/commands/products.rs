use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Product {
    pub id: i64,
    pub nombre: String,
    pub descripcion: String,
    pub categoria: String,
    pub precio_unitario: f64,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub stock_minimo: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ProductInput {
    pub nombre: String,
    pub descripcion: Option<String>,
    pub categoria: Option<String>,
    pub precio_unitario: f64,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub stock_minimo: Option<f64>,
}

fn capitalize_first(s: &str) -> String {
    let trimmed = s.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

pub fn validate_product_input(input: &ProductInput) -> Result<(), String> {
    if input.nombre.trim().is_empty() {
        return Err("El nombre del producto es obligatorio".to_string());
    }
    if !(input.precio_unitario > 0.0) {
        return Err("El precio debe ser mayor a 0".to_string());
    }
    if !(input.cantidad_general >= 0.0) {
        return Err("La cantidad no puede ser negativa".to_string());
    }
    if input.unidad_medida.trim().is_empty() {
        return Err("La unidad de medida es obligatoria".to_string());
    }
    Ok(())
}

pub fn check_nombre_duplicado(conn: &rusqlite::Connection, nombre: &str, exclude_id: Option<i64>) -> Result<(), String> {
    let count: i64 = match exclude_id {
        Some(id) => conn.query_row(
            "SELECT COUNT(*) FROM products WHERE LOWER(nombre) = LOWER(?1) AND activo = 1 AND id != ?2",
            rusqlite::params![nombre, id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?,
        None => conn.query_row(
            "SELECT COUNT(*) FROM products WHERE LOWER(nombre) = LOWER(?1) AND activo = 1",
            rusqlite::params![nombre],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?,
    };
    if count > 0 {
        return Err(format!("Ya existe un producto con el nombre '{}'", nombre));
    }
    Ok(())
}

#[tauri::command]
pub fn listar_productos(db: State<Database>) -> Result<Vec<Product>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
         "SELECT id, nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, COALESCE(stock_minimo,0), created_at, updated_at
          FROM products WHERE activo = 1 ORDER BY nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let prods = stmt.query_map([], |row| {
        Ok(Product {
            id: row.get(0)?,
            nombre: row.get(1)?,
            descripcion: row.get(2)?,
            categoria: row.get(3)?,
            precio_unitario: row.get(4)?,
            cantidad_general: row.get(5)?,
            unidad_medida: row.get(6)?,
            stock_minimo: row.get(7)?,
            created_at: row.get(8)?,
            updated_at: row.get(9)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(prods)
}

#[tauri::command]
pub fn crear_producto(db: State<Database>, input: ProductInput) -> Result<Product, String> {
    db.licencia.validar()?;
    let valid_input = ProductInput {
        precio_unitario: r2(input.precio_unitario),
        cantidad_general: r2(input.cantidad_general),
        stock_minimo: input.stock_minimo.map(r2),
        ..input
    };
    validate_product_input(&valid_input)?;
    let nombre_normalizado = capitalize_first(&valid_input.nombre);
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let desc = valid_input.descripcion.unwrap_or_default();
    let cat = valid_input.categoria.unwrap_or_default();
    let precio_unitario = valid_input.precio_unitario;
    let cantidad_general = valid_input.cantidad_general;

    let sm = valid_input.stock_minimo.unwrap_or(0.0);
    db.with_transaction(|conn| {
        check_nombre_duplicado(conn, &nombre_normalizado, None)?;
        conn.execute(
            "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![nombre_normalizado, desc, cat, precio_unitario, cantidad_general, valid_input.unidad_medida, sm, now, now],
        ).map_err(|e| e.to_string())?;

        let id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se creó el producto '{}' ({})", valid_input.nombre, valid_input.unidad_medida),
                id, cantidad_general, valid_input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        // Primera observación del costo (el propio costo de creación).
        crate::commands::pricing::registrar_observacion_costo(
            conn, id, precio_unitario, cantidad_general, &now,
        )?;

        Ok(Product {
            id,
            nombre: nombre_normalizado,
            descripcion: desc,
            categoria: cat,
            precio_unitario,
            cantidad_general,
            unidad_medida: valid_input.unidad_medida,
            stock_minimo: sm,
            created_at: now.clone(),
            updated_at: now,
        })
    })
}

#[tauri::command]
pub fn editar_producto(db: State<Database>, id: i64, input: ProductInput) -> Result<Product, String> {
    db.licencia.validar()?;
    let valid_input = ProductInput {
        precio_unitario: r2(input.precio_unitario),
        cantidad_general: r2(input.cantidad_general),
        stock_minimo: input.stock_minimo.map(r2),
        ..input
    };
    validate_product_input(&valid_input)?;
    let nombre_normalizado = capitalize_first(&valid_input.nombre);
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let desc = valid_input.descripcion.unwrap_or_default();
    let cat = valid_input.categoria.unwrap_or_default();
    let precio_unitario = valid_input.precio_unitario;
    let cantidad_general = valid_input.cantidad_general;

    let sm = valid_input.stock_minimo.unwrap_or(0.0);
    db.with_transaction(|conn| {
        let (old_created_at, _old_sm, costo_anterior): (String, f64, f64) = conn.query_row(
            "SELECT created_at, COALESCE(stock_minimo,0), precio_unitario FROM products WHERE id=?1", rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado".to_string())?;

        check_nombre_duplicado(conn, &nombre_normalizado, Some(id))?;

        conn.execute(
            "UPDATE products SET nombre=?1, descripcion=?2, categoria=?3, precio_unitario=?4, cantidad_general=?5, unidad_medida=?6, stock_minimo=?7, updated_at=?8 WHERE id=?9",
            rusqlite::params![nombre_normalizado, desc, cat, precio_unitario, cantidad_general, valid_input.unidad_medida, sm, now, id],
        ).map_err(|e| e.to_string())?;

        // Una edición manual es una corrección directa del costo, no una
        // compra: se observa para el historial y queda como costo vigente.
        if (precio_unitario - costo_anterior).abs() > f64::EPSILON {
            crate::commands::pricing::registrar_observacion_costo(conn, id, precio_unitario, 1.0, &now)?;
        }
        let precio_final = crate::commands::pricing::aplicar_ponderacion(conn, id, &now)?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('edit', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Se editó el producto '{}'", nombre_normalizado),
                id, cantidad_general, valid_input.unidad_medida, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(Product {
            id,
            nombre: nombre_normalizado,
            descripcion: desc,
            categoria: cat,
            precio_unitario: precio_final,
            cantidad_general,
            unidad_medida: valid_input.unidad_medida,
            stock_minimo: sm,
            created_at: old_created_at,
            updated_at: now,
        })
    })
}

#[tauri::command]
pub fn eliminar_producto(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        let nombre: String = conn.query_row(
            "SELECT nombre FROM products WHERE id=?1", rusqlite::params![id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        conn.execute("UPDATE products SET activo = 0, updated_at = ?1 WHERE id=?2", rusqlite::params![now, id])
            .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at) VALUES ('delete', ?1, ?2, ?3)",
            rusqlite::params![format!("Se eliminó el producto '{}'", nombre), id, now],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[tauri::command]
pub fn descontinuar_sin_stock(db: State<Database>) -> Result<i64, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        // Solo se descontinúan productos sin existencia en NINGÚN inventario:
        // general, tienda, almacenes y negocios. Las filas en 0 se conservan
        // por metadatos, así que hay que mirar la cantidad, no la existencia
        // de la fila.
        let sin_stock = "p.activo = 1 AND p.cantidad_general <= 0
               AND NOT EXISTS (SELECT 1 FROM store_inventory si WHERE si.product_id = p.id AND si.cantidad > 0)
               AND NOT EXISTS (SELECT 1 FROM warehouse_inventory wi WHERE wi.product_id = p.id AND wi.cantidad > 0)
               AND NOT EXISTS (SELECT 1 FROM negocio_inventory ni WHERE ni.product_id = p.id AND ni.cantidad > 0)";
        let count: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM products p WHERE {}", sin_stock),
            [],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        if count == 0 {
            return Ok(0);
        }
        conn.execute(
            &format!(
                "UPDATE products SET activo = 0, updated_at = ?1 WHERE {}",
                sin_stock.replace("p.", "products.")
            ),
            rusqlite::params![now],
        ).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('bulk_delete', ?1, ?2)",
            rusqlite::params![format!("Descontinuados automáticamente {} producto(s) sin stock", count), now],
        ).map_err(|e| e.to_string())?;
        Ok(count)
    })
}

#[tauri::command]
pub fn listar_categorias(db: State<Database>) -> Result<Vec<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT DISTINCT categoria FROM products WHERE activo = 1 AND categoria != '' ORDER BY categoria COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let cats = stmt.query_map([], |row| {
        row.get(0)
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(cats)
}
