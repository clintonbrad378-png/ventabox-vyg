use chrono::Local;
use rusqlite::Connection;
use serde::Serialize;
use serde_json::Value;
use tauri::State;
use crate::database::Database;

#[derive(Debug, Serialize, Clone)]
pub struct Movement {
    pub id: i64,
    pub tipo: String,
    pub descripcion: String,
    pub product_id: Option<i64>,
    pub cantidad: Option<f64>,
    pub unidad_medida: Option<String>,
    pub referencia_id: Option<i64>,
    pub created_at: String,
}

#[tauri::command]
pub fn listar_movimientos(db: State<Database>) -> Result<Vec<Movement>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at
         FROM movements ORDER BY created_at DESC LIMIT 500"
    ).map_err(|e| e.to_string())?;
    let movs = stmt.query_map([], |row| {
        Ok(Movement {
            id: row.get(0)?,
            tipo: row.get(1)?,
            descripcion: row.get(2)?,
            product_id: row.get(3)?,
            cantidad: row.get(4)?,
            unidad_medida: row.get(5)?,
            referencia_id: row.get(6)?,
            created_at: row.get(7)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(movs)
}

#[tauri::command]
pub fn limpiar_movimientos(db: State<Database>) -> Result<String, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let deleted = conn.execute("DELETE FROM movements", []).map_err(|e| e.to_string())?;
    Ok(format!("Historial de movimientos limpiado ({} registros eliminados)", deleted))
}

/// Deshace una entrada de stock (`stock_entry`) o una merma (`waste`):
/// restaura el inventario afectado, elimina el registro original (y el
/// movement asociado) y deja un movement `undo` como auditoría.
#[tauri::command]
pub fn deshacer_movimiento(db: State<Database>, movement_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        crate::commands::history::capturar_inicio_dia(conn)?;
        let (tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, data, created_at): (String, String, Option<i64>, Option<f64>, Option<String>, Option<i64>, String, String) = conn.query_row(
            "SELECT tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, COALESCE(data,''), created_at
             FROM movements WHERE id=?1",
            rusqlite::params![movement_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?)),
        ).map_err(|_| "Movimiento no encontrado".to_string())?;

        let nombre = product_id.and_then(|pid| {
            conn.query_row(
                "SELECT nombre FROM products WHERE id=?1",
                rusqlite::params![pid],
                |row| row.get::<_, String>(0),
            ).ok()
        });
        let nombre = nombre.as_deref().unwrap_or("producto desconocido");

        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        match tipo.as_str() {
            "waste" => deshacer_merma(
                conn, movement_id, &descripcion, product_id, cantidad,
                unidad_medida.as_deref(), referencia_id, &created_at, &now, nombre,
            )?,
            "stock_entry" => deshacer_entrada(
                conn, movement_id, &descripcion, product_id, cantidad,
                unidad_medida.as_deref(), &data, &created_at, &now, nombre,
            )?,
            _ => return Err("Este tipo de movimiento no se puede deshacer".to_string()),
        }

        Ok("Movimiento deshecho correctamente".to_string())
    })
}

/// Restaura el stock de una merma al inventario de origen (general o tienda),
/// borra la fila `waste` y el movement, y registra el `undo`.
fn deshacer_merma(
    conn: &Connection,
    movement_id: i64,
    _descripcion: &str,
    product_id: Option<i64>,
    cantidad: Option<f64>,
    unidad_medida: Option<&str>,
    referencia_id: Option<i64>,
    created_at: &str,
    now: &str,
    nombre: &str,
) -> Result<(), String> {
    let product_id = product_id.ok_or("El movimiento no tiene producto asociado")?;
    let cantidad = cantidad.ok_or("El movimiento no tiene cantidad")?;
    let um = unidad_medida.unwrap_or("");

    let (waste_id, tipo_origen): (i64, String) = {
        let row = if let Some(rid) = referencia_id {
            conn.query_row(
                "SELECT id, tipo_origen FROM waste WHERE id=?1",
                rusqlite::params![rid],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).ok()
        } else {
            conn.query_row(
                "SELECT id, tipo_origen FROM waste
                 WHERE product_id=?1 AND cantidad=?2 AND created_at=?3
                 ORDER BY id DESC LIMIT 1",
                rusqlite::params![product_id, cantidad, created_at],
                |row| Ok((row.get(0)?, row.get(1)?)),
            ).ok()
        };
        row.ok_or("No se encontró el registro de merma asociado a este movimiento")?
    };

    if tipo_origen == "general" {
        conn.execute(
            "UPDATE products SET cantidad_general = cantidad_general + ?1, updated_at = ?2 WHERE id=?3",
            rusqlite::params![cantidad, now, product_id],
        ).map_err(|e| e.to_string())?;
    } else {
        let updated = conn.execute(
            "UPDATE store_inventory SET cantidad = cantidad + ?1, updated_at = ?2 WHERE product_id=?3",
            rusqlite::params![cantidad, now, product_id],
        ).map_err(|e| e.to_string())?;
        if updated == 0 {
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 SELECT ?1, ?2, 0, p.precio_unitario, p.unidad_medida, ?3, ''
                 FROM products p WHERE p.id = ?1",
                rusqlite::params![product_id, cantidad, now],
            ).map_err(|e| e.to_string())?;
        }
    }

    conn.execute("DELETE FROM waste WHERE id=?1", rusqlite::params![waste_id])
        .map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM movements WHERE id=?1", rusqlite::params![movement_id])
        .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
         VALUES ('undo', ?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            format!("Se deshizo la merma de {} {} de '{}'", cantidad, um, nombre),
            product_id, cantidad, um, now
        ],
    ).map_err(|e| e.to_string())?;

    Ok(())
}

/// Resta el stock de una entrada al destino correspondiente (inventario
/// general, tienda o almacén). Para movimientos nuevos usa el snapshot
/// `data` (JSON) y para los viejos deduce el destino de la descripción.
/// Si el stock actual no alcanza para restar la cantidad, bloquea.
fn deshacer_entrada(
    conn: &Connection,
    movement_id: i64,
    descripcion: &str,
    product_id: Option<i64>,
    cantidad: Option<f64>,
    unidad_medida: Option<&str>,
    data_json: &str,
    created_at: &str,
    now: &str,
    nombre: &str,
) -> Result<(), String> {
    let product_id = product_id.ok_or("El movimiento no tiene producto asociado")?;
    let cantidad = cantidad.ok_or("El movimiento no tiene cantidad")?;
    let um = unidad_medida.unwrap_or("");

    let data: Value = serde_json::from_str(data_json).unwrap_or(Value::Null);
    let data_destino = data.get("destino").and_then(|v| v.as_str());

    let (destino, warehouse_id): (String, Option<i64>) = match data_destino {
        Some("tienda") => ("tienda".to_string(), None),
        Some("almacen") => (
            "almacen".to_string(),
            data.get("warehouse_id").and_then(|v| v.as_i64()),
        ),
        _ if descripcion.contains("al almacén") => {
            let wh_name = descripcion.rsplit('\'').nth(1).unwrap_or("").trim().to_string();
            let wid: i64 = conn.query_row(
                "SELECT id FROM warehouses WHERE nombre=?1",
                rusqlite::params![wh_name],
                |row| row.get(0),
            ).map_err(|_| format!("No se encontró el almacén '{}' de esta entrada", wh_name))?;
            ("almacen".to_string(), Some(wid))
        }
        _ if descripcion.contains("al inventario de tienda") => ("tienda".to_string(), None),
        _ => ("general".to_string(), None),
    };

    // Verificar que el stock actual alcanza para restar la entrada.
    let stock_actual: f64 = match destino.as_str() {
        "general" => conn.query_row(
            "SELECT cantidad_general FROM products WHERE id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).map_err(|_| "Producto no encontrado".to_string())?,
        "tienda" => conn.query_row(
            "SELECT COALESCE(cantidad, 0) FROM store_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).unwrap_or(0.0),
        _ => conn.query_row(
            "SELECT COALESCE(cantidad, 0) FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2",
            rusqlite::params![warehouse_id.unwrap_or(0), product_id],
            |row| row.get(0),
        ).unwrap_or(0.0),
    };

    if stock_actual < cantidad {
        return Err(format!(
            "No se puede deshacer la entrada de '{}': el stock actual ({:.2} {}) es menor a la cantidad registrada ({:.2} {}). Probablemente ya se vendió o usó parte de esta entrada.",
            nombre, stock_actual, um, cantidad, um
        ));
    }

    match destino.as_str() {
        "general" => {
            conn.execute(
                "UPDATE products SET cantidad_general = cantidad_general - ?1, updated_at = ?2 WHERE id=?3",
                rusqlite::params![cantidad, now, product_id],
            ).map_err(|e| e.to_string())?;
        }
        "tienda" => {
            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                rusqlite::params![cantidad, now, product_id],
            ).map_err(|e| e.to_string())?;
            // Se conserva la fila en 0 para no perder sus metadatos.
        }
        _ => {
            let wid = warehouse_id.ok_or("No se pudo determinar el almacén de esta entrada")?;
            conn.execute(
                "UPDATE warehouse_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE warehouse_id=?3 AND product_id=?4",
                rusqlite::params![cantidad, now, wid, product_id],
            ).map_err(|e| e.to_string())?;
            // Se conserva la fila en 0 para no perder sus metadatos.
        }
    }

    // Restaurar costo anterior y/o precio de venta anterior si el snapshot los guardó.
    if let Some(costo) = data.get("costo_anterior").and_then(|v| v.as_f64()) {
        conn.execute(
            "UPDATE products SET precio_unitario = ?1, updated_at = ?2 WHERE id=?3",
            rusqlite::params![costo, now, product_id],
        ).map_err(|e| e.to_string())?;
    }
    if let Some(pv) = data.get("precio_venta_anterior").and_then(|v| v.as_f64()) {
        conn.execute(
            "UPDATE store_inventory SET precio_venta = ?1, updated_at = ?2 WHERE product_id=?3",
            rusqlite::params![pv, now, product_id],
        ).map_err(|e| e.to_string())?;
    }

    // La entrada registró una observación de costo; al deshacerla se elimina
    // para que un recálculo no vuelva a aplicar el costo de una compra que ya
    // no existe.
    conn.execute(
        "DELETE FROM price_history WHERE id = (
            SELECT id FROM price_history
            WHERE product_id=?1 AND cantidad=?2 AND created_at=?3
            ORDER BY id DESC LIMIT 1
        )",
        rusqlite::params![product_id, cantidad, created_at],
    ).map_err(|e| e.to_string())?;

    conn.execute("DELETE FROM movements WHERE id=?1", rusqlite::params![movement_id])
        .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
         VALUES ('undo', ?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            format!("Se deshizo la entrada de {} {} de '{}'", cantidad, um, nombre),
            product_id, cantidad, um, now
        ],
    ).map_err(|e| e.to_string())?;

    Ok(())
}