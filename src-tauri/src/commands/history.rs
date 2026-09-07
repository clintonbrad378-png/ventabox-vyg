use chrono::Local;
use serde::Serialize;
use tauri::State;
use crate::database::Database;

#[derive(Debug, Serialize, Clone)]
pub struct DaySummary {
    pub fecha: String,
    pub total_ventas: f64,
    pub cantidad_transacciones: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct SaleSummary {
    pub id: i64,
    pub total: f64,
    pub dependiente: String,
    pub created_at: String,
    pub modo_pago: Option<String>,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
    pub estado: String,
    pub cliente: String,
    pub items: Vec<SaleItemDetail>,
}

#[derive(Debug, Serialize, Clone)]
pub struct SaleItemDetail {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub precio_unitario: f64,
    pub subtotal: f64,
    pub precio_costo: f64,
    pub ganancia: f64,
}

#[tauri::command]
pub fn listar_resumen_dias(db: State<Database>) -> Result<Vec<DaySummary>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT DATE(created_at) as fecha, SUM(total) as total_ventas, COUNT(*) as cantidad
         FROM sales
         WHERE COALESCE(estado, 'completada') = 'completada'
         GROUP BY DATE(created_at)
         ORDER BY fecha DESC"
    ).map_err(|e| e.to_string())?;
    let dias = stmt.query_map([], |row| {
        Ok(DaySummary {
            fecha: row.get(0)?,
            total_ventas: row.get(1)?,
            cantidad_transacciones: row.get(2)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(dias)
}

#[tauri::command]
pub fn listar_ventas_del_dia(db: State<Database>, fecha: String) -> Result<Vec<SaleSummary>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, total, COALESCE(dependiente, ''), created_at, modo_pago, monto_transferencia, monto_efectivo, COALESCE(estado, 'completada'), COALESCE(cliente, '') FROM sales WHERE DATE(created_at) = ?1 ORDER BY created_at DESC"
    ).map_err(|e| e.to_string())?;

    struct SaleRow {
        id: i64, total: f64, dependiente: String, created_at: String,
        modo_pago: Option<String>, monto_transferencia: Option<f64>, monto_efectivo: Option<f64>,
        estado: String, cliente: String,
    }

    let sales: Vec<SaleRow> = stmt.query_map(
        rusqlite::params![fecha],
        |row| Ok(SaleRow {
            id: row.get(0)?, total: row.get(1)?, dependiente: row.get(2)?, created_at: row.get(3)?,
            modo_pago: row.get(4)?, monto_transferencia: row.get(5)?, monto_efectivo: row.get(6)?,
            estado: row.get(7)?, cliente: row.get(8)?,
        }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut result = Vec::new();
    for SaleRow { id, total, dependiente, created_at, modo_pago, monto_transferencia, monto_efectivo, estado, cliente } in sales {
        let mut stmt2 = conn.prepare(
            "SELECT si.id, si.product_id, p.nombre, si.cantidad, si.precio_unitario, si.subtotal,
                    COALESCE(si.precio_costo, 0), COALESCE(si.ganancia, 0)
             FROM sale_items si
             JOIN products p ON p.id = si.product_id
             WHERE si.sale_id = ?1"
        ).map_err(|e| e.to_string())?;

        let items = stmt2.query_map(rusqlite::params![id], |row| {
            Ok(SaleItemDetail {
                id: row.get(0)?,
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

        result.push(SaleSummary { id, total, dependiente, created_at, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, items });
    }

    Ok(result)
}

#[derive(Debug, Serialize)]
pub struct TodaySaleItem {
    pub nombre: String,
    pub cantidad: f64,
    pub subtotal: f64,
}

#[tauri::command]
pub fn listar_ventas_hoy(db: State<Database>) -> Result<Vec<TodaySaleItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let hoy = Local::now().format("%Y-%m-%d").to_string();

    let mut stmt = conn.prepare(
        "SELECT p.nombre, SUM(si.cantidad), SUM(si.subtotal)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         JOIN products p ON p.id = si.product_id
         WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') = 'completada'
         GROUP BY si.product_id
         ORDER BY SUM(si.subtotal) DESC"
    ).map_err(|e| e.to_string())?;

    let items = stmt.query_map(rusqlite::params![hoy], |row| {
        Ok(TodaySaleItem {
            nombre: row.get(0)?,
            cantidad: row.get(1)?,
            subtotal: row.get(2)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(items)
}

#[tauri::command]
pub fn limpiar_historial_ventas(db: State<Database>) -> Result<String, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let deleted = conn.execute("DELETE FROM sale_items", []).map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM sales", []).map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM day_closures", []).map_err(|e| e.to_string())?;
    Ok(format!("Historial de ventas limpiado ({} registros eliminados)", deleted))
}
