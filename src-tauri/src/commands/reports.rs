use chrono::{Datelike, Local, NaiveDate};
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
    pub gastos: f64,
    pub mermas: f64,
    pub ganancia_neta_real: f64,
    pub evolucion: Vec<ReporteDia>,
    pub top: Vec<ReporteTop>,
}

#[derive(Debug, Serialize)]
pub struct ReporteDia {
    pub fecha: String,
    pub total: f64,
    pub ganancia: f64,
}

#[derive(Debug, Serialize)]
pub struct ReporteTop {
    pub product_id: i64,
    pub nombre: String,
    pub unidad_medida: String,
    pub cantidad: f64,
    pub total: f64,
    pub ganancia: f64,
}

fn fecha_inicio(periodo: &str) -> String {
    let now = Local::now();
    match periodo {
        "day" => now.format("%Y-%m-%d 00:00:00").to_string(),
        "week" => {
            // Semana ISO: lunes a domingo.
            let days_from_monday = now.weekday().num_days_from_monday();
            let monday = now - chrono::Duration::days(days_from_monday as i64);
            monday.format("%Y-%m-%d 00:00:00").to_string()
        }
        "month" => {
            format!("{}-{:02}-01 00:00:00", now.year(), now.month())
        }
        "year" => {
            format!("{}-01-01 00:00:00", now.year())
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
    pub desde: Option<String>,
    pub hasta: Option<String>,
}

/// Valida las fechas personalizadas. Si viene solo una de las dos, es un error
/// (antes se ignoraban en silencio y se mostraba el período predefinido).
fn validar_rango(params: &ReporteParams) -> Result<(), String> {
    let desde = params.desde.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let hasta = params.hasta.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match (desde, hasta) {
        (None, None) => Ok(()),
        (Some(d), Some(h)) => {
            let d = NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .map_err(|_| "La fecha inicial debe tener formato AAAA-MM-DD".to_string())?;
            let h = NaiveDate::parse_from_str(h, "%Y-%m-%d")
                .map_err(|_| "La fecha final debe tener formato AAAA-MM-DD".to_string())?;
            if h < d {
                return Err("La fecha final no puede ser anterior a la inicial".to_string());
            }
            Ok(())
        }
        _ => Err("Debes indicar la fecha inicial y la final".to_string()),
    }
}

// Rango efectivo: personalizado [desde, hasta] si viene completo,
// si no el preset del período.
fn rango_reporte(params: &ReporteParams) -> (String, String) {
    if let (Some(d), Some(h)) = (params.desde.as_ref(), params.hasta.as_ref()) {
        let d = d.trim();
        let h = h.trim();
        if !d.is_empty() && !h.is_empty() {
            return (format!("{} 00:00:00", d), format!("{} 23:59:59", h));
        }
    }
    (fecha_inicio(&params.periodo), fecha_fin(&params.periodo))
}

/// WHERE compartido por todas las consultas del reporte. Usa los alias `s`
/// (sales) y `p` (products) y empieza los parámetros en ?1/?2.
struct FiltroReporte {
    inicio: String,
    fin: String,
    where_sql: String,
    params: Vec<Box<dyn rusqlite::types::ToSql>>,
}

fn construir_filtro(params: &ReporteParams) -> FiltroReporte {
    let (inicio, fin) = rango_reporte(params);
    let mut where_clauses = vec![
        "s.created_at >= ?1".to_string(),
        "s.created_at <= ?2".to_string(),
    ];
    let mut sql_params: Vec<Box<dyn rusqlite::types::ToSql>> =
        vec![Box::new(inicio.clone()), Box::new(fin.clone())];

    if let Some(c) = params.categoria.as_ref().filter(|c| !c.is_empty()) {
        where_clauses.push(format!("p.categoria = ?{}", sql_params.len() + 1));
        sql_params.push(Box::new(c.clone()));
    }

    if let Some(wh_id) = params.warehouse_id {
        where_clauses.push(format!(
            "p.id IN (SELECT product_id FROM store_inventory WHERE origen_almacen = (SELECT nombre FROM warehouses WHERE id = ?{}))",
            sql_params.len() + 1
        ));
        sql_params.push(Box::new(wh_id));
    }

    FiltroReporte {
        inicio,
        fin,
        where_sql: where_clauses.join(" AND "),
        params: sql_params,
    }
}

fn build_report_query(
    conn: &rusqlite::Connection,
    filtro: &FiltroReporte,
) -> Result<Vec<ReporteItem>, String> {
    let query = format!(
        "SELECT p.nombre, p.unidad_medida,
                SUM(si.cantidad) as cantidad_vendida,
                SUM(si.subtotal) as total_recaudado,
                SUM(si.ganancia) as ganancia_neta
         FROM sale_items si
         JOIN products p ON p.id = si.product_id
         JOIN sales s ON s.id = si.sale_id
         WHERE {} AND COALESCE(s.estado, 'completada') = 'completada'
         GROUP BY si.product_id
         ORDER BY cantidad_vendida DESC",
        filtro.where_sql
    );

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        filtro.params.iter().map(|p| p.as_ref()).collect();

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

fn build_pago_query(
    conn: &rusqlite::Connection,
    filtro: &FiltroReporte,
) -> Result<ReportePago, String> {
    // Las ventas antiguas pueden tener monto_efectivo y monto_transferencia
    // en 0 aunque estén completadas. En ese caso se usa el total completo
    // según el modo de pago para que la caja no pierda dinero.
    let query = format!(
        "WITH filtered_sales AS (
            SELECT DISTINCT s.id, s.modo_pago, s.monto_transferencia, s.monto_efectivo, s.total
            FROM sales s
            JOIN sale_items si ON si.sale_id = s.id
            JOIN products p ON p.id = si.product_id
            WHERE {} AND COALESCE(s.estado, 'completada') = 'completada'
        )
        SELECT
            COUNT(*) as total_ventas,
            COALESCE(SUM(CASE WHEN modo_pago = 'efectivo' THEN 1 ELSE 0 END), 0) as ventas_efectivo,
            COALESCE(SUM(CASE WHEN modo_pago = 'mixto' THEN 1 ELSE 0 END), 0) as ventas_mixto,
            COALESCE(SUM(CASE
                WHEN COALESCE(monto_efectivo, 0) + COALESCE(monto_transferencia, 0) <= 0.005
                THEN CASE WHEN COALESCE(modo_pago, 'efectivo') = 'transferencia' THEN total ELSE 0 END
                ELSE COALESCE(monto_transferencia, 0) END), 0) as total_transferido,
            COALESCE(SUM(CASE
                WHEN COALESCE(monto_efectivo, 0) + COALESCE(monto_transferencia, 0) <= 0.005
                THEN CASE WHEN COALESCE(modo_pago, 'efectivo') = 'transferencia' THEN 0 ELSE total END
                ELSE COALESCE(monto_efectivo, 0) END), 0) as total_efectivo_cobrado,
            COALESCE(SUM(total), 0) as total_recaudado
        FROM filtered_sales",
        filtro.where_sql
    );

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        filtro.params.iter().map(|p| p.as_ref()).collect();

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
    validar_rango(&params)?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let filtro = construir_filtro(&params);

    let items = build_report_query(&conn, &filtro)?;
    let pago = build_pago_query(&conn, &filtro)?;
    let total_recaudado: f64 = items.iter().map(|i| i.total_recaudado).sum();
    let total_ganancia: f64 = items.iter().map(|i| i.ganancia_neta).sum();

    let params_refs: Vec<&dyn rusqlite::types::ToSql> =
        filtro.params.iter().map(|p| p.as_ref()).collect();

    // Evolución diaria del período (para gráficos), con los mismos filtros
    // de categoría/almacén que la tabla y los pagos.
    let mut stmt = conn.prepare(&format!(
        "SELECT DATE(s.created_at), COALESCE(SUM(si.subtotal), 0), COALESCE(SUM(si.ganancia), 0)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         JOIN products p ON p.id = si.product_id
         WHERE {} AND COALESCE(s.estado, 'completada') = 'completada'
         GROUP BY DATE(s.created_at) ORDER BY DATE(s.created_at)",
        filtro.where_sql
    )).map_err(|e| e.to_string())?;
    let evolucion: Vec<ReporteDia> = stmt.query_map(
        params_refs.as_slice(),
        |row| Ok(ReporteDia { fecha: row.get(0)?, total: row.get(1)?, ganancia: row.get(2)? }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    // Top productos por cantidad vendida (con los mismos filtros).
    let mut stmt = conn.prepare(&format!(
        "SELECT si.product_id, p.nombre, COALESCE(p.unidad_medida, ''),
                COALESCE(SUM(si.cantidad), 0), COALESCE(SUM(si.subtotal), 0), COALESCE(SUM(si.ganancia), 0)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         JOIN products p ON p.id = si.product_id
         WHERE {} AND COALESCE(s.estado, 'completada') = 'completada'
         GROUP BY si.product_id
         ORDER BY SUM(si.cantidad) DESC
         LIMIT 20",
        filtro.where_sql
    )).map_err(|e| e.to_string())?;
    let top: Vec<ReporteTop> = stmt.query_map(
        params_refs.as_slice(),
        |row| Ok(ReporteTop {
            product_id: row.get(0)?,
            nombre: row.get(1)?,
            unidad_medida: row.get(2)?,
            cantidad: row.get(3)?,
            total: row.get(4)?,
            ganancia: row.get(5)?,
        }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    // Gastos operativos + mermas del período (mismas reglas que Gastos).
    let dia_desde = filtro.inicio.chars().take(10).collect::<String>();
    let dia_hasta = filtro.fin.chars().take(10).collect::<String>();
    let gastos: f64 = conn.query_row(
        "SELECT COALESCE(SUM(monto), 0) FROM business_expenses
         WHERE activo=1 AND incluir_en_calculo=1 AND fecha >= ?1 AND fecha <= ?2",
        rusqlite::params![dia_desde, dia_hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    let mermas: f64 = conn.query_row(
        "SELECT COALESCE(SUM(precio_costo * cantidad), 0) FROM waste
         WHERE incluir_en_calculo=1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
        rusqlite::params![dia_desde, dia_hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    let ganancia_neta_real = total_ganancia - gastos - mermas;

    Ok(ReporteData {
        items, pago, total_recaudado, total_ganancia,
        gastos, mermas, ganancia_neta_real, evolucion, top,
    })
}
