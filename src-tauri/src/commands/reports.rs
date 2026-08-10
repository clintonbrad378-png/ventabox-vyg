use chrono::{Local, Datelike};
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;

#[derive(Debug, Serialize)]
pub struct ReporteItem {
    pub nombre: String,
    pub unidad_medida: String,
    pub cantidad_vendida: f64,
    pub total_recaudado: f64,
    pub ganancia_neta: f64,
}

#[derive(Debug, Serialize)]
pub struct ReportePago {
    pub total_ventas: i64,
    pub ventas_efectivo: i64,
    pub ventas_mixto: i64,
    pub total_transferido: f64,
    pub total_efectivo_cobrado: f64,
    pub total_recaudado: f64,
}

#[derive(Debug, Serialize)]
pub struct ReporteData {
    pub items: Vec<ReporteItem>,
    pub pago: ReportePago,
    pub total_recaudado: f64,
    pub total_ganancia: f64,
}

fn fecha_inicio(periodo: &str) -> String {
    let now = Local::now();
    match periodo {
        "day" => now.format("%Y-%m-%d 00:00:00").to_string(),
        "week" => {
            // La semana empieza el domingo (0 = domingo en num_days_from_sunday).
            let days_from_sunday = now.weekday().num_days_from_sunday();
            let sunday = now - chrono::Duration::days(days_from_sunday as i64);
            sunday.format("%Y-%m-%d 00:00:00").to_string()
        }
        "month" => {
            format!("{}-{:02}-01 00:00:00", now.year(), now.month())
        }
        _ => now.format("%Y-%m-%d 00:00:00").to_string(),
    }
}

fn fecha_fin(_periodo: &str) -> String {
    Local::now().format("%Y-%m-%d 23:59:59").to_string()
}

#[derive(Debug, Deserialize)]
pub struct ReporteParams {
    pub periodo: String,
    pub categoria: Option<String>,
    pub warehouse_id: Option<i64>,
}

fn build_report_query(conn: &rusqlite::Connection, params: &ReporteParams) -> Result<Vec<ReporteItem>, String> {
    let inicio = fecha_inicio(&params.periodo);
    let fin = fecha_fin(&params.periodo);
    let cat = params.categoria.as_ref().filter(|c| !c.is_empty());
    let wid = params.warehouse_id;

    let mut where_clauses = vec!["s.created_at >= ?1".to_string(), "s.created_at <= ?2".to_string()];
    let mut sql_params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
        Box::new(inicio.clone()),
        Box::new(fin.clone()),
    ];

    if let Some(c) = cat {
        where_clauses.push(format!("p.categoria = ?{}", sql_params.len() + 1));
        sql_params.push(Box::new(c.clone()));
    }

    if let Some(wh_id) = wid {
        where_clauses.push(format!(
            "p.id IN (SELECT product_id FROM store_inventory WHERE origen_almacen = (SELECT nombre FROM warehouses WHERE id = ?{}))",
            sql_params.len() + 1
        ));
        sql_params.push(Box::new(wh_id));
    }

    let query = format!(
        "SELECT p.nombre, p.unidad_medida,
                SUM(si.cantidad) as cantidad_vendida,
                SUM(si.subtotal) as total_recaudado,
                SUM(si.ganancia) as ganancia_neta
         FROM sale_items si
         JOIN products p ON p.id = si.product_id
         JOIN sales s ON s.id = si.sale_id
         WHERE {}
         GROUP BY si.product_id
         ORDER BY cantidad_vendida DESC",
        where_clauses.join(" AND ")
    );

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;

    let params_refs: Vec<&dyn rusqlite::types::ToSql> = sql_params.iter().map(|p| p.as_ref()).collect();

    let result: Vec<ReporteItem> = stmt.query_map(params_refs.as_slice(), |row| {
        Ok(ReporteItem {
            nombre: row.get(0)?,
            unidad_medida: row.get(1)?,
            cantidad_vendida: row.get(2)?,
            total_recaudado: row.get(3)?,
            ganancia_neta: row.get(4)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(result)
}

fn build_pago_query(conn: &rusqlite::Connection, params: &ReporteParams) -> Result<ReportePago, String> {
    let inicio = fecha_inicio(&params.periodo);
    let fin = fecha_fin(&params.periodo);
    let cat = params.categoria.as_ref().filter(|c| !c.is_empty());
    let wid = params.warehouse_id;

    let mut where_clauses = vec![
        "s.created_at >= ?1".to_string(),
        "s.created_at <= ?2".to_string(),
    ];
    let mut sql_params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
        Box::new(inicio.clone()),
        Box::new(fin.clone()),
    ];

    if let Some(c) = cat {
        where_clauses.push(format!("p.categoria = ?{}", sql_params.len() + 1));
        sql_params.push(Box::new(c.clone()));
    }

    if let Some(wh_id) = wid {
        where_clauses.push(format!(
            "p.id IN (SELECT product_id FROM store_inventory WHERE origen_almacen = (SELECT nombre FROM warehouses WHERE id = ?{}))",
            sql_params.len() + 1
        ));
        sql_params.push(Box::new(wh_id));
    }

    let query = format!(
        "WITH filtered_sales AS (
            SELECT DISTINCT s.id, s.modo_pago, s.monto_transferencia, s.monto_efectivo, s.total
            FROM sales s
            JOIN sale_items si ON si.sale_id = s.id
            JOIN products p ON p.id = si.product_id
            WHERE {}
        )
        SELECT
            COUNT(*) as total_ventas,
            COALESCE(SUM(CASE WHEN modo_pago = 'efectivo' THEN 1 ELSE 0 END), 0) as ventas_efectivo,
            COALESCE(SUM(CASE WHEN modo_pago = 'mixto' THEN 1 ELSE 0 END), 0) as ventas_mixto,
            COALESCE(SUM(monto_transferencia), 0) as total_transferido,
            COALESCE(SUM(monto_efectivo), 0) as total_efectivo_cobrado,
            COALESCE(SUM(total), 0) as total_recaudado
        FROM filtered_sales",
        where_clauses.join(" AND ")
    );

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let params_refs: Vec<&dyn rusqlite::types::ToSql> = sql_params.iter().map(|p| p.as_ref()).collect();

    stmt.query_row(params_refs.as_slice(), |row| {
        Ok(ReportePago {
            total_ventas: row.get(0)?,
            ventas_efectivo: row.get(1)?,
            ventas_mixto: row.get(2)?,
            total_transferido: row.get(3)?,
            total_efectivo_cobrado: row.get(4)?,
            total_recaudado: row.get(5)?,
        })
    }).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn obtener_reporte(db: State<Database>, params: ReporteParams) -> Result<ReporteData, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let items = build_report_query(&conn, &params)?;
    let pago = build_pago_query(&conn, &params)?;
    let total_recaudado: f64 = items.iter().map(|i| i.total_recaudado).sum();
    let total_ganancia: f64 = items.iter().map(|i| i.ganancia_neta).sum();
    Ok(ReporteData { items, pago, total_recaudado, total_ganancia })
}
