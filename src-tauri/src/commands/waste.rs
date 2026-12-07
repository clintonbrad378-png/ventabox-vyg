use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WasteEntry {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub precio_costo: f64,
    pub destino: String,
    pub tipo_origen: String,
    pub incluir_en_calculo: i32,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct WasteInput {
    pub product_id: i64,
    pub cantidad: f64,
    pub destino: Option<String>,
    pub tipo_origen: String,
    pub incluir_en_calculo: Option<i32>,
}

#[tauri::command]
pub fn registrar_merma(db: State<Database>, input: WasteInput) -> Result<WasteEntry, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if input.tipo_origen != "general" && input.tipo_origen != "tienda" {
        return Err("El origen debe ser 'general' o 'tienda'".to_string());
    }
    let incluir = input.incluir_en_calculo.unwrap_or(1);
    if incluir != 0 && incluir != 1 {
        return Err("incluir_en_calculo debe ser 0 o 1".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        crate::commands::history::capturar_inicio_dia(conn)?;
        let destino = input.destino.unwrap_or_default().trim().to_string();

        let (nombre, precio_costo, um): (String, f64, String) = conn.query_row(
            "SELECT nombre, precio_unitario, unidad_medida FROM products WHERE id=?1 AND activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado o inactivo".to_string())?;

        if input.tipo_origen == "general" {
            let cant_gral: f64 = conn.query_row(
                "SELECT cantidad_general FROM products WHERE id=?1",
                rusqlite::params![input.product_id],
                |row| row.get(0),
            ).map_err(|e| e.to_string())?;

            if cant_gral < cantidad {
                return Err(format!("Stock insuficiente en inventario general de '{}': disponible {} {}", nombre, cant_gral, um));
            }

            conn.execute(
                "UPDATE products SET cantidad_general = cantidad_general - ?1, updated_at = ?2 WHERE id=?3",
                rusqlite::params![cantidad, now, input.product_id],
            ).map_err(|e| e.to_string())?;
        } else {
            let cant_tienda: f64 = conn.query_row(
                "SELECT COALESCE(cantidad, 0) FROM store_inventory WHERE product_id=?1",
                rusqlite::params![input.product_id],
                |row| row.get(0),
            ).map_err(|e| e.to_string())?;

            if cant_tienda < cantidad {
                return Err(format!("Stock insuficiente en tienda de '{}': disponible {} {}", nombre, cant_tienda, um));
            }

            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                rusqlite::params![cantidad, now, input.product_id],
            ).map_err(|e| e.to_string())?;

            // La fila en 0 se conserva para no perder precio de venta,
            // stock mínimo, unidad u origen. Los listados filtran > 0.
        }

        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![input.product_id, cantidad, precio_costo, destino, input.tipo_origen, incluir, now],
        ).map_err(|e| e.to_string())?;

        let id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at)
             VALUES ('waste', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Merma: {} {} de '{}' con destino '{}' (costo: ${:.2})", cantidad, um, nombre, destino, precio_costo),
                input.product_id, cantidad, um, id, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(WasteEntry {
            id,
            product_id: input.product_id,
            nombre,
            cantidad,
            precio_costo,
            destino,
            tipo_origen: input.tipo_origen,
            incluir_en_calculo: incluir,
            created_at: now,
        })
    })
}

#[derive(Debug, Serialize)]
pub struct WastePage {
    pub items: Vec<WasteEntry>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[tauri::command]
pub fn listar_mermas(db: State<Database>, page: Option<i64>, page_size: Option<i64>) -> Result<WastePage, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(50).clamp(1, 5000);
    let offset = (page - 1) * page_size;

    let total: i64 = conn.query_row(
        "SELECT COUNT(*) FROM waste",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(
        "SELECT w.id, w.product_id, COALESCE(p.nombre, 'Producto eliminado'), w.cantidad,
                w.precio_costo, w.destino, w.tipo_origen,
                COALESCE(w.incluir_en_calculo, 1), w.created_at
         FROM waste w
         LEFT JOIN products p ON p.id = w.product_id
         ORDER BY w.created_at DESC, w.id DESC
         LIMIT ?1 OFFSET ?2"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![page_size, offset], |row| {
        Ok(WasteEntry {
            id: row.get(0)?,
            product_id: row.get(1)?,
            nombre: row.get(2)?,
            cantidad: row.get(3)?,
            precio_costo: row.get(4)?,
            destino: row.get(5)?,
            tipo_origen: row.get(6)?,
            incluir_en_calculo: row.get(7)?,
            created_at: row.get(8)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(WastePage { items, total, page, page_size })
}
