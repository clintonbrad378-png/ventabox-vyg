use chrono::{Local, NaiveDate};
use rusqlite::OptionalExtension;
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
    db.with_transaction(limpiar_historial_ventas_en)
}

/// Lógica de `limpiar_historial_ventas` sobre una conexión/transacción ya
/// abierta. Es limpieza: NO revierte ni toca los puntos `vyg_*` (se
/// conservan el saldo y los movimientos).
pub(crate) fn limpiar_historial_ventas_en(conn: &rusqlite::Connection) -> Result<String, String> {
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
    /// Entradas a tienda en la ventana (compras directas a tienda y
    /// transferencias desde el inventario general o un almacén). No se
    /// atribuyen a dependiente: el stock es del negocio completo.
    pub entradas: f64,
    /// Merma de tienda en la ventana ("Traslados" en la UI). Solo cuenta
    /// `waste.tipo_origen = 'tienda'`; no incluye transferencias ni se
    /// atribuye a dependiente.
    pub traslados: f64,
    /// Precio de venta vigente: el de tienda o, si no tiene, el del producto.
    pub precio_venta: f64,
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

/// Igual que `sumar_por_producto` pero acotado a una ventana temporal
/// (`created_at` entre `desde` y `hasta`, comparados como texto en formato
/// local "%Y-%m-%d %H:%M:%S").
fn sumar_por_producto_ventana(
    conn: &rusqlite::Connection,
    sql: &str,
    desde: &str,
    hasta: &str,
) -> Result<std::collections::HashMap<i64, f64>, String> {
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![desde, hasta], |row| {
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
    // Normaliza a ceros a la izquierda: NaiveDate acepta "2026-1-5", pero las
    // comparaciones textuales con created_at/abierta_at asumen "%Y-%m-%d".
    let fecha = NaiveDate::parse_from_str(fecha, "%Y-%m-%d")
        .map_err(|_| "Fecha inválida (AAAA-MM-DD)".to_string())?
        .format("%Y-%m-%d")
        .to_string();
    let filtro = dependiente.map(|d| d.trim()).filter(|d| !d.is_empty());
    let hoy = Local::now().format("%Y-%m-%d").to_string();

    // Ventana de entradas/mermas: si la fecha seleccionada es la del turno
    // abierto, se acota al turno (desde `abierta_at`); si no hay turno o es
    // otra fecha, se usa el día completo. `created_at` y `abierta_at` usan el
    // formato local "%Y-%m-%d %H:%M:%S", así que comparar como texto alcanza
    // y evita depender de DATE() (que perdería la hora).
    let hasta = format!("{} 23:59:59", fecha);
    let abierta_at: Option<String> = conn
        .query_row(
            "SELECT abierta_at FROM caja_sesiones WHERE estado='abierta' ORDER BY id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let desde = match abierta_at {
        Some(abierta) if abierta.starts_with(&fecha) => abierta,
        _ => format!("{} 00:00:00", fecha),
    };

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
        &fecha,
    )?;
    let mermas_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM waste
         WHERE DATE(created_at) >= ?1 AND tipo_origen = 'tienda'
         GROUP BY product_id",
        &fecha,
    )?;
    let entradas_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM movements
         WHERE DATE(created_at) >= ?1 AND tipo = 'stock_entry'
           AND product_id IS NOT NULL
           AND COALESCE(data, '') LIKE '%\"destino\":\"tienda\"%'
         GROUP BY product_id",
        &fecha,
    )?;
    let ajustes_hist = sumar_por_producto(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM movements
         WHERE DATE(created_at) >= ?1 AND tipo = 'stock_adjust'
           AND product_id IS NOT NULL
         GROUP BY product_id",
        &fecha,
    )?;

    // Entradas a tienda en la ventana: compras directas (`stock_entry` con
    // data destino tienda) y transferencias desde el inventario general o un
    // almacén (tipo `transfer`, que solo se registra al entrar a tienda).
    // No se atribuyen a dependiente: el stock es del negocio completo.
    let entradas_ventana = sumar_por_producto_ventana(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM movements
         WHERE created_at >= ?1 AND created_at <= ?2
           AND product_id IS NOT NULL
           AND ((tipo = 'stock_entry'
                 AND COALESCE(data, '') LIKE '%\"destino\":\"tienda\"%')
                OR tipo = 'transfer')
         GROUP BY product_id",
        &desde,
        &hasta,
    )?;

    // Traslados = solo merma de tienda en la ventana. El movimiento `waste`
    // asociado NO se suma: la fila de `waste` ya es la fuente única y sumar
    // ambos duplicaría la merma.
    let traslados_ventana = sumar_por_producto_ventana(
        conn,
        "SELECT product_id, COALESCE(SUM(cantidad), 0)
         FROM waste
         WHERE created_at >= ?1 AND created_at <= ?2
           AND tipo_origen = 'tienda'
         GROUP BY product_id",
        &desde,
        &hasta,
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
                    snap_manana.cantidad,
                    COALESCE(si.precio_venta, p.precio_unitario)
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
        .query_map(rusqlite::params![&fecha, filtro], |row| {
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
                row.get::<_, f64>(10)?,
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
            precio_venta,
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
        let restantes = if fecha == hoy {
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
            entradas: r2(*entradas_ventana.get(&product_id).unwrap_or(&0.0)),
            traslados: r2(*traslados_ventana.get(&product_id).unwrap_or(&0.0)),
            precio_venta: r2(precio_venta),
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
    use std::collections::{HashMap, HashSet};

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

    /// Entradas/traslados de la ventana (turno abierto de la fecha o día
    /// completo) y precio de venta vigente. No cuentan entradas a otros
    /// destinos, mermas de otros orígenes ni el movimiento `waste`.
    #[test]
    fn existencias_dia_suma_entradas_traslados_y_precio() {
        let (db, dir) = db_temp("existencias_ventana");
        let conn = db.conn.lock().unwrap();
        let fecha = "2026-01-15";
        let now = format!("{} 09:00:00", fecha);

        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, unidad_medida, activo, created_at, updated_at)
             VALUES ('Harina', 10, 'Unidades', 1, ?1, ?1)",
            rusqlite::params![now],
        ).unwrap();
        let product_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, 5, 0, 12, 'Unidades', ?2)",
            rusqlite::params![product_id, now],
        ).unwrap();

        // Turno abierto a las 08:00 de la fecha consultada: la ventana empieza ahí.
        conn.execute(
            "INSERT INTO caja_sesiones (usuario, fondo_inicial, estado, abierta_at)
             VALUES ('', 0, 'abierta', ?1)",
            rusqlite::params![format!("{} 08:00:00", fecha)],
        ).unwrap();

        let movimiento = |hora: &str, tipo: &str, cantidad: f64, data: Option<&str>| {
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
                 VALUES (?1, '', ?2, ?3, 'Unidades', ?4, ?5)",
                rusqlite::params![tipo, product_id, cantidad, data, format!("{} {}", fecha, hora)],
            ).unwrap();
        };
        // Antes del turno: fuera de la ventana.
        movimiento("07:00:00", "stock_entry", 99.0, Some("{\"destino\":\"tienda\"}"));
        movimiento("07:10:00", "transfer", 7.0, None);
        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, 5, 10, '', 'tienda', 1, ?2)",
            rusqlite::params![product_id, format!("{} 07:30:00", fecha)],
        ).unwrap();
        // Entradas a tienda dentro del turno: compra directa y transferencia.
        movimiento("08:30:00", "stock_entry", 4.0, Some("{\"destino\":\"tienda\"}"));
        movimiento("08:45:00", "transfer", 3.0, None);
        // Entradas a otros destinos: no entran a la tienda.
        movimiento("08:50:00", "stock_entry", 50.0, Some("{\"destino\":\"general\"}"));
        movimiento("08:55:00", "stock_entry", 40.0, Some("{\"destino\":\"almacen\"}"));

        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, 2, 10, '', 'tienda', 1, ?2)",
            rusqlite::params![product_id, format!("{} 08:20:00", fecha)],
        ).unwrap();
        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, 7, 10, '', 'almacen', 1, ?2)",
            rusqlite::params![product_id, format!("{} 08:25:00", fecha)],
        ).unwrap();
        // Movimiento asociado a la merma: no debe sumarse (doble conteo).
        movimiento("08:20:00", "waste", 2.0, None);

        let filas = existencias_dia_conn(&conn, fecha, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.entradas, 7.0);
        assert_eq!(fila.traslados, 2.0);
        assert_eq!(fila.precio_venta, 12.0);

        // La fecha sin ceros a la izquierda se normaliza: misma ventana.
        let filas = existencias_dia_conn(&conn, "2026-1-15", None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.entradas, 7.0);
        assert_eq!(fila.traslados, 2.0);

        // Entradas/traslados no se atribuyen a dependiente: el filtro no los cambia.
        let filas = existencias_dia_conn(&conn, fecha, Some("Otro")).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.entradas, 7.0);
        assert_eq!(fila.traslados, 2.0);

        // Sin turno abierto se usa el día completo (incluye lo de las 07:00).
        conn.execute("UPDATE caja_sesiones SET estado='cerrada'", []).unwrap();
        // Día siguiente: fuera del límite superior (`hasta`) de la ventana.
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', '', ?1, 11, 'Unidades', '{\"destino\":\"tienda\"}', '2026-01-16 10:00:00')",
            rusqlite::params![product_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, 3, 10, '', 'tienda', 1, '2026-01-16 10:00:00')",
            rusqlite::params![product_id],
        ).unwrap();
        let filas = existencias_dia_conn(&conn, fecha, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.entradas, 113.0);
        assert_eq!(fila.traslados, 7.0);

        // Un turno abierto de otra fecha tampoco acota la ventana.
        conn.execute(
            "INSERT INTO caja_sesiones (usuario, fondo_inicial, estado, abierta_at)
             VALUES ('', 0, 'abierta', '2026-01-16 08:00:00')",
            [],
        ).unwrap();
        let filas = existencias_dia_conn(&conn, fecha, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.entradas, 113.0);

        // Sin precio propio en tienda se usa el del producto.
        conn.execute(
            "UPDATE store_inventory SET precio_venta = NULL WHERE product_id = ?1",
            rusqlite::params![product_id],
        ).unwrap();
        let filas = existencias_dia_conn(&conn, fecha, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        assert_eq!(fila.precio_venta, 10.0);

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Un movimiento `stock_entry` con `product_id` NULL (dato viejo,
    /// importado o sincronizado: la columna lo permite) no debe tumbar la
    /// sección completa: las sumas por producto lo ignoran, igual que ya lo
    /// hacen la consulta de la ventana y la de ajustes.
    #[test]
    fn existencias_dia_ignora_movimientos_sin_producto() {
        let (db, dir) = db_temp("existencias_sin_producto");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = format!("{} 10:00:00", hoy);

        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, unidad_medida, activo, created_at, updated_at)
             VALUES ('Sal', 10, 'Unidades', 1, ?1, ?1)",
            rusqlite::params![now],
        )
        .unwrap();
        let product_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, 7, 0, 12, 'Unidades', ?2)",
            rusqlite::params![product_id, now],
        )
        .unwrap();
        // Sin snapshot: se ejercita la reversión del inicial, que es la que
        // consulta los movimientos.
        // Movimiento global sin producto: antes hacía fallar todo el comando
        // con «Invalid column type Null».
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', '', NULL, 5, 'Unidades', '{\"destino\":\"tienda\"}', ?1)",
            rusqlite::params![now],
        )
        .unwrap();

        let filas = existencias_dia_conn(&conn, &hoy, None).unwrap();
        let fila = filas.iter().find(|f| f.product_id == product_id).unwrap();
        // El movimiento sin producto no se atribuye a 'Sal': inicial = 7.
        assert_eq!(fila.inicial, 7.0);
        assert_eq!(fila.restantes, 7.0);
        assert_eq!(fila.entradas, 0.0);
        assert!(fila.es_estimado);

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    // ------------------------------------------------------------------
    // Escenario pseudoaleatorio determinista: un LCG propio siembra
    // productos y operaciones y luego se compara `existencias_dia_conn`
    // contra SQL directo sobre las tablas.
    // ------------------------------------------------------------------

    /// Generador congruencial lineal (LCG) determinista: la misma semilla
    /// produce la misma secuencia en cualquier plataforma. Solo se usa para
    /// sembrar datos de prueba.
    struct Lcg(u64);

    impl Lcg {
        fn nuevo(semilla: u64) -> Self {
            Self(semilla)
        }

        /// Constantes de Numerical Recipes.
        fn siguiente(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0
        }

        /// Entero uniforme en `[min, max]` (inclusive).
        fn entre(&mut self, min: u32, max: u32) -> u32 {
            debug_assert!(min <= max);
            min + (self.siguiente() % ((max - min + 1) as u64)) as u32
        }

        fn chance(&mut self, porcentaje: u32) -> bool {
            self.entre(1, 100) <= porcentaje
        }

        /// Decimal uniforme en `[min, max]` con `decimales` posiciones.
        fn decimal(&mut self, min: f64, max: f64, decimales: u32) -> f64 {
            let escala = 10f64.powi(decimales as i32);
            let pasos = (((max - min) * escala).round() as u64) + 1;
            min + (self.siguiente() % pasos) as f64 / escala
        }

        fn elegir<T: Copy>(&mut self, opciones: &[T]) -> T {
            opciones[(self.siguiente() % opciones.len() as u64) as usize]
        }
    }

    /// Hora local del día del escenario: minutos crecientes desde las 08:00.
    fn hora_del_dia(fecha: &str, minuto: &mut u32, rng: &mut Lcg) -> String {
        *minuto += rng.entre(1, 5);
        format!("{} {:02}:{:02}:00", fecha, 8 + *minuto / 60, *minuto % 60)
    }

    fn movimiento(
        conn: &rusqlite::Connection,
        tipo: &str,
        product_id: i64,
        cantidad: f64,
        data: Option<&str>,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES (?1, '', ?2, ?3, 'Unidades', ?4, ?5)",
            rusqlite::params![tipo, product_id, cantidad, data, created_at],
        )
        .unwrap();
    }

    fn registrar_merma(
        conn: &rusqlite::Connection,
        product_id: i64,
        cantidad: f64,
        origen: &str,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, ?2, 1, '', ?3, 1, ?4)",
            rusqlite::params![product_id, cantidad, origen, created_at],
        )
        .unwrap();
        let waste_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at)
             VALUES ('waste', '', ?1, ?2, 'Unidades', ?3, ?4)",
            rusqlite::params![product_id, cantidad, waste_id, created_at],
        )
        .unwrap();
    }

    #[allow(clippy::too_many_arguments)]
    fn registrar_venta(
        conn: &rusqlite::Connection,
        product_id: i64,
        cantidad: f64,
        precio: f64,
        estado: &str,
        dependiente: &str,
        cliente: &str,
        created_at: &str,
    ) {
        let subtotal = r2(precio * cantidad);
        let (modo, monto_efectivo, monto_transferencia) = match estado {
            "pendiente" => ("credito", 0.0, 0.0),
            _ => match (precio * 10.0) as i64 % 3 {
                0 => ("efectivo", subtotal, 0.0),
                1 => ("transferencia", 0.0, subtotal),
                _ => {
                    let mitad = r2(subtotal / 2.0);
                    ("mixto", mitad, r2(subtotal - mitad))
                }
            },
        };
        let pagado = if estado == "pendiente" { 0.0 } else { subtotal };
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, monto_pagado, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![subtotal, dependiente, modo, monto_transferencia, monto_efectivo, estado, cliente, pagado, created_at],
        )
        .unwrap();
        let sale_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?5)",
            rusqlite::params![sale_id, product_id, cantidad, precio, subtotal],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('sale', '', ?1, ?2, ?3, ?4)",
            rusqlite::params![product_id, cantidad, sale_id, created_at],
        )
        .unwrap();
        conn.execute(
            "UPDATE store_inventory SET cantidad = cantidad - ?1 WHERE product_id = ?2",
            rusqlite::params![cantidad, product_id],
        )
        .unwrap();
    }

    /// Siembra 24 productos con nombres, unidades, precios y cantidades
    /// variadas (incluye 0, 0.5 y centavos) y una mezcla aleatoria de
    /// operaciones del día `fecha`, aplicándolas como la app: cada operación
    /// actualiza `store_inventory` y deja su fila en `sales`/`movements`/
    /// `waste`. Agrega un producto borde que garantiza el piso en 0 de
    /// `restantes`. Deja además snapshots parciales de inicio del día, de otra
    /// fecha (que no debe filtrarse) y, si `con_snapshot_manana`, del día
    /// siguiente.
    fn sembrar_escenario(
        conn: &rusqlite::Connection,
        fecha: &str,
        semilla: u64,
        con_snapshot_manana: bool,
    ) {
        let mut rng = Lcg::nuevo(semilla);
        let marcas = ["Café", "Harina", "Aceite", "Arroz", "Frijol", "Azúcar", "Jabón", "Refresco"];
        let variantes = ["Premium", "Molienda", "Suave", "Extra", "Del Valle", "Clásico", "Light", "Fino"];
        let unidades = ["Unidades", "kg", "L", "Caja"];
        let dependientes = ["Ana", "Luis", "Ana", "María", "Ana", ""];
        let mut minuto: u32 = 0;

        for i in 0..24u32 {
            let nombre = format!("{} {} {:02}", rng.elegir(&marcas), rng.elegir(&variantes), i);
            let unidad = rng.elegir(&unidades);
            let precio_unitario = rng.decimal(1.0, 50.0, 2);
            // ~10% inactivos, salvo el último (sin fila de tienda) que se
            // mantiene activo para probar el LEFT JOIN de store_inventory.
            let activo = i == 23 || !rng.chance(10);
            let creado = format!("{} 07:00:00", fecha);
            conn.execute(
                "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES (?1, '', '', ?2, 0, ?3, ?4, ?5, ?5)",
                rusqlite::params![nombre, precio_unitario, unidad, if activo { 1 } else { 0 }, creado],
            )
            .unwrap();
            let id = conn.last_insert_rowid();

            if i == 23 {
                continue; // producto activo sin fila en tienda (LEFT JOIN)
            }

            let stock_inicial = if rng.chance(60) {
                rng.elegir(&[0.0, 0.5, 1.0, 2.0, 3.5, 7.0, 10.0, 12.25])
            } else {
                rng.decimal(0.0, 20.0, 2)
            };
            // Precio de tienda: NULL (cae al del producto), 0 (caso P-016
            // documentado) o un precio propio.
            let precio_venta: Option<f64> = match rng.entre(0, 9) {
                0..=2 => None,
                3 => Some(0.0),
                _ => Some(rng.decimal(2.0, 80.0, 2)),
            };
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5)",
                rusqlite::params![id, stock_inicial, precio_venta, unidad, creado],
            )
            .unwrap();

            // Snapshot de inicio del día para una parte: el resto pasa por la
            // reconstrucción estimada.
            if rng.chance(60) {
                conn.execute(
                    "INSERT INTO stock_snapshots (fecha, product_id, cantidad, created_at) VALUES (?1, ?2, ?3, ?4)",
                    rusqlite::params![fecha, id, stock_inicial, creado],
                )
                .unwrap();
            }

            let mut stock = stock_inicial;
            for _ in 0..rng.entre(0, 6) {
                match rng.entre(0, 10) {
                    // Entrada directa a tienda.
                    0 => {
                        let cantidad = rng.elegir(&[0.5, 1.0, 2.0, 3.0, 7.25]);
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        conn.execute(
                            "UPDATE store_inventory SET cantidad = cantidad + ?1 WHERE product_id = ?2",
                            rusqlite::params![cantidad, id],
                        )
                        .unwrap();
                        stock += cantidad;
                        movimiento(conn, "stock_entry", id, cantidad, Some("{\"destino\":\"tienda\"}"), &hora);
                    }
                    // Transferencia desde general/almacén.
                    1 => {
                        let cantidad = rng.elegir(&[0.5, 1.0, 3.0, 4.5]);
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        conn.execute(
                            "UPDATE store_inventory SET cantidad = cantidad + ?1 WHERE product_id = ?2",
                            rusqlite::params![cantidad, id],
                        )
                        .unwrap();
                        stock += cantidad;
                        movimiento(conn, "transfer", id, cantidad, None, &hora);
                    }
                    // Merma de tienda: descuenta stock y suma a Traslados.
                    2 => {
                        if stock >= 0.5 {
                            let cantidad = rng.decimal(0.5, stock.min(5.0), 2);
                            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                            conn.execute(
                                "UPDATE store_inventory SET cantidad = cantidad - ?1 WHERE product_id = ?2",
                                rusqlite::params![cantidad, id],
                            )
                            .unwrap();
                            stock -= cantidad;
                            registrar_merma(conn, id, cantidad, "tienda", &hora);
                        }
                    }
                    // Merma de almacén: no toca la tienda ni Traslados.
                    3 => {
                        let cantidad = rng.elegir(&[0.5, 1.0, 2.0]);
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        registrar_merma(conn, id, cantidad, "almacen", &hora);
                    }
                    // Ajuste de stock (puede ser negativo, como stock_adjust).
                    4 => {
                        let delta = if stock >= 0.5 && rng.chance(50) {
                            -rng.decimal(0.5, stock, 2)
                        } else {
                            rng.decimal(0.5, 3.0, 2)
                        };
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        conn.execute(
                            "UPDATE store_inventory SET cantidad = cantidad + ?1 WHERE product_id = ?2",
                            rusqlite::params![delta, id],
                        )
                        .unwrap();
                        stock += delta;
                        movimiento(conn, "stock_adjust", id, delta, None, &hora);
                    }
                    // Venta completada.
                    5 | 6 => {
                        let opciones: Vec<f64> =
                            [0.5, 1.0, 2.0, 3.0].into_iter().filter(|c| *c <= stock).collect();
                        if !opciones.is_empty() {
                            let cantidad = rng.elegir(&opciones);
                            let precio = rng.decimal(2.0, 60.0, 2);
                            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                            let dep = rng.elegir(&dependientes);
                            registrar_venta(conn, id, cantidad, precio, "completada", dep, "", &hora);
                            stock -= cantidad;
                        }
                    }
                    // Venta pendiente (fiado).
                    7 => {
                        let opciones: Vec<f64> =
                            [0.5, 1.0, 2.0].into_iter().filter(|c| *c <= stock).collect();
                        if !opciones.is_empty() {
                            let cantidad = rng.elegir(&opciones);
                            let precio = rng.decimal(2.0, 60.0, 2);
                            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                            let dep = rng.elegir(&dependientes);
                            registrar_venta(conn, id, cantidad, precio, "pendiente", dep, "Cliente fiado", &hora);
                            stock -= cantidad;
                        }
                    }
                    // Entrada al inventario general: no toca la tienda.
                    8 => {
                        let cantidad = rng.elegir(&[1.0, 2.0, 5.0]);
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        movimiento(conn, "stock_entry", id, cantidad, Some("{\"destino\":\"general\"}"), &hora);
                    }
                    // Entrada a un almacén: no toca la tienda.
                    9 => {
                        let cantidad = rng.elegir(&[1.0, 2.0, 5.0]);
                        let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                        movimiento(conn, "stock_entry", id, cantidad, Some("{\"destino\":\"almacen\",\"warehouse_id\":1}"), &hora);
                    }
                    // Transferencia de salida de tienda a un punto de venta
                    // (cadena): descuenta tienda y NO es una entrada.
                    _ => {
                        if stock >= 1.0 {
                            let cantidad = rng.decimal(0.5, stock - 0.5, 2);
                            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
                            conn.execute(
                                "UPDATE store_inventory SET cantidad = cantidad - ?1 WHERE product_id = ?2",
                                rusqlite::params![cantidad, id],
                            )
                            .unwrap();
                            stock -= cantidad;
                            movimiento(conn, "transfer_negocio", id, cantidad, Some("{\"destino\":\"negocio\"}"), &hora);
                        }
                    }
                }
            }

            // El escenario debe ser coherente consigo mismo.
            let en_tabla: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id = ?1",
                    rusqlite::params![id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_cerca(en_tabla, stock, "stock del escenario");
        }

        // Producto borde: garantiza el caso `max(inicial − vendidas, 0)` de
        // las fechas pasadas sin snapshot del día siguiente (entra stock, se
        // vende más que el inicial y el restante debe quedar en 0, no negativo).
        let borde_id = {
            let creado = format!("{} 07:00:00", fecha);
            conn.execute(
                "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Borde Piso 00', '', '', 5, 0, 'Unidades', 1, ?1, ?1)",
                rusqlite::params![creado],
            )
            .unwrap();
            let id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
                 VALUES (?1, 0.5, 0, 8, 'Unidades', ?2)",
                rusqlite::params![id, creado],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO stock_snapshots (fecha, product_id, cantidad, created_at) VALUES (?1, ?2, 0.5, ?3)",
                rusqlite::params![fecha, id, creado],
            )
            .unwrap();
            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad + 3 WHERE product_id = ?1",
                rusqlite::params![id],
            )
            .unwrap();
            movimiento(conn, "transfer", id, 3.0, None, &hora);
            let hora = hora_del_dia(fecha, &mut minuto, &mut rng);
            registrar_venta(conn, id, 2.5, 8.0, "completada", "Ana", "", &hora);
            id
        };

        // Snapshot de otra fecha: no debe filtrarse en la consulta.
        let otra_fecha = NaiveDate::parse_from_str(fecha, "%Y-%m-%d")
            .unwrap()
            .pred_opt()
            .unwrap()
            .format("%Y-%m-%d")
            .to_string();
        conn.execute(
            "INSERT INTO stock_snapshots (fecha, product_id, cantidad, created_at)
             SELECT ?1, id, 999, ?2 FROM products LIMIT 1",
            rusqlite::params![otra_fecha, format!("{} 07:00:00", otra_fecha)],
        )
        .unwrap();

        // Snapshot del día siguiente (stock al final del día consultado) para
        // una parte de los productos.
        if con_snapshot_manana {
            let manana = NaiveDate::parse_from_str(fecha, "%Y-%m-%d")
                .unwrap()
                .succ_opt()
                .unwrap()
                .format("%Y-%m-%d")
                .to_string();
            let mut ids = Vec::new();
            {
                let mut stmt = conn.prepare("SELECT id FROM products ORDER BY id").unwrap();
                for fila in stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap() {
                    ids.push(fila.unwrap());
                }
            }
            for id in ids {
                // El producto borde debe quedar sin snapshot del día
                // siguiente para ejercitar el piso en 0.
                if id == borde_id {
                    continue;
                }
                if rng.chance(50) {
                    let cantidad: f64 = conn
                        .query_row(
                            "SELECT COALESCE(cantidad, 0) FROM store_inventory WHERE product_id = ?1",
                            rusqlite::params![id],
                            |row| row.get(0),
                        )
                        .unwrap_or(0.0);
                    conn.execute(
                        "INSERT INTO stock_snapshots (fecha, product_id, cantidad, created_at) VALUES (?1, ?2, ?3, ?4)",
                        rusqlite::params![manana, id, cantidad, format!("{} 07:00:00", manana)],
                    )
                    .unwrap();
                }
            }
        }
    }

    fn mapa_por_producto(
        conn: &rusqlite::Connection,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> HashMap<i64, f64> {
        let mut stmt = conn.prepare(sql).unwrap();
        let filas = stmt
            .query_map(params, |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)))
            .unwrap();
        filas.map(|fila| fila.unwrap()).collect()
    }

    fn valor(mapa: &HashMap<i64, f64>, id: i64) -> f64 {
        mapa.get(&id).copied().unwrap_or(0.0)
    }

    fn assert_cerca(actual: f64, esperado: f64, contexto: &str) {
        assert!(
            (actual - esperado).abs() <= 1e-6,
            "{contexto}: se obtuvo {actual} pero se esperaba {esperado}"
        );
    }

    /// Verifica que el escenario aleatorio haya cubierto las ramas que los
    /// tests dicen comparar (snapshot sí/no, ventas, fiados, entradas,
    /// traslados, ajustes y transferencias): un escenario que no las toca
    /// pasaría los invariantes sin probar nada.
    fn assert_escenario_discriminatorio(
        conn: &rusqlite::Connection,
        fecha: &str,
        con_manana: bool,
    ) {
        let filas = existencias_dia_conn(conn, fecha, None).unwrap();
        assert!(filas.iter().any(|f| f.es_estimado), "ningún producto sin snapshot");
        assert!(filas.iter().any(|f| !f.es_estimado), "ningún producto con snapshot");
        assert!(filas.iter().any(|f| f.vendidas > 0.0), "ninguna venta");
        assert!(filas.iter().any(|f| f.por_cobrar > 0.0), "ningún fiado");
        assert!(filas.iter().any(|f| f.importe > 0.0), "ningún importe");
        assert!(filas.iter().any(|f| f.entradas > 0.0), "ninguna entrada");
        assert!(filas.iter().any(|f| f.traslados > 0.0), "ningún traslado");
        let contar = |sql: &str, params: &[&dyn rusqlite::ToSql]| -> i64 {
            conn.query_row(sql, params, |row| row.get(0)).unwrap()
        };
        assert!(
            contar(
                "SELECT COUNT(*) FROM movements WHERE tipo = 'stock_adjust' AND DATE(created_at) = ?1",
                &[&fecha],
            ) > 0,
            "ningún ajuste"
        );
        assert!(
            contar(
                "SELECT COUNT(*) FROM movements WHERE tipo = 'transfer' AND DATE(created_at) = ?1",
                &[&fecha],
            ) > 0,
            "ninguna transferencia"
        );
        assert!(
            contar(
                "SELECT COUNT(*) FROM movements WHERE tipo = 'transfer_negocio' AND DATE(created_at) = ?1",
                &[&fecha],
            ) > 0,
            "ninguna transferencia de salida"
        );
        if con_manana {
            let manana = NaiveDate::parse_from_str(fecha, "%Y-%m-%d")
                .unwrap()
                .succ_opt()
                .unwrap()
                .format("%Y-%m-%d")
                .to_string();
            let con: i64 = contar(
                "SELECT COUNT(*) FROM stock_snapshots WHERE fecha = ?1",
                &[&manana],
            );
            assert!(con > 0, "ningún snapshot del día siguiente");
            assert!(
                filas.iter().any(|f| f.restantes == 0.0)
                    || contar(
                        "SELECT COUNT(*) FROM stock_snapshots WHERE fecha = ?1",
                        &[&manana],
                    ) < filas.len() as i64,
                "faltan casos sin snapshot del día siguiente"
            );
        }
    }

    /// Compara cada campo de `existencias_dia_conn` contra SQL directo sobre
    /// las tablas y verifica la identidad de la fila:
    /// `inicial + entradas − traslados − vendidas_todas + ajustes = restantes`,
    /// salvo la desviación documentada de las transferencias cuando el
    /// inicial es estimado (no se revierten).
    fn verificar_escenario(conn: &rusqlite::Connection, fecha: &str, dependiente: Option<&str>) {
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let desde = format!("{} 00:00:00", fecha);
        let hasta = format!("{} 23:59:59", fecha);
        let filtro = dependiente.map(|d| d.trim()).filter(|d| !d.is_empty());

        let filas = existencias_dia_conn(conn, fecha, dependiente).unwrap();
        let mut vistos = HashSet::new();
        for fila in &filas {
            assert!(vistos.insert(fila.product_id), "producto repetido {}", fila.product_id);
        }

        let ventas_todas = mapa_por_producto(
            conn,
            "SELECT si.product_id, COALESCE(SUM(si.cantidad), 0)
             FROM sale_items si JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) = ?1
               AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
             GROUP BY si.product_id",
            rusqlite::params![fecha],
        );
        let ventas_filtradas = mapa_por_producto(
            conn,
            "SELECT si.product_id, COALESCE(SUM(si.cantidad), 0)
             FROM sale_items si JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) = ?1
               AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')
               AND (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)
             GROUP BY si.product_id",
            rusqlite::params![fecha, filtro],
        );
        let recaudado = mapa_por_producto(
            conn,
            "SELECT si.product_id, COALESCE(SUM(si.subtotal), 0)
             FROM sale_items si JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') = 'completada'
               AND (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)
             GROUP BY si.product_id",
            rusqlite::params![fecha, filtro],
        );
        let por_cobrar = mapa_por_producto(
            conn,
            "SELECT si.product_id, COALESCE(SUM(si.subtotal), 0)
             FROM sale_items si JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) = ?1 AND COALESCE(s.estado, 'completada') = 'pendiente'
               AND (?2 IS NULL OR COALESCE(s.dependiente, '') = ?2)
             GROUP BY si.product_id",
            rusqlite::params![fecha, filtro],
        );
        let entradas = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE created_at >= ?1 AND created_at <= ?2 AND product_id IS NOT NULL
               AND ((tipo = 'stock_entry' AND COALESCE(data, '') LIKE '%\"destino\":\"tienda\"%')
                    OR tipo = 'transfer')
             GROUP BY product_id",
            rusqlite::params![desde, hasta],
        );
        let traslados = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM waste
             WHERE created_at >= ?1 AND created_at <= ?2 AND tipo_origen = 'tienda'
             GROUP BY product_id",
            rusqlite::params![desde, hasta],
        );
        let ajustes = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE created_at >= ?1 AND created_at <= ?2 AND tipo = 'stock_adjust' AND product_id IS NOT NULL
             GROUP BY product_id",
            rusqlite::params![desde, hasta],
        );
        let transferencias = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE created_at >= ?1 AND created_at <= ?2 AND tipo = 'transfer' AND product_id IS NOT NULL
             GROUP BY product_id",
            rusqlite::params![desde, hasta],
        );
        let salidas = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE created_at >= ?1 AND created_at <= ?2 AND tipo = 'transfer_negocio' AND product_id IS NOT NULL
             GROUP BY product_id",
            rusqlite::params![desde, hasta],
        );
        let entradas_hist = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE DATE(created_at) >= ?1 AND tipo = 'stock_entry'
               AND COALESCE(data, '') LIKE '%\"destino\":\"tienda\"%'
             GROUP BY product_id",
            rusqlite::params![fecha],
        );
        let mermas_hist = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM waste
             WHERE DATE(created_at) >= ?1 AND tipo_origen = 'tienda' GROUP BY product_id",
            rusqlite::params![fecha],
        );
        let ajustes_hist = mapa_por_producto(
            conn,
            "SELECT product_id, COALESCE(SUM(cantidad), 0) FROM movements
             WHERE DATE(created_at) >= ?1 AND tipo = 'stock_adjust' AND product_id IS NOT NULL
             GROUP BY product_id",
            rusqlite::params![fecha],
        );
        let stock_actual =
            mapa_por_producto(conn, "SELECT product_id, cantidad FROM store_inventory", rusqlite::params![]);
        let snaps = mapa_por_producto(
            conn,
            "SELECT product_id, cantidad FROM stock_snapshots WHERE fecha = ?1",
            rusqlite::params![fecha],
        );
        let mananas = mapa_por_producto(
            conn,
            "SELECT product_id, cantidad FROM stock_snapshots WHERE fecha = date(?1, '+1 day')",
            rusqlite::params![fecha],
        );
        let precios = mapa_por_producto(
            conn,
            "SELECT p.id, COALESCE(si.precio_venta, p.precio_unitario)
             FROM products p LEFT JOIN store_inventory si ON si.product_id = p.id",
            rusqlite::params![],
        );

        // Conjunto esperado: activos + los que tuvieron ventas ese día.
        let mut esperados: HashSet<i64> = HashSet::new();
        {
            let mut stmt = conn.prepare("SELECT id FROM products WHERE activo = 1").unwrap();
            for id in stmt.query_map([], |row| row.get::<_, i64>(0)).unwrap() {
                esperados.insert(id.unwrap());
            }
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT si.product_id FROM sale_items si JOIN sales s ON s.id = si.sale_id
                     WHERE DATE(s.created_at) = ?1
                       AND COALESCE(s.estado, 'completada') IN ('completada', 'pendiente')",
                )
                .unwrap();
            for id in stmt.query_map(rusqlite::params![fecha], |row| row.get::<_, i64>(0)).unwrap() {
                esperados.insert(id.unwrap());
            }
        }
        assert_eq!(
            esperados, vistos,
            "conjunto de productos devuelto para {fecha} (dependiente {dependiente:?})"
        );

        let mut piso_en_cero = 0usize;
        for fila in &filas {
            let id = fila.product_id;
            let nombre: String = conn
                .query_row(
                    "SELECT nombre FROM products WHERE id = ?1",
                    rusqlite::params![id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(fila.nombre, nombre, "nombre de #{id}");

            let vendidas_esperadas = if filtro.is_some() {
                valor(&ventas_filtradas, id)
            } else {
                valor(&ventas_todas, id)
            };
            let ventas_dia = valor(&ventas_todas, id);
            assert_cerca(fila.vendidas, r2(vendidas_esperadas), &format!("vendidas de '{nombre}'"));
            assert_cerca(fila.importe, r2(valor(&recaudado, id)), &format!("importe de '{nombre}'"));
            assert_cerca(fila.por_cobrar, r2(valor(&por_cobrar, id)), &format!("por cobrar de '{nombre}'"));
            assert_cerca(fila.entradas, r2(valor(&entradas, id)), &format!("entradas de '{nombre}'"));
            assert_cerca(fila.traslados, r2(valor(&traslados, id)), &format!("traslados de '{nombre}'"));
            assert_cerca(fila.precio_venta, r2(valor(&precios, id)), &format!("precio venta de '{nombre}'"));

            let snap = snaps.get(&id).copied();
            let manana = mananas.get(&id).copied();
            let stock = valor(&stock_actual, id);

            let inicial_esperada = match snap {
                Some(cantidad) => r2(cantidad),
                None => r2(
                    stock + ventas_dia + valor(&mermas_hist, id)
                        - valor(&entradas_hist, id)
                        - valor(&ajustes_hist, id),
                ),
            };
            assert_cerca(fila.inicial, inicial_esperada, &format!("inicial de '{nombre}'"));
            assert_eq!(fila.es_estimado, snap.is_none(), "es_estimado de '{nombre}'");

            let restantes_esperados = if fecha == hoy {
                r2(stock)
            } else if let Some(manana) = manana {
                r2(manana)
            } else {
                // Fórmula documentada para fechas pasadas sin snapshot del
                // día siguiente, con el piso en 0.
                if inicial_esperada - ventas_dia < 0.0 {
                    piso_en_cero += 1;
                }
                r2((inicial_esperada - ventas_dia).max(0.0))
            };
            assert_cerca(fila.restantes, restantes_esperados, &format!("restantes de '{nombre}'"));
            assert!(fila.restantes >= 0.0, "restantes negativos de '{nombre}': {}", fila.restantes);

            // Identidad de la fila. Solo aplica cuando `restantes` es el
            // stock real (hoy o snapshot del día siguiente):
            //   inicial + entradas − traslados − vendidas + ajustes − salidas
            // Salidas = transferencias de tienda a un punto de venta
            // (`transfer_negocio`). Si el inicial es estimado, la desviación
            // esperada es entradas − salidas: el estimado no revierte ninguna
            // transferencia (limitación documentada).
            if fecha == hoy || manana.is_some() {
                let desviacion = if snap.is_some() {
                    0.0
                } else {
                    valor(&transferencias, id) - valor(&salidas, id)
                };
                let izquierda = r2(
                    fila.inicial + fila.entradas - fila.traslados - ventas_dia
                        + valor(&ajustes, id) - valor(&salidas, id),
                );
                let derecha = r2(fila.restantes + desviacion);
                assert_cerca(
                    izquierda,
                    derecha,
                    &format!("identidad inicial+entradas-traslados-vendidas+ajustes-salidas de '{nombre}'"),
                );
            }
        }

        if fecha != hoy {
            assert!(piso_en_cero > 0, "el escenario no ejercitó el piso en 0 de restantes");
        }
    }

    /// Escenario pseudoaleatorio determinista (semilla fija) para HOY:
    /// compara cada campo de `existencias_dia_conn` con SQL directo, la
    /// identidad de la fila y el filtro de dependiente.
    #[test]
    fn existencias_dia_aleatorio_hoy_cuadra_con_las_tablas() {
        let (db, dir) = db_temp("existencias_azar_hoy");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();

        sembrar_escenario(&conn, &hoy, 0x5EED_CAFE_F00D_1234, false);

        assert_escenario_discriminatorio(&conn, &hoy, false);
        verificar_escenario(&conn, &hoy, None);
        verificar_escenario(&conn, &hoy, Some("Ana"));
        // El filtro solo quita ventas/dinero, no el stock del negocio.
        let filtradas = existencias_dia_conn(&conn, &hoy, Some("Ana")).unwrap();
        assert!(filtradas.iter().any(|f| f.vendidas > 0.0), "el filtro no dejó ventas");
        assert!(filtradas.iter().any(|f| f.vendidas == 0.0), "el filtro no discriminó");
        let filas = existencias_dia_conn(&conn, &hoy, Some("Nadie")).unwrap();
        assert!(filas
            .iter()
            .all(|f| f.vendidas == 0.0 && f.importe == 0.0 && f.por_cobrar == 0.0));

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// El mismo escenario aleatorio para AYER: inicial por snapshot o
    /// estimado, restantes por snapshot del día siguiente o `inicial −
    /// vendidas` (documentado), e identidad solo donde hay snapshot del día
    /// siguiente.
    #[test]
    fn existencias_dia_aleatorio_fecha_pasada_cuadra_con_las_tablas() {
        let (db, dir) = db_temp("existencias_azar_pasado");
        let conn = db.conn.lock().unwrap();
        let ayer = NaiveDate::parse_from_str(&Local::now().format("%Y-%m-%d").to_string(), "%Y-%m-%d")
            .unwrap()
            .pred_opt()
            .unwrap()
            .format("%Y-%m-%d")
            .to_string();

        sembrar_escenario(&conn, &ayer, 0xC0FF_EE00_1234_5678, true);

        assert_escenario_discriminatorio(&conn, &ayer, true);
        verificar_escenario(&conn, &ayer, None);
        verificar_escenario(&conn, &ayer, Some("Luis"));
        let filtradas = existencias_dia_conn(&conn, &ayer, Some("Luis")).unwrap();
        assert!(filtradas.iter().any(|f| f.vendidas > 0.0), "el filtro no dejó ventas");

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
