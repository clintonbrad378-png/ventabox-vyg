use chrono::{Datelike, Local, Months, NaiveDate};
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

fn validar_fecha(valor: &str, campo: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(valor.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{} debe tener formato AAAA-MM-DD", campo))
}

fn validar_rango(desde: &str, hasta: &str) -> Result<(), String> {
    let d = validar_fecha(desde, "La fecha inicial")?;
    let h = validar_fecha(hasta, "La fecha final")?;
    if h < d {
        return Err("La fecha final no puede ser anterior a la inicial".to_string());
    }
    Ok(())
}

fn validar_mes(mes: &str) -> Result<NaiveDate, String> {
    let mes = mes.trim();
    let fecha = NaiveDate::parse_from_str(&format!("{}-01", mes), "%Y-%m-%d")
        .map_err(|_| "El mes debe tener formato AAAA-MM".to_string())?;
    if fecha.format("%Y-%m").to_string() != mes {
        return Err("El mes debe tener formato AAAA-MM".to_string());
    }
    Ok(fecha)
}

fn validar_gasto(input: &ExpenseInput) -> Result<(), String> {
    let monto = r2(input.monto);
    if !monto.is_finite() || monto <= 0.0 {
        return Err("El monto debe ser mayor a 0".to_string());
    }
    if input.tipo != "recurring" && input.tipo != "one_time" {
        return Err("El tipo debe ser 'recurring' o 'one_time'".to_string());
    }
    if input.categoria.trim().is_empty() {
        return Err("La categoría es obligatoria".to_string());
    }
    if input.categoria.trim().len() > 60 {
        return Err("La categoría no puede superar los 60 caracteres".to_string());
    }
    let fecha = NaiveDate::parse_from_str(input.fecha.trim(), "%Y-%m-%d")
        .map_err(|_| "La fecha debe tener formato AAAA-MM-DD".to_string())?;
    if let Some(fin) = input.fecha_fin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let fin = NaiveDate::parse_from_str(fin, "%Y-%m-%d")
            .map_err(|_| "La fecha final debe tener formato AAAA-MM-DD".to_string())?;
        if fin < fecha {
            return Err("La fecha final no puede ser anterior a la inicial".to_string());
        }
    }
    if input.tipo == "recurring" {
        let frecuencia = input.frecuencia.as_deref().unwrap_or("");
        if !["monthly", "quarterly", "yearly"].contains(&frecuencia) {
            return Err("La frecuencia debe ser monthly, quarterly o yearly".to_string());
        }
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Expense {
    pub id: i64,
    pub tipo: String,
    pub categoria: String,
    pub descripcion: String,
    pub monto: f64,
    pub fecha: String,
    pub fecha_fin: Option<String>,
    pub frecuencia: Option<String>,
    pub activo: i32,
    pub incluir_en_calculo: i32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct ExpenseInput {
    pub tipo: String,
    pub categoria: String,
    pub descripcion: Option<String>,
    pub monto: f64,
    pub fecha: String,
    pub fecha_fin: Option<String>,
    pub frecuencia: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct ExpenseFilters {
    pub desde: Option<String>,
    pub hasta: Option<String>,
    pub categoria: Option<String>,
    pub tipo: Option<String>,
    pub solo_activos: Option<bool>,
    pub incluir_mermas: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ExpensePage {
    pub items: Vec<Expense>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct ExpenseSummary {
    pub total_gastos: f64,
    pub total_por_categoria: Vec<CategoriaTotal>,
    pub total_por_tipo: Vec<TipoTotal>,
}

#[derive(Debug, Serialize)]
pub struct CategoriaTotal {
    pub categoria: String,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct TipoTotal {
    pub tipo: String,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct NetProfitData {
    pub ganancia_bruta: f64,
    pub gastos_negocio: f64,
    pub mermas_incluidas: f64,
    pub ganancia_neta: f64,
    pub margen_neto_pct: f64,
    pub total_ventas: f64,
}

#[derive(Debug, Serialize)]
pub struct MonthlyEvolution {
    pub mes: String,
    pub ganancia_bruta: f64,
    pub gastos: f64,
    pub mermas: f64,
    pub ganancia_neta: f64,
}

#[tauri::command]
pub fn crear_gasto(db: State<Database>, input: ExpenseInput) -> Result<Expense, String> {
    db.licencia.validar()?;
    validar_gasto(&input)?;
    let monto = r2(input.monto);

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let descripcion = input.descripcion.unwrap_or_default().trim().to_string();
    let categoria = input.categoria.trim().to_string();
    let fecha = input.fecha.trim().to_string();
    let fecha_fin = input
        .fecha_fin
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty());
    let frecuencia = if input.tipo == "recurring" {
        input.frecuencia.map(|f| f.trim().to_string())
    } else {
        None
    };

    db.with_transaction(|conn| {
        conn.execute(
            "INSERT INTO business_expenses (tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, activo, incluir_en_calculo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![
                input.tipo,
                categoria,
                descripcion,
                monto,
                fecha,
                fecha_fin,
                frecuencia,
                1,
                1,
                now,
                now
            ],
        ).map_err(|e| e.to_string())?;

        let id = conn.last_insert_rowid();

        Ok(Expense {
            id,
            tipo: input.tipo,
            categoria,
            descripcion: descripcion.clone(),
            monto,
            fecha,
            fecha_fin,
            frecuencia,
            activo: 1,
            incluir_en_calculo: 1,
            created_at: now.clone(),
            updated_at: now,
        })
    })
}

#[tauri::command]
pub fn editar_gasto(db: State<Database>, id: i64, input: ExpenseInput) -> Result<Expense, String> {
    db.licencia.validar()?;
    validar_gasto(&input)?;
    let monto = r2(input.monto);

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let descripcion = input.descripcion.clone().unwrap_or_default().trim().to_string();
    let categoria = input.categoria.trim().to_string();
    let fecha = input.fecha.trim().to_string();
    let fecha_fin = input
        .fecha_fin
        .clone()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty());
    let frecuencia = if input.tipo == "recurring" {
        input.frecuencia.clone().map(|f| f.trim().to_string())
    } else {
        None
    };

    db.with_transaction(|conn| {
        let updated = conn.execute(
            "UPDATE business_expenses
             SET tipo = ?1, categoria = ?2, descripcion = ?3, monto = ?4, fecha = ?5, fecha_fin = ?6, frecuencia = ?7, updated_at = ?8
             WHERE id = ?9",
            rusqlite::params![
                input.tipo,
                categoria,
                descripcion,
                monto,
                fecha,
                fecha_fin,
                frecuencia,
                now,
                id
            ],
        ).map_err(|e| e.to_string())?;

        if updated == 0 {
            return Err("Gasto no encontrado".to_string());
        }

        let row = conn.query_row(
            "SELECT id, tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, activo, incluir_en_calculo, created_at, updated_at
             FROM business_expenses WHERE id = ?1",
            rusqlite::params![id],
            |row| Ok(Expense {
                id: row.get(0)?,
                tipo: row.get(1)?,
                categoria: row.get(2)?,
                descripcion: row.get(3)?,
                monto: row.get(4)?,
                fecha: row.get(5)?,
                fecha_fin: row.get(6)?,
                frecuencia: row.get(7)?,
                activo: row.get(8)?,
                incluir_en_calculo: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            }),
        ).map_err(|_| "Gasto no encontrado".to_string())?;

        Ok(row)
    })
}

#[tauri::command]
pub fn eliminar_gasto(db: State<Database>, id: i64) -> Result<String, String> {
    db.licencia.validar()?;

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        let updated = conn.execute(
            "UPDATE business_expenses SET activo = 0, updated_at = ?1 WHERE id = ?2 AND activo = 1",
            rusqlite::params![now, id],
        ).map_err(|e| e.to_string())?;

        if updated == 0 {
            return Err("Gasto no encontrado o ya eliminado".to_string());
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('expense_delete', ?1, ?2)",
            rusqlite::params![format!("Se eliminó el gasto #{}", id), now],
        ).map_err(|e| e.to_string())?;

        Ok(format!("Gasto #{} eliminado", id))
    })
}

#[tauri::command]
pub fn listar_gastos(db: State<Database>, filters: Option<ExpenseFilters>, page: Option<i64>, page_size: Option<i64>) -> Result<ExpensePage, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(50).clamp(1, 5000);
    let offset = (page - 1) * page_size;

    let f = filters.unwrap_or_default();
    let desde = f.desde.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    let hasta = f.hasta.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    if let (Some(d), Some(h)) = (desde.as_deref(), hasta.as_deref()) {
        validar_rango(d, h)?;
    } else if desde.is_some() || hasta.is_some() {
        return Err("Debes indicar la fecha inicial y la final".to_string());
    }
    let mut where_clauses = vec!["activo = 1".to_string()];
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = vec![];

    if let Some(desde) = desde {
        where_clauses.push(format!("fecha >= ?{}", params.len() + 1));
        params.push(Box::new(desde));
    }
    if let Some(hasta) = hasta {
        where_clauses.push(format!("fecha <= ?{}", params.len() + 1));
        params.push(Box::new(hasta));
    }
    if let Some(cat) = f.categoria {
        if !cat.is_empty() {
            where_clauses.push(format!("categoria = ?{}", params.len() + 1));
            params.push(Box::new(cat));
        }
    }
    if let Some(t) = f.tipo {
        if !t.is_empty() {
            where_clauses.push(format!("tipo = ?{}", params.len() + 1));
            params.push(Box::new(t));
        }
    }
    if let Some(solo_activos) = f.solo_activos {
        if !solo_activos {
            // Remove the default "activo = 1" clause
            where_clauses.retain(|c| c != "activo = 1");
        }
    }

    let where_sql = where_clauses.join(" AND ");

    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM business_expenses WHERE {}", where_sql),
        rusqlite::params_from_iter(params.iter().map(|p| p.as_ref())),
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(&format!(
        "SELECT id, tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, activo, incluir_en_calculo, created_at, updated_at
         FROM business_expenses WHERE {} ORDER BY fecha DESC, id DESC LIMIT ?{} OFFSET ?{}",
        where_sql,
        params.len() + 1,
        params.len() + 2,
    )).map_err(|e| e.to_string())?;

    let mut params_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    params_refs.push(&page_size);
    params_refs.push(&offset);

    let items = stmt.query_map(params_refs.as_slice(), |row| {
        Ok(Expense {
            id: row.get(0)?,
            tipo: row.get(1)?,
            categoria: row.get(2)?,
            descripcion: row.get(3)?,
            monto: row.get(4)?,
            fecha: row.get(5)?,
            fecha_fin: row.get(6)?,
            frecuencia: row.get(7)?,
            activo: row.get(8)?,
            incluir_en_calculo: row.get(9)?,
            created_at: row.get(10)?,
            updated_at: row.get(11)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(ExpensePage { items, total, page, page_size })
}

#[tauri::command]
pub fn obtener_resumen_gastos(db: State<Database>, desde: String, hasta: String) -> Result<ExpenseSummary, String> {
    validar_rango(&desde, &hasta)?;
    let desde = desde.trim().to_string();
    let hasta = hasta.trim().to_string();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(
        "SELECT categoria, COALESCE(SUM(monto), 0) as total
         FROM business_expenses
         WHERE activo = 1 AND incluir_en_calculo = 1 AND fecha >= ?1 AND fecha <= ?2
         GROUP BY categoria ORDER BY total DESC"
    ).map_err(|e| e.to_string())?;

    let total_por_categoria: Vec<CategoriaTotal> = stmt.query_map(rusqlite::params![desde, hasta], |row| {
        Ok(CategoriaTotal {
            categoria: row.get(0)?,
            total: row.get(1)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut stmt = conn.prepare(
        "SELECT tipo, COALESCE(SUM(monto), 0) as total
         FROM business_expenses
         WHERE activo = 1 AND incluir_en_calculo = 1 AND fecha >= ?1 AND fecha <= ?2
         GROUP BY tipo"
    ).map_err(|e| e.to_string())?;

    let total_por_tipo = stmt.query_map(rusqlite::params![desde, hasta], |row| {
        Ok(TipoTotal {
            tipo: row.get(0)?,
            total: row.get(1)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let total_gastos: f64 = total_por_categoria.iter().map(|c| c.total).sum();

    Ok(ExpenseSummary {
        total_gastos,
        total_por_categoria,
        total_por_tipo,
    })
}

#[tauri::command]
pub fn obtener_gastos_recurrentes_activos(db: State<Database>) -> Result<Vec<Expense>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    let mut stmt = conn.prepare(
        "SELECT id, tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, activo, incluir_en_calculo, created_at, updated_at
         FROM business_expenses
         WHERE activo = 1 AND tipo = 'recurring'
         ORDER BY categoria, fecha"
    ).map_err(|e| e.to_string())?;

    let items = stmt.query_map([], |row| {
        Ok(Expense {
            id: row.get(0)?,
            tipo: row.get(1)?,
            categoria: row.get(2)?,
            descripcion: row.get(3)?,
            monto: row.get(4)?,
            fecha: row.get(5)?,
            fecha_fin: row.get(6)?,
            frecuencia: row.get(7)?,
            activo: row.get(8)?,
            incluir_en_calculo: row.get(9)?,
            created_at: row.get(10)?,
            updated_at: row.get(11)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    Ok(items)
}

#[tauri::command]
pub fn generar_gastos_recurrentes_mes(db: State<Database>, mes: String) -> Result<String, String> {
    db.licencia.validar()?;
    let mes = mes.trim().to_string();
    validar_mes(&mes)?;

    db.with_transaction(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, incluir_en_calculo
             FROM business_expenses
             WHERE activo = 1 AND tipo = 'recurring'
               AND substr(fecha, 1, 7) <= ?1
               AND (fecha_fin IS NULL OR fecha_fin = '' OR substr(fecha_fin, 1, 7) >= ?1)"
        ).map_err(|e| e.to_string())?;

        let recurring = stmt.query_map(rusqlite::params![mes], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<String>>(6)?,
                row.get::<_, i32>(7)?,
            ))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();

        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let mut generated = 0;

        for (_id, categoria, descripcion, monto, fecha_inicio, _fecha_fin, frecuencia, incluir_en_calculo) in recurring {
            let should_generate = match frecuencia.as_deref() {
                Some("monthly") => true,
                Some("quarterly") => {
                    let start = NaiveDate::parse_from_str(&fecha_inicio, "%Y-%m-%d").ok();
                    let target = NaiveDate::parse_from_str(&format!("{}-01", mes), "%Y-%m-%d").ok();
                    if let (Some(s), Some(t)) = (start, target) {
                        let months_diff = (t.year() - s.year()) * 12 + (t.month() as i32 - s.month() as i32);
                        months_diff % 3 == 0
                    } else { false }
                }
                Some("yearly") => {
                    let start = NaiveDate::parse_from_str(&fecha_inicio, "%Y-%m-%d").ok();
                    let target = NaiveDate::parse_from_str(&format!("{}-01", mes), "%Y-%m-%d").ok();
                    if let (Some(s), Some(t)) = (start, target) {
                        t.month() == s.month()
                    } else { false }
                }
                _ => false,
            };

            if should_generate {
                let target_date = format!("{}-01", mes);
                // Check if a one-time expense for this recurring template and target month already exists.
                // We match on categoria + descripcion + fecha + monto to avoid false positives from
                // manually created expenses with the same description but different amount.
                let exists: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM business_expenses
                     WHERE tipo = 'one_time' AND categoria = ?1 AND fecha = ?2 AND descripcion = ?3 AND monto = ?4",
                    rusqlite::params![categoria, target_date, descripcion, r2(monto)],
                    |row| row.get(0),
                ).map_err(|e| e.to_string())?;

                if exists == 0 {
                    conn.execute(
                        "INSERT INTO business_expenses (tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia, activo, incluir_en_calculo, created_at, updated_at)
                         VALUES ('one_time', ?1, ?2, ?3, ?4, NULL, NULL, 1, ?5, ?6, ?6)",
                        rusqlite::params![categoria, descripcion, r2(monto), target_date, incluir_en_calculo, now],
                    ).map_err(|e| e.to_string())?;
                    generated += 1;
                }
            }
        }

        Ok(format!("Generados {} gastos recurrentes para {}", generated, mes))
    })
}

#[tauri::command]
pub fn obtener_ganancia_neta_periodo(db: State<Database>, desde: String, hasta: String, incluir_mermas: Option<bool>) -> Result<NetProfitData, String> {
    validar_rango(&desde, &hasta)?;
    let desde = desde.trim().to_string();
    let hasta = hasta.trim().to_string();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let incluir_mermas = incluir_mermas.unwrap_or(true);

    let ganancia_bruta: f64 = conn.query_row(
        "SELECT COALESCE(SUM(si.ganancia), 0)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         WHERE COALESCE(s.estado, 'completada') = 'completada'
           AND DATE(s.created_at) >= ?1 AND DATE(s.created_at) <= ?2",
        rusqlite::params![desde, hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let total_ventas: f64 = conn.query_row(
        "SELECT COALESCE(SUM(si.subtotal), 0)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         WHERE COALESCE(s.estado, 'completada') = 'completada'
           AND DATE(s.created_at) >= ?1 AND DATE(s.created_at) <= ?2",
        rusqlite::params![desde, hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let gastos_negocio: f64 = conn.query_row(
        "SELECT COALESCE(SUM(monto), 0)
         FROM business_expenses
         WHERE activo = 1 AND incluir_en_calculo = 1 AND fecha >= ?1 AND fecha <= ?2",
        rusqlite::params![desde, hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;

    let mermas_incluidas: f64 = if incluir_mermas {
        conn.query_row(
            "SELECT COALESCE(SUM(precio_costo * cantidad), 0)
             FROM waste
             WHERE incluir_en_calculo = 1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?
    } else {
        0.0
    };

    let ganancia_neta = ganancia_bruta - gastos_negocio - mermas_incluidas;
    let margen_neto_pct = if total_ventas > 0.0 { (ganancia_neta / total_ventas) * 100.0 } else { 0.0 };

    Ok(NetProfitData {
        ganancia_bruta: r2(ganancia_bruta),
        gastos_negocio: r2(gastos_negocio),
        mermas_incluidas: r2(mermas_incluidas),
        ganancia_neta: r2(ganancia_neta),
        margen_neto_pct: r2(margen_neto_pct),
        total_ventas: r2(total_ventas),
    })
}

#[tauri::command]
pub fn obtener_evolucion_mensual(db: State<Database>, meses: i64) -> Result<Vec<MonthlyEvolution>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut results = Vec::new();

    if meses < 1 {
        return Ok(results);
    }
    let meses = meses.min(120);
    let hoy = Local::now().date_naive();
    let inicio_actual = NaiveDate::from_ymd_opt(hoy.year(), hoy.month(), 1)
        .ok_or_else(|| "Fecha actual inválida".to_string())?;

    for i in 0..meses {
        let inicio = inicio_actual
            .checked_sub_months(Months::new(i as u32))
            .ok_or_else(|| "Rango de meses inválido".to_string())?;
        let siguiente = inicio
            .checked_add_months(Months::new(1))
            .ok_or_else(|| "Rango de meses inválido".to_string())?;
        let fin = siguiente - chrono::Duration::days(1);
        let mes_inicio = inicio.format("%Y-%m-%d").to_string();
        let mes_fin = fin.format("%Y-%m-%d").to_string();

        let ganancia_bruta: f64 = conn.query_row(
            "SELECT COALESCE(SUM(si.ganancia), 0)
             FROM sale_items si
             JOIN sales s ON s.id = si.sale_id
             WHERE COALESCE(s.estado, 'completada') = 'completada'
               AND DATE(s.created_at) >= ?1 AND DATE(s.created_at) <= ?2",
            rusqlite::params![mes_inicio, mes_fin],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        let gastos: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0)
             FROM business_expenses
             WHERE activo = 1 AND incluir_en_calculo = 1 AND fecha >= ?1 AND fecha <= ?2",
            rusqlite::params![mes_inicio, mes_fin],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        let mermas: f64 = conn.query_row(
            "SELECT COALESCE(SUM(precio_costo * cantidad), 0)
             FROM waste
             WHERE incluir_en_calculo = 1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![mes_inicio, mes_fin],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        let ganancia_neta = ganancia_bruta - gastos - mermas;

        results.push(MonthlyEvolution {
            mes: inicio.format("%Y-%m").to_string(),
            ganancia_bruta: r2(ganancia_bruta),
            gastos: r2(gastos),
            mermas: r2(mermas),
            ganancia_neta: r2(ganancia_neta),
        });
    }

    results.reverse();
    Ok(results)
}

#[tauri::command]
pub fn toggle_incluir_en_calculo_gasto(db: State<Database>, id: i64, valor: i32) -> Result<String, String> {
    db.licencia.validar()?;
    if valor != 0 && valor != 1 {
        return Err("El valor debe ser 0 o 1".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        let updated = conn.execute(
            "UPDATE business_expenses SET incluir_en_calculo = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![valor, now, id],
        ).map_err(|e| e.to_string())?;
        if updated == 0 {
            return Err("Gasto no encontrado".to_string());
        }
        Ok("Actualizado".to_string())
    })
}

#[tauri::command]
pub fn toggle_incluir_en_calculo_merma(db: State<Database>, id: i64, valor: i32) -> Result<String, String> {
    db.licencia.validar()?;
    if valor != 0 && valor != 1 {
        return Err("El valor debe ser 0 o 1".to_string());
    }

    db.with_transaction(|conn| {
        let updated = conn.execute(
            "UPDATE waste SET incluir_en_calculo = ?1 WHERE id = ?2",
            rusqlite::params![valor, id],
        ).map_err(|e| e.to_string())?;
        if updated == 0 {
            return Err("Merma no encontrada".to_string());
        }
        Ok("Actualizado".to_string())
    })
}