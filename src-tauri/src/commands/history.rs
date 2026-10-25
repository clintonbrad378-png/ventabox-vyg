use chrono::{Local, NaiveDate};
use serde::Serialize;
use tauri::State;
use crate::database::Database;
use crate::util::r2;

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
         WHERE COALESCE(estado, 'completada') IN ('completada', 'pendiente')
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
    db.with_transaction(|conn| {
        // Todo o nada: antes se borraban sale_items y luego podía fallar
        // sales por la FK de wifi_imports, dejando ventas sin detalle.
        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        // Registrar los borrados en la nube antes de eliminar las filas
        // locales: el sync los aplicará sin reemplazar tablas completas.
        conn.execute(
            "INSERT OR IGNORE INTO sync_tombstones (tabla, clave, created_at)
             SELECT 'sale_items', CAST(id AS TEXT), ?1 FROM sale_items",
            rusqlite::params![now],
        ).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO sync_tombstones (tabla, clave, created_at)
             SELECT 'sales', CAST(id AS TEXT), ?1 FROM sales",
            rusqlite::params![now],
        ).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR IGNORE INTO sync_tombstones (tabla, clave, created_at)
             SELECT 'day_closures', fecha, ?1 FROM day_closures",
            rusqlite::params![now],
        ).map_err(|e| e.to_string())?;

        let wifi = conn
            .execute("DELETE FROM wifi_imports", [])
            .map_err(|e| e.to_string())?;
        let items = conn
            .execute("DELETE FROM sale_items", [])
            .map_err(|e| e.to_string())?;
        let sales = conn
            .execute("DELETE FROM sales", [])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM day_closures", [])
            .map_err(|e| e.to_string())?;
        Ok(format!(
            "Historial de ventas limpiado ({} ventas y {} líneas eliminadas)",
            sales,
            items + wifi
        ))
    })
}

// ---------------------------------------------------------------------------
// Mi Caja: resumen de caja del día para el dependiente (solo ingresos, sin
// costos ni ganancias). `dependiente = None` = todos los del día.
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone)]
pub struct CajaKpis {
    pub total_recaudado: f64,
    pub total_efectivo: f64,
    pub total_transferencia: f64,
    pub num_ventas: i64,
    pub ticket_promedio: f64,
    pub pendiente_total: f64,
    pub num_pendientes: i64,
    pub dia_cerrado: bool,
}

#[derive(Debug, Serialize, Clone)]
pub struct CajaPorDependiente {
    pub dependiente: String,
    pub total: f64,
    pub efectivo: f64,
    pub transferencia: f64,
    pub num_ventas: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct CajaProducto {
    pub product_id: i64,
    pub nombre: String,
    pub unidad_medida: String,
    pub cantidad: f64,
    pub importe: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct CajaVenta {
    pub id: i64,
    pub created_at: String,
    pub dependiente: String,
    pub cliente: String,
    pub modo_pago: String,
    pub monto_efectivo: f64,
    pub monto_transferencia: f64,
    pub total: f64,
    pub estado: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct CajaPendiente {
    pub id: i64,
    pub cliente: String,
    pub total: f64,
    pub dependiente: String,
    pub created_at: String,
    pub num_items: i64,
}

#[derive(Debug, Serialize, Clone)]
pub struct ResumenCaja {
    pub fecha: String,
    pub kpis: CajaKpis,
    pub por_dependiente: Vec<CajaPorDependiente>,
    pub productos: Vec<CajaProducto>,
    pub ventas: Vec<CajaVenta>,
    pub pendientes: Vec<CajaPendiente>,
    pub dependientes: Vec<String>,
}

#[tauri::command]
pub fn resumen_caja(
    db: State<Database>,
    fecha: String,
    dependiente: Option<String>,
) -> Result<ResumenCaja, String> {
    if NaiveDate::parse_from_str(&fecha, "%Y-%m-%d").is_err() {
        return Err("Fecha inválida (AAAA-MM-DD)".to_string());
    }
    let filtro = dependiente.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    // Dependientes con ventas ese día (para el selector; ignora el filtro).
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT COALESCE(dependiente, '') FROM sales
             WHERE DATE(created_at) = ?1 AND COALESCE(estado, 'completada') IN ('completada', 'pendiente')
             ORDER BY 1",
        )
        .map_err(|e| e.to_string())?;
    let dependientes: Vec<String> = stmt
        .query_map(rusqlite::params![fecha], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    let filtro_sql = "AND (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)";

    // Ventas del día (completadas + pendientes).
    let sql_ventas = format!(
        "SELECT s.id, s.total, COALESCE(s.dependiente, ''), s.created_at,
                COALESCE(s.modo_pago, 'efectivo'), COALESCE(s.monto_transferencia, 0),
                COALESCE(s.monto_efectivo, 0), COALESCE(s.estado, 'completada'), COALESCE(s.cliente, '')
         FROM sales s
         WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
         {} ORDER BY s.created_at DESC",
        filtro_sql
    );
    let mut stmt = conn.prepare(&sql_ventas).map_err(|e| e.to_string())?;
    let ventas: Vec<CajaVenta> = stmt
        .query_map(rusqlite::params![fecha, filtro], |row| {
            Ok(CajaVenta {
                id: row.get(0)?,
                total: row.get(1)?,
                dependiente: row.get(2)?,
                created_at: row.get(3)?,
                modo_pago: row.get(4)?,
                monto_transferencia: row.get(5)?,
                monto_efectivo: row.get(6)?,
                estado: row.get(7)?,
                cliente: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    // Recaudado de las completadas del día.
    let mut total_efectivo = 0.0;
    let mut total_transferencia = 0.0;
    let mut total_vendido = 0.0;
    let mut num_ventas: i64 = 0;
    for v in &ventas {
        if v.estado == "completada" {
            // Ventas antiguas pueden tener ambos montos en 0 aunque estén
            // completadas; se usa el total según el modo para no perder caja.
            if v.monto_efectivo + v.monto_transferencia <= 0.005 {
                if v.modo_pago == "transferencia" {
                    total_transferencia += v.total;
                } else {
                    total_efectivo += v.total;
                }
            } else {
                total_efectivo += v.monto_efectivo;
                total_transferencia += v.monto_transferencia;
            }
            total_vendido += v.total;
            num_ventas += 1;
        }
    }

    // Cobros del día de créditos de días anteriores (dinero que también entró
    // a caja hoy). Se detectan por el movement 'credit_payment' del día.
    let sql_cobros = format!(
        "SELECT COALESCE(SUM(s.monto_efectivo), 0), COALESCE(SUM(s.monto_transferencia), 0)
         FROM sales s
         WHERE s.estado = 'completada' AND DATE(s.created_at) < ?1
           AND EXISTS (SELECT 1 FROM movements m WHERE m.tipo = 'credit_payment'
                       AND m.referencia_id = s.id AND DATE(m.created_at) = ?1)
         {}",
        filtro_sql
    );
    let (cobro_ef, cobro_tr): (f64, f64) = conn
        .query_row(&sql_cobros, rusqlite::params![fecha, filtro], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|e| e.to_string())?;
    total_efectivo += cobro_ef;
    total_transferencia += cobro_tr;
    let total_recaudado = r2(total_efectivo + total_transferencia);
    total_efectivo = r2(total_efectivo);
    total_transferencia = r2(total_transferencia);

    // Desglose por dependiente (completadas del día + sus cobros viejos).
    // El filtro aquí no aplica: el desglose siempre es global del día.
    let sql_dep =
        "SELECT COALESCE(s.dependiente, ''),
                COALESCE(SUM(CASE
                    WHEN COALESCE(s.monto_efectivo,0)+COALESCE(s.monto_transferencia,0) <= 0.005
                         AND COALESCE(s.modo_pago,'efectivo') <> 'transferencia'
                    THEN s.total ELSE COALESCE(s.monto_efectivo,0) END), 0),
                COALESCE(SUM(CASE
                    WHEN COALESCE(s.monto_efectivo,0)+COALESCE(s.monto_transferencia,0) <= 0.005
                    THEN CASE WHEN COALESCE(s.modo_pago,'efectivo')='transferencia' THEN s.total ELSE 0 END
                    ELSE COALESCE(s.monto_transferencia,0) END), 0),
                COUNT(*)
         FROM sales s
         WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') = 'completada'
         GROUP BY COALESCE(s.dependiente, '') ORDER BY 1";
    let mut stmt = conn.prepare(sql_dep).map_err(|e| e.to_string())?;
    let por_dependiente: Vec<CajaPorDependiente> = stmt
        .query_map(rusqlite::params![fecha], |row| {
            let ef: f64 = row.get(1)?;
            let tr: f64 = row.get(2)?;
            Ok(CajaPorDependiente {
                dependiente: row.get(0)?,
                efectivo: r2(ef),
                transferencia: r2(tr),
                total: r2(ef + tr),
                num_ventas: row.get(3)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    // Productos vendidos del día (completadas + pendientes: ambas son salida).
    let sql_prod = format!(
        "SELECT si.product_id, p.nombre, COALESCE(p.unidad_medida, ''),
                COALESCE(SUM(si.cantidad), 0), COALESCE(SUM(si.subtotal), 0)
         FROM sale_items si
         JOIN sales s ON s.id = si.sale_id
         JOIN products p ON p.id = si.product_id
         WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
         {} GROUP BY si.product_id ORDER BY SUM(si.subtotal) DESC",
        filtro_sql
    );
    let mut stmt = conn.prepare(&sql_prod).map_err(|e| e.to_string())?;
    let productos: Vec<CajaProducto> = stmt
        .query_map(rusqlite::params![fecha, filtro], |row| {
            Ok(CajaProducto {
                product_id: row.get(0)?,
                nombre: row.get(1)?,
                unidad_medida: row.get(2)?,
                cantidad: row.get(3)?,
                importe: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    // Créditos pendientes (todos, no solo del día) + totales exactos.
    // Ojo: estas consultas no llevan fecha, así que el filtro usa ?1.
    let filtro_pend = "AND (?1 IS NULL OR COALESCE(s.dependiente, '') = ?1)";
    let sql_pend = format!(
        "SELECT s.id, COALESCE(s.cliente, ''), s.total, COALESCE(s.dependiente, ''),
                s.created_at, (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id)
         FROM sales s
         WHERE COALESCE(s.estado, 'completada') = 'pendiente'
         {} ORDER BY s.created_at DESC LIMIT 200",
        filtro_pend
    );
    let mut stmt = conn.prepare(&sql_pend).map_err(|e| e.to_string())?;
    let pendientes: Vec<CajaPendiente> = stmt
        .query_map(rusqlite::params![filtro], |row| {
            Ok(CajaPendiente {
                id: row.get(0)?,
                cliente: row.get(1)?,
                total: row.get(2)?,
                dependiente: row.get(3)?,
                created_at: row.get(4)?,
                num_items: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let sql_pend_tot = format!(
        "SELECT COALESCE(SUM(s.total), 0), COUNT(*)
         FROM sales s
         WHERE COALESCE(s.estado, 'completada') = 'pendiente' {}",
        filtro_pend
    );
    let (pendiente_total, num_pendientes): (f64, i64) = conn
        .query_row(&sql_pend_tot, rusqlite::params![filtro], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|e| e.to_string())?;

    let dia_cerrado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM day_closures WHERE fecha = ?1",
            rusqlite::params![fecha],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    Ok(ResumenCaja {
        fecha: fecha.clone(),
        kpis: CajaKpis {
            total_recaudado,
            total_efectivo,
            total_transferencia,
            num_ventas,
            // El ticket promedio es de las ventas del día, no del dinero
            // recaudado (que también incluye cobros de créditos anteriores).
            ticket_promedio: if num_ventas > 0 {
                r2(total_vendido / num_ventas as f64)
            } else {
                0.0
            },
            pendiente_total: r2(pendiente_total),
            num_pendientes,
            dia_cerrado: dia_cerrado > 0,
        },
        por_dependiente,
        productos,
        ventas,
        pendientes,
        dependientes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_caja_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    /// Siembra una venta completada mixta + un pendiente y valida los totales.
    /// No usa `State` (los comandos de lectura no exigen licencia): replica
    /// las consultas de `resumen_caja` sobre la base temporal.
    #[test]
    fn caja_suma_efectivo_transferencia_y_pendientes() {
        let (db, dir) = db_temp("suma");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = format!("{} 10:00:00", hoy);
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, created_at)
             VALUES (100, 'Ana', 'mixto', 40, 60, 'completada', '', ?1)",
            rusqlite::params![now],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, created_at)
             VALUES (50, 'Ana', 'credito', 0, 0, 'pendiente', 'Don Luis', ?1)",
            rusqlite::params![now],
        )
        .unwrap();
        let (ef, tr): (f64, f64) = conn
            .query_row(
                "SELECT COALESCE(SUM(monto_efectivo),0), COALESCE(SUM(monto_transferencia),0)
                 FROM sales WHERE DATE(created_at)=?1 AND COALESCE(estado,'completada')='completada'",
                rusqlite::params![hoy],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(r2(ef + tr), 100.0);
        assert_eq!(r2(ef), 60.0);
        assert_eq!(r2(tr), 40.0);
        let (ptot, pnum): (f64, i64) = conn
            .query_row(
                "SELECT COALESCE(SUM(total),0), COUNT(*) FROM sales WHERE COALESCE(estado,'completada')='pendiente'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(r2(ptot), 50.0);
        assert_eq!(pnum, 1);
        // Regresión: las consultas de pendientes de resumen_caja usan ?1
        // (sin fecha) y deben funcionar con un solo parámetro.
        let filtro_pend = "AND (?1 IS NULL OR COALESCE(s.dependiente, '') = ?1)";
        let sql = format!(
            "SELECT COALESCE(SUM(s.total), 0), COUNT(*) FROM sales s
             WHERE COALESCE(s.estado, 'completada') = 'pendiente' {}",
            filtro_pend
        );
        let (todas, n_todas): (f64, i64) = conn
            .query_row(&sql, rusqlite::params![None::<String>], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(r2(todas), 50.0);
        assert_eq!(n_todas, 1);
        let (filtro_ok, n_filtro): (f64, i64) = conn
            .query_row(&sql, rusqlite::params![Some("Ana".to_string())], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(r2(filtro_ok), 50.0);
        assert_eq!(n_filtro, 1);
        let (vacio, n_vacio): (f64, i64) = conn
            .query_row(&sql, rusqlite::params![Some("Otro".to_string())], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(r2(vacio), 0.0);
        assert_eq!(n_vacio, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
