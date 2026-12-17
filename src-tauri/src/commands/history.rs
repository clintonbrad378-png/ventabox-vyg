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
    pub metodo_pago: String,
    pub referencia_pago: String,
    pub comision_pago: f64,
    pub moneda_pago: String,
    pub tasa_cambio: f64,
    pub monto_moneda_extranjera: f64,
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
        "SELECT id, total, COALESCE(dependiente, ''), created_at, modo_pago, monto_transferencia, monto_efectivo,
                COALESCE(estado, 'completada'), COALESCE(cliente, ''),
                COALESCE(metodo_pago, ''), COALESCE(referencia_pago, ''), COALESCE(comision_pago, 0),
                COALESCE(moneda_pago, ''), COALESCE(tasa_cambio, 0), COALESCE(monto_moneda_extranjera, 0)
         FROM sales WHERE DATE(created_at) = ?1 ORDER BY created_at DESC"
    ).map_err(|e| e.to_string())?;

    struct SaleRow {
        id: i64, total: f64, dependiente: String, created_at: String,
        modo_pago: Option<String>, monto_transferencia: Option<f64>, monto_efectivo: Option<f64>,
        estado: String, cliente: String,
        metodo_pago: String, referencia_pago: String, comision_pago: f64,
        moneda_pago: String, tasa_cambio: f64, monto_moneda_extranjera: f64,
    }

    let sales: Vec<SaleRow> = stmt.query_map(
        rusqlite::params![fecha],
        |row| Ok(SaleRow {
            id: row.get(0)?, total: row.get(1)?, dependiente: row.get(2)?, created_at: row.get(3)?,
            modo_pago: row.get(4)?, monto_transferencia: row.get(5)?, monto_efectivo: row.get(6)?,
            estado: row.get(7)?, cliente: row.get(8)?,
            metodo_pago: row.get(9)?, referencia_pago: row.get(10)?, comision_pago: row.get(11)?,
            moneda_pago: row.get(12)?, tasa_cambio: row.get(13)?, monto_moneda_extranjera: row.get(14)?,
        }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut result = Vec::new();
    for SaleRow { id, total, dependiente, created_at, modo_pago, monto_transferencia, monto_efectivo, estado, cliente,
        metodo_pago, referencia_pago, comision_pago, moneda_pago, tasa_cambio, monto_moneda_extranjera } in sales {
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

        result.push(SaleSummary {
            id, total, dependiente, created_at, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, items,
            metodo_pago, referencia_pago, comision_pago, moneda_pago, tasa_cambio, monto_moneda_extranjera,
        });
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
        conn.execute("DELETE FROM stock_snapshots", [])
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
    /// La venta tiene abonos registrados en `credit_payments` (su cobro real
    /// se contabiliza por pagos, no por los montos de la venta).
    pub tiene_pagos: bool,
    pub metodo_pago: String,
    pub referencia_pago: String,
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
                COALESCE(s.monto_efectivo, 0), COALESCE(s.estado, 'completada'), COALESCE(s.cliente, ''),
                EXISTS(SELECT 1 FROM credit_payments cp WHERE cp.sale_id = s.id),
                COALESCE(s.metodo_pago, ''), COALESCE(s.referencia_pago, '')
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
                tiene_pagos: row.get(9)?,
                metodo_pago: row.get(10)?,
                referencia_pago: row.get(11)?,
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
            total_vendido += v.total;
            num_ventas += 1;
            // Las ventas con abonos en credit_payments se contabilizan por
            // cada pago (abajo), no por los montos guardados en la venta.
            if v.tiene_pagos {
                continue;
            }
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
        }
    }

    // Abonos de crédito cobrados hoy (nuevo esquema con credit_payments):
    // incluye tanto abonos parciales como cobros totales, del día o de
    // ventas anteriores.
    let (cobro_ef, cobro_tr): (f64, f64) = conn
        .query_row(
            "SELECT COALESCE(SUM(cp.monto_efectivo), 0), COALESCE(SUM(cp.monto_transferencia), 0)
             FROM credit_payments cp
             WHERE DATE(cp.created_at) = ?1 AND (?2 IS NULL OR COALESCE(cp.dependiente,'') = ?2)",
            rusqlite::params![fecha, filtro],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
    total_efectivo += cobro_ef;
    total_transferencia += cobro_tr;

    // Compatibilidad: cobros de créditos anteriores a esta versión (sin
    // fila en credit_payments) que dejaron movement 'credit_payment' hoy.
    let sql_cobros = format!(
        "SELECT COALESCE(SUM(s.monto_efectivo), 0), COALESCE(SUM(s.monto_transferencia), 0)
         FROM sales s
         WHERE s.estado = 'completada' AND DATE(s.created_at) < ?1
           AND NOT EXISTS (SELECT 1 FROM credit_payments cp WHERE cp.sale_id = s.id)
           AND EXISTS (SELECT 1 FROM movements m WHERE m.tipo = 'credit_payment'
                       AND m.referencia_id = s.id AND DATE(m.created_at) = ?1)
         {}",
        filtro_sql
    );
    let (cobro_ef_legacy, cobro_tr_legacy): (f64, f64) = conn
        .query_row(&sql_cobros, rusqlite::params![fecha, filtro], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .map_err(|e| e.to_string())?;
    total_efectivo += cobro_ef_legacy;
    total_transferencia += cobro_tr_legacy;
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
           AND NOT EXISTS (SELECT 1 FROM credit_payments cp WHERE cp.sale_id = s.id)
         GROUP BY COALESCE(s.dependiente, '') ORDER BY 1";
    let mut stmt = conn.prepare(sql_dep).map_err(|e| e.to_string())?;
    let mut por_dependiente: Vec<CajaPorDependiente> = stmt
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

    // Los cobros de crédito del día se suman por dependiente (el abono pudo
    // hacerlo otra persona distinta a quien vendió). Así el desglose por
    // persona sigue cuadrando con el total recaudado.
    {
        let mut stmt_pay = conn
            .prepare(
                "SELECT COALESCE(dependiente, ''), COALESCE(SUM(monto_efectivo), 0),
                        COALESCE(SUM(monto_transferencia), 0)
                 FROM credit_payments WHERE DATE(created_at) = ?1
                 GROUP BY COALESCE(dependiente, '')",
            )
            .map_err(|e| e.to_string())?;
        let cobros: Vec<(String, f64, f64)> = stmt_pay
            .query_map(rusqlite::params![fecha], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();
        for (dep, ef, tr) in cobros {
            if let Some(item) = por_dependiente
                .iter_mut()
                .find(|d| d.dependiente == dep)
            {
                item.efectivo = r2(item.efectivo + ef);
                item.transferencia = r2(item.transferencia + tr);
                item.total = r2(item.efectivo + item.transferencia);
            } else if ef.abs() > 0.005 || tr.abs() > 0.005 {
                por_dependiente.push(CajaPorDependiente {
                    dependiente: dep,
                    efectivo: r2(ef),
                    transferencia: r2(tr),
                    total: r2(ef + tr),
                    num_ventas: 0,
                });
            }
        }
        por_dependiente.sort_by(|a, b| a.dependiente.cmp(&b.dependiente));
    }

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
        "SELECT s.id, COALESCE(s.cliente, ''), s.total - COALESCE(s.monto_pagado, 0),
                COALESCE(s.dependiente, ''), s.created_at,
                (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id)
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
        "SELECT COALESCE(SUM(s.total - COALESCE(s.monto_pagado, 0)), 0), COUNT(*)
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

// ---------------------------------------------------------------------------
// Mi Caja: existencias del día (inicial / vendidas / restantes).
// El "inicial" sale de `stock_snapshots` (stock de tienda antes del primer
// cambio del día). Para fechas sin snapshot se estima revirtiendo los
// movimientos registrados desde esa fecha hasta hoy.
// ---------------------------------------------------------------------------

/// Guarda el stock de tienda al inicio del día. Idempotente: si ya hay
/// snapshot de hoy no cambia nada. Se llama al arrancar la app y antes de
/// cualquier operación que mueva `store_inventory`, para que el inicial sea
/// el stock previo al primer cambio sin importar a qué hora se abrió el
/// programa.
pub(crate) fn capturar_inicio_dia(conn: &rusqlite::Connection) -> Result<(), String> {
    let ahora = Local::now();
    let hoy = ahora.format("%Y-%m-%d").to_string();
    let now = ahora.format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT OR IGNORE INTO stock_snapshots (fecha, product_id, cantidad, created_at)
         SELECT ?1, p.id, COALESCE(si.cantidad, 0), ?2
         FROM products p
         LEFT JOIN store_inventory si ON si.product_id = p.id
         WHERE p.activo = 1",
        rusqlite::params![hoy, now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize, Clone)]
pub struct ExistenciaDia {
    pub product_id: i64,
    pub nombre: String,
    pub unidad_medida: String,
    pub inicial: f64,
    pub vendidas: f64,
    pub restantes: f64,
    /// Dinero cobrado del producto ese día (solo ventas completadas).
    pub importe: f64,
    /// Fiado del producto ese día (ventas a crédito aún pendientes).
    pub por_cobrar: f64,
    /// true cuando no había snapshot y el inicial se reconstruyó con
    /// movimientos (puede desviarse si hubo transferencias o deshaceres).
    pub es_estimado: bool,
}

fn sumar_por_producto(
    conn: &rusqlite::Connection,
    sql: &str,
    desde: &str,
) -> Result<std::collections::HashMap<i64, f64>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![desde], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut mapa = std::collections::HashMap::new();
    for fila in filas {
        let (product_id, cantidad) = fila.map_err(|e| e.to_string())?;
        mapa.insert(product_id, cantidad);
    }
    Ok(mapa)
}

/// Lógica de `existencias_dia` separada del comando para poder testearla sin
/// `State`. `dependiente` solo filtra Vendidas y el dinero (importe /
/// por_cobrar): el inicial y los restantes son del negocio completo.
pub(crate) fn existencias_dia_conn(
    conn: &rusqlite::Connection,
    fecha: &str,
    dependiente: Option<&str>,
) -> Result<Vec<ExistenciaDia>, String> {
    if NaiveDate::parse_from_str(fecha, "%Y-%m-%d").is_err() {
        return Err("Fecha inválida (AAAA-MM-DD)".to_string());
    }
    let filtro = dependiente.map(|d| d.trim()).filter(|d| !d.is_empty());
    let hoy = Local::now().format("%Y-%m-%d").to_string();

    // Reversión para fechas sin snapshot: stock inicial ≈ stock actual +
    // ventas + mermas de tienda − entradas a tienda − ajustes, desde `fecha`
    // hasta hoy. Las transferencias entre almacén y tienda no se revierten
    // (limitación documentada) y se marcan como estimado.
    let ventas_hist = sumar_por_producto(
        conn,
        "SELECT si.product_id, COALESCE(SUM(si.cantidad), 0)
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         WHERE DATE(s.created_at) >= ?1
           AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
         GROUP BY si.product_id",
        fecha,
    )?;
    let mermas_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM waste
         WHERE DATE(created_at) >= ?1 AND tipo_origen = 'tienda'
         GROUP BY product_id",
        fecha,
    )?;
    let entradas_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM movements
         WHERE DATE(created_at) >= ?1 AND tipo = 'stock_entry'
           AND COALESCE(data, '') LIKE '%\"destino\":\"tienda\"%'
         GROUP BY product_id",
        fecha,
    )?;
    let ajustes_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM movements
         WHERE DATE(created_at) >= ?1 AND tipo = 'stock_adjust'
           AND product_id IS NOT NULL
         GROUP BY product_id",
        fecha,
    )?;

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.nombre, COALESCE(p.unidad_medida, ''),
                    COALESCE(si.cantidad, 0),
                    COALESCE(v.filtradas, 0),
                    COALESCE(v.todas, 0),
                    COALESCE(v.recaudado, 0),
                    COALESCE(v.por_cobrar, 0),
                    snap.cantidad,
                    snap_manana.cantidad
             FROM products p
             LEFT JOIN store_inventory si ON si.product_id = p.id
             LEFT JOIN (
                 SELECT si2.product_id,
                        SUM(CASE WHEN ?2 IS NULL OR COALESCE(s.dependiente, '') = ?2
                                 THEN si2.cantidad ELSE 0 END) AS filtradas,
                        SUM(si2.cantidad) AS todas,
                        SUM(CASE WHEN (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)
                                  AND COALESCE(s.estado, 'completada') = 'completada'
                                 THEN si2.subtotal ELSE 0 END) AS recaudado,
                        SUM(CASE WHEN (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)
                                  AND COALESCE(s.estado, 'completada') = 'pendiente'
                                 THEN si2.subtotal ELSE 0 END) AS por_cobrar
                 FROM sale_items si2
                 JOIN sales s ON s.id = si2.sale_id
                 WHERE DATE(s.created_at) = ?1
                   AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
                 GROUP BY si2.product_id
             ) v ON v.product_id = p.id
             LEFT JOIN stock_snapshots snap
                    ON snap.fecha = ?1 AND snap.product_id = p.id
             LEFT JOIN stock_snapshots snap_manana
                    ON snap_manana.fecha = date(?1, '+1 day') AND snap_manana.product_id = p.id
             WHERE p.activo = 1 OR COALESCE(v.todas, 0) > 0
             ORDER BY p.nombre COLLATE NOCASE",
        )
        .map_err(|e| e.to_string())?;

    let filas = stmt
        .query_map(rusqlite::params![fecha, filtro], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, f64>(5)?,
                row.get::<_, f64>(6)?,
                row.get::<_, f64>(7)?,
                row.get::<_, Option<f64>>(8)?,
                row.get::<_, Option<f64>>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut resultado = Vec::new();
    for fila in filas {
        let (
            product_id,
            nombre,
            unidad_medida,
            restante_actual,
            vendidas,
            vendidas_todas,
            importe,
            por_cobrar,
            snap,
            snap_manana,
        ) = fila.map_err(|e| e.to_string())?;

        let (inicial, es_estimado) = match snap {
            Some(cantidad) => (r2(cantidad), false),
            None => {
                let ventas = *ventas_hist.get(&product_id).unwrap_or(&0.0);
                let mermas = *mermas_hist.get(&product_id).unwrap_or(&0.0);
                let entradas = *entradas_hist.get(&product_id).unwrap_or(&0.0);
                let ajustes = *ajustes_hist.get(&product_id).unwrap_or(&0.0);
                (r2(restante_actual + ventas + mermas - entradas - ajustes), true)
            }
        };

        // Hoy: lo que queda en tienda ahora mismo. Fechas pasadas: snapshot
        // del día siguiente o, si no existe, inicial − ventas del día.
        let restantes = if fecha == hoy.as_str() {
            r2(restante_actual)
        } else if let Some(manana) = snap_manana {
            r2(manana)
        } else {
            r2((inicial - vendidas_todas).max(0.0))
        };

        resultado.push(ExistenciaDia {
            product_id,
            nombre,
            unidad_medida,
            inicial,
            vendidas: r2(vendidas),
            restantes,
            importe: r2(importe),
            por_cobrar: r2(por_cobrar),
            es_estimado,
        });
    }
    Ok(resultado)
}

#[tauri::command]
pub fn existencias_dia(
    db: State<Database>,
    fecha: String,
    dependiente: Option<String>,
) -> Result<Vec<ExistenciaDia>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    existencias_dia_conn(&conn, &fecha, dependiente.as_deref())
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

    /// Existencia del día: snapshot inicial, venta y restante; el filtro de
    /// dependiente solo afecta vendidas y dinero. El crédito pendiente no
    /// cuenta como recaudado. Sin snapshot se estima.
    #[test]
    fn existencias_dia_usa_snapshot_y_estima_sin_el() {
        let (db, dir) = db_temp("existencias");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = format!("{} 10:00:00", hoy);

        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, unidad_medida, activo, created_at, updated_at)
             VALUES ('Café', 10, 'Unidades', 1, ?1, ?1)",
            rusqlite::params![now],
        ).unwrap();
        let product_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, 7, 0, 12, 'Unidades', ?2)",
            rusqlite::params![product_id, now],
        ).unwrap();
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_efectivo, estado, created_at)
             VALUES (36, 'Ana', 'efectivo', 36, 'completada', ?1)",
            rusqlite::params![now],
        ).unwrap();
        let sale_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal)
             VALUES (?1, ?2, 3, 12, 36)",
            rusqlite::params![sale_id, product_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO stock_snapshots (fecha, product_id, cantidad, created_at)
             VALUES (?1, ?2, 10, ?3)",
            rusqlite::params![hoy, product_id, now],
        ).unwrap();

        let filas = existencias_dia_conn(&conn, &hoy, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.inicial, 10.0);
        assert_eq!(fila.vendidas, 3.0);
        assert_eq!(fila.restantes, 7.0);
        assert_eq!(fila.importe, 36.0);
        assert_eq!(fila.por_cobrar, 0.0);
        assert!(!fila.es_estimado);

        // Venta a crédito (pendiente): descuenta stock pero no es recaudado.
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_efectivo, estado, cliente, created_at)
             VALUES (24, 'Ana', 'credito', 0, 'pendiente', 'Don Luis', ?1)",
            rusqlite::params![now],
        ).unwrap();
        let credito_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal)
             VALUES (?1, ?2, 2, 12, 24)",
            rusqlite::params![credito_id, product_id],
        ).unwrap();

        let filas = existencias_dia_conn(&conn, &hoy, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.vendidas, 5.0);
        assert_eq!(fila.importe, 36.0);
        assert_eq!(fila.por_cobrar, 24.0);

        // Otro dependiente: no hay ventas suyas, pero el stock no cambia.
        let filas = existencias_dia_conn(&conn, &hoy, Some("Otro")).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.vendidas, 0.0);
        assert_eq!(fila.importe, 0.0);
        assert_eq!(fila.por_cobrar, 0.0);
        assert_eq!(fila.inicial, 10.0);
        assert_eq!(fila.restantes, 7.0);

        // Sin snapshot se reconstruye: restante + ventas (3 + 2) = 12.
        conn.execute("DELETE FROM stock_snapshots", []).unwrap();
        let filas = existencias_dia_conn(&conn, &hoy, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.inicial, 12.0);
        assert!(fila.es_estimado);

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
