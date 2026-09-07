use chrono::Local;
use serde::Serialize;
use tauri::State;
use crate::database::Database;

#[derive(Debug, Serialize)]
pub struct DashboardData {
    pub valor_inventario_general: f64,
    pub valor_inventario_tienda: f64,
    pub productos_almacen: i64,
    pub vendido_hoy: f64,
    pub ganancias_hoy: f64,
    pub dia_cerrado: bool,
    pub productos_por_categoria: Vec<CategoriaCount>,
    pub bajo_stock_general: i64,
    pub bajo_stock_tienda: i64,
    pub bajo_stock_general_lista: Vec<LowStockProduct>,
    pub bajo_stock_tienda_lista: Vec<LowStockProduct>,
}

#[derive(Debug, Serialize)]
pub struct CategoriaCount {
    pub categoria: String,
    pub cantidad: i64,
}

#[derive(Debug, Serialize)]
pub struct LowStockProduct {
    pub nombre: String,
    pub cantidad: f64,
    pub stock_minimo: f64,
    pub unidad_medida: String,
}

#[tauri::command]
pub fn obtener_dashboard(db: State<Database>) -> Result<DashboardData, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let hoy = Local::now().format("%Y-%m-%d").to_string();

    let dia_cerrado: bool = conn.query_row(
        "SELECT COUNT(*) FROM day_closures WHERE fecha = ?1",
        rusqlite::params![hoy],
        |row| row.get::<_, i64>(0),
    ).map_err(|e| e.to_string())? > 0;

    let valor_inventario_general: f64 = conn.query_row(
        "SELECT COALESCE(SUM(p.precio_unitario * (p.cantidad_general + COALESCE(wi.total, 0))), 0)
         FROM products p
         LEFT JOIN (
           SELECT product_id, SUM(cantidad) as total
           FROM warehouse_inventory
           GROUP BY product_id
         ) wi ON wi.product_id = p.id
         WHERE p.activo = 1",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let valor_inventario_tienda: f64 = conn.query_row(
        "SELECT COALESCE(SUM(COALESCE(si.precio_venta, p.precio_unitario) * si.cantidad), 0)
         FROM store_inventory si
         JOIN products p ON p.id = si.product_id AND p.activo = 1",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let vendido_hoy: f64 = if dia_cerrado {
        0.0
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(total), 0) FROM sales WHERE DATE(created_at) = ?1 AND COALESCE(estado, 'completada') = 'completada'",
            rusqlite::params![hoy],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?
    };

    let ganancias_hoy: f64 = if dia_cerrado {
        0.0
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(si.ganancia), 0)
             FROM sale_items si
             JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') = 'completada'",
            rusqlite::params![hoy],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?
    };

    let mut stmt = conn.prepare(
        "SELECT COALESCE(categoria, 'Sin categoría') as cat, COUNT(*) as cnt
         FROM products WHERE activo = 1
         GROUP BY cat
         ORDER BY cnt DESC"
    ).map_err(|e| e.to_string())?;

    let productos_por_categoria = stmt.query_map([], |row| {
        Ok(CategoriaCount {
            categoria: row.get(0)?,
            cantidad: row.get(1)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let bajo_stock_general: i64 = conn.query_row(
        "SELECT COUNT(*) FROM products p
         WHERE p.activo = 1 AND p.stock_minimo > 0
           AND p.cantidad_general <= COALESCE(p.stock_minimo,0)
           AND NOT EXISTS (SELECT 1 FROM store_inventory si WHERE si.product_id = p.id AND si.cantidad > 0)",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let bajo_stock_tienda: i64 = conn.query_row(
        "SELECT COUNT(*) FROM store_inventory si JOIN products p ON p.id = si.product_id AND p.activo = 1 WHERE si.cantidad <= si.stock_minimo AND si.stock_minimo > 0",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let mut stmt_gral = conn.prepare(
        "SELECT p.nombre, p.cantidad_general, COALESCE(p.stock_minimo,0), p.unidad_medida
         FROM products p
         WHERE p.activo = 1 AND p.stock_minimo > 0
           AND p.cantidad_general <= COALESCE(p.stock_minimo,0)
           AND NOT EXISTS (SELECT 1 FROM store_inventory si WHERE si.product_id = p.id AND si.cantidad > 0)
         ORDER BY p.nombre"
    ).map_err(|e| e.to_string())?;
    let bajo_stock_general_lista = stmt_gral.query_map([], |row| {
        Ok(LowStockProduct {
            nombre: row.get(0)?,
            cantidad: row.get(1)?,
            stock_minimo: row.get(2)?,
            unidad_medida: row.get(3)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut stmt_tienda = conn.prepare(
        "SELECT p.nombre, si.cantidad, si.stock_minimo, COALESCE(si.unidad_medida, p.unidad_medida)
         FROM store_inventory si
         JOIN products p ON p.id = si.product_id AND p.activo = 1
         WHERE si.cantidad <= si.stock_minimo AND si.stock_minimo > 0
         ORDER BY p.nombre"
    ).map_err(|e| e.to_string())?;
    let bajo_stock_tienda_lista = stmt_tienda.query_map([], |row| {
        Ok(LowStockProduct {
            nombre: row.get(0)?,
            cantidad: row.get(1)?,
            stock_minimo: row.get(2)?,
            unidad_medida: row.get(3)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    // Cantidad de productos con stock en el almacén general.
    let productos_almacen: i64 = conn.query_row(
        "SELECT COUNT(*) FROM products WHERE activo = 1 AND cantidad_general > 0",
        [],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    Ok(DashboardData {
        valor_inventario_general,
        valor_inventario_tienda,
        productos_almacen,
        vendido_hoy,
        ganancias_hoy,
        dia_cerrado,
        productos_por_categoria,
        bajo_stock_general,
        bajo_stock_tienda,
        bajo_stock_general_lista,
        bajo_stock_tienda_lista,
    })
}

#[tauri::command]
pub fn cerrar_dia(db: State<Database>) -> Result<(), String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        conn.execute(
            "INSERT OR IGNORE INTO day_closures (fecha, created_at) VALUES (?1, ?2)",
            rusqlite::params![hoy, now],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[tauri::command]
pub fn resetear_ventas_dia(db: State<Database>) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let ventas_ids: Vec<i64> = {
            let mut stmt = conn.prepare(
                "SELECT id FROM sales WHERE DATE(created_at) = ?1 AND COALESCE(estado, 'completada') = 'completada'"
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(rusqlite::params![hoy], |row| {
                row.get::<_, i64>(0)
            }).map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };

        if ventas_ids.is_empty() {
            return Err("No hay ventas hoy para resetear".to_string());
        }

        for sale_id in &ventas_ids {
            let items: Vec<(i64, f64)> = {
                let mut stmt = conn.prepare(
                    "SELECT product_id, cantidad FROM sale_items WHERE sale_id = ?1"
                ).map_err(|e| e.to_string())?;
                let rows = stmt.query_map(rusqlite::params![sale_id], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                }).map_err(|e| e.to_string())?;
                rows.filter_map(|r| r.ok()).collect()
            };

            for (product_id, cantidad) in &items {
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
                            "No se pudo restaurar stock del producto #{} al resetear ventas (ya no existe en el inventario)",
                            product_id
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
        }

        let placeholders = ventas_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let mut params = Vec::new();
        for id in &ventas_ids {
            params.push(rusqlite::types::Value::Integer(*id));
        }
        conn.execute(
            &format!("DELETE FROM sales WHERE id IN ({})", placeholders),
            rusqlite::params_from_iter(params),
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "DELETE FROM day_closures WHERE fecha = ?1",
            rusqlite::params![hoy],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('reset', ?1, ?2)",
            rusqlite::params![format!("Se resetearon {} ventas del día {}", ventas_ids.len(), hoy), now],
        ).map_err(|e| e.to_string())?;

        Ok(format!("Se resetearon {} ventas y se restauró el inventario de tienda", ventas_ids.len()))
    })
}