//! Apertura, movimientos y arqueo de caja por turno.
//!
//! El efectivo esperado al cerrar se calcula con lo que realmente entró y
//! salió desde la apertura:
//!   fondo inicial
//!   + ventas cobradas en efectivo (sin contar ventas a crédito, que se
//!     contabilizan por sus abonos en `credit_payments`)
//!   + abonos de crédito cobrados en efectivo
//!   + ingresos de caja
//!   - retiros
//!   - gastos pagados desde la caja

use chrono::Local;
use rusqlite::OptionalExtension;
use serde::Serialize;
use tauri::State;

use crate::database::Database;
use crate::util::r2;

#[derive(Debug, Serialize, Clone)]
pub struct MovimientoCaja {
    pub id: i64,
    pub tipo: String,
    pub monto: f64,
    pub descripcion: String,
    pub created_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct SesionCaja {
    pub id: i64,
    pub usuario: String,
    pub fondo_inicial: f64,
    pub estado: String,
    pub abierta_at: String,
    pub cerrada_at: Option<String>,
    pub efectivo_esperado: Option<f64>,
    pub efectivo_contado: Option<f64>,
    pub diferencia: Option<f64>,
    pub notas: String,
    /// Movimientos manuales de la sesión (ingresos, retiros, gastos).
    pub movimientos: Vec<MovimientoCaja>,
    pub ingresos: f64,
    pub retiros: f64,
    pub gastos: f64,
    /// Ventas cobradas en efectivo dentro de la sesión.
    pub ventas_efectivo: f64,
    /// Abonos de crédito cobrados en efectivo dentro de la sesión.
    pub cobros_credito_efectivo: f64,
    /// Efectivo que debería haber ahora mismo en la caja.
    pub esperado_actual: f64,
}

fn ahora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn movimientos_sesion(conn: &rusqlite::Connection, sesion_id: i64) -> Result<Vec<MovimientoCaja>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, tipo, monto, COALESCE(descripcion,''), created_at
             FROM caja_movimientos WHERE sesion_id=?1 ORDER BY id DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![sesion_id], |row| {
            Ok(MovimientoCaja {
                id: row.get(0)?,
                tipo: row.get(1)?,
                monto: row.get(2)?,
                descripcion: row.get(3)?,
                created_at: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Calcula (ingresos, retiros, gastos, ventas_efectivo, cobros_credito, esperado).
fn calcular_totales(
    conn: &rusqlite::Connection,
    sesion_id: i64,
    fondo: f64,
    abierta_at: &str,
) -> Result<(f64, f64, f64, f64, f64, f64), String> {
    let (ingresos, retiros, gastos): (f64, f64, f64) = conn
        .query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN tipo='ingreso' THEN monto ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tipo='retiro' THEN monto ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN tipo='gasto' THEN monto ELSE 0 END), 0)
             FROM caja_movimientos WHERE sesion_id=?1",
            rusqlite::params![sesion_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| e.to_string())?;

    // Ventas cobradas en efectivo desde la apertura. Las ventas con abonos
    // en `credit_payments` se excluyen aquí porque se cuentan por sus pagos.
    let ventas_efectivo: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE
                    WHEN COALESCE(s.monto_efectivo,0)+COALESCE(s.monto_transferencia,0) <= 0.005
                         AND COALESCE(s.modo_pago,'efectivo') <> 'transferencia'
                    THEN s.total ELSE COALESCE(s.monto_efectivo,0) END), 0)
             FROM sales s
             WHERE COALESCE(s.estado,'completada') = 'completada'
               AND s.created_at >= ?1
               AND NOT EXISTS (SELECT 1 FROM credit_payments cp WHERE cp.sale_id = s.id)",
            rusqlite::params![abierta_at],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    let cobros_credito: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(monto_efectivo), 0) FROM credit_payments WHERE created_at >= ?1",
            rusqlite::params![abierta_at],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    let ingresos = r2(ingresos);
    let retiros = r2(retiros);
    let gastos = r2(gastos);
    let ventas_efectivo = r2(ventas_efectivo);
    let cobros_credito = r2(cobros_credito);
    let esperado = r2(fondo + ventas_efectivo + cobros_credito + ingresos - retiros - gastos);
    Ok((ingresos, retiros, gastos, ventas_efectivo, cobros_credito, esperado))
}

fn sesion_abierta(conn: &rusqlite::Connection) -> Result<Option<SesionCaja>, String> {
    let row = conn
        .query_row(
            "SELECT id, usuario, fondo_inicial, estado, abierta_at, cerrada_at,
                    efectivo_esperado, efectivo_contado, diferencia, COALESCE(notas,'')
             FROM caja_sesiones WHERE estado='abierta' ORDER BY id DESC LIMIT 1",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<f64>>(6)?,
                    row.get::<_, Option<f64>>(7)?,
                    row.get::<_, Option<f64>>(8)?,
                    row.get::<_, String>(9)?,
                ))
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;

    let Some((id, usuario, fondo, estado, abierta_at, cerrada_at, ee, ec, dif, notas)) = row else {
        return Ok(None);
    };

    let (ingresos, retiros, gastos, ventas_efectivo, cobros_credito, esperado) =
        calcular_totales(conn, id, fondo, &abierta_at)?;
    let movimientos = movimientos_sesion(conn, id)?;

    Ok(Some(SesionCaja {
        id,
        usuario,
        fondo_inicial: fondo,
        estado,
        abierta_at,
        cerrada_at,
        efectivo_esperado: ee,
        efectivo_contado: ec,
        diferencia: dif,
        notas,
        movimientos,
        ingresos,
        retiros,
        gastos,
        ventas_efectivo,
        cobros_credito_efectivo: cobros_credito,
        esperado_actual: esperado,
    }))
}

/// Devuelve la sesión de caja abierta (si existe) con sus totales en vivo.
#[tauri::command]
pub fn estado_caja(db: State<Database>) -> Result<Option<SesionCaja>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    sesion_abierta(&conn)
}

/// Abre un turno de caja con el fondo inicial (cambio) indicado.
#[tauri::command(async)]
pub async fn abrir_caja(db: State<'_, Database>, fondo_inicial: f64, usuario: Option<String>) -> Result<SesionCaja, String> {
    db.licencia.validar()?;
    let fondo = r2(fondo_inicial);
    if !fondo.is_finite() || fondo < 0.0 {
        return Err("El fondo inicial no puede ser negativo".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    if sesion_abierta(&conn)?.is_some() {
        return Err("Ya hay una caja abierta. Ciérrala antes de abrir otra.".to_string());
    }
    let now = ahora();
    conn.execute(
        "INSERT INTO caja_sesiones (usuario, fondo_inicial, estado, abierta_at)
         VALUES (?1, ?2, 'abierta', ?3)",
        rusqlite::params![usuario.unwrap_or_default().trim().to_string(), fondo, now],
    )
    .map_err(|e| e.to_string())?;
    sesion_abierta(&conn)?.ok_or_else(|| "No se pudo abrir la caja".to_string())
}

/// Lógica sincrónica de registro de movimiento (usada por el comando y tests).
///
/// Un retiro o gasto no puede superar el efectivo esperado de la sesión
/// abierta (`esperado_actual`). Lectura de la sesión e INSERT se envuelven en
/// `db.with_transaction` para evitar carreras.
pub(crate) fn registrar_movimiento_caja_inner(
    db: &Database,
    tipo: &str,
    monto: f64,
    descripcion: Option<&str>,
) -> Result<SesionCaja, String> {
    let tipo = tipo.trim().to_lowercase();
    if !["ingreso", "retiro", "gasto"].contains(&tipo.as_str()) {
        return Err("Tipo de movimiento inválido".to_string());
    }
    let monto = r2(monto);
    if !monto.is_finite() || monto <= 0.0 {
        return Err("El monto debe ser mayor a 0".to_string());
    }
    let now = ahora();
    let sesion = db.with_transaction(|conn| {
        let sesion = sesion_abierta(conn)?
            .ok_or_else(|| "No hay una caja abierta. Abre la caja primero.".to_string())?;
        // Un retiro o gasto no puede superar el efectivo esperado de la caja abierta.
        if (tipo == "retiro" || tipo == "gasto") && !(sesion.esperado_actual + 0.005 >= monto) {
            return Err(format!(
                "Efectivo insuficiente: esperado ${:.2}, se solicitó ${:.2}",
                sesion.esperado_actual, monto
            ));
        }
        conn.execute(
            "INSERT INTO caja_movimientos (sesion_id, tipo, monto, descripcion, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                sesion.id,
                tipo,
                monto,
                descripcion.unwrap_or_default().trim().to_string(),
                now,
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(sesion)
    })?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    leer_sesion_por_id(&conn, sesion.id)?.ok_or_else(|| "No se pudo leer la caja".to_string())
}

/// Registra un ingreso, retiro o gasto pagado desde la caja abierta.
#[tauri::command(async)]
pub async fn registrar_movimiento_caja(
    db: State<'_, Database>,
    tipo: String,
    monto: f64,
    descripcion: Option<String>,
) -> Result<SesionCaja, String> {
    db.licencia.validar()?;
    registrar_movimiento_caja_inner(&db, &tipo, monto, descripcion.as_deref())
}

fn leer_sesion_por_id(conn: &rusqlite::Connection, id: i64) -> Result<Option<SesionCaja>, String> {
    let row = conn
        .query_row(
            "SELECT id, usuario, fondo_inicial, estado, abierta_at, cerrada_at,
                    efectivo_esperado, efectivo_contado, diferencia, COALESCE(notas,'')
             FROM caja_sesiones WHERE id=?1",
            rusqlite::params![id],
            |row| {
                Ok(SesionCaja {
                    id: row.get(0)?,
                    usuario: row.get(1)?,
                    fondo_inicial: row.get(2)?,
                    estado: row.get(3)?,
                    abierta_at: row.get(4)?,
                    cerrada_at: row.get(5)?,
                    efectivo_esperado: row.get(6)?,
                    efectivo_contado: row.get(7)?,
                    diferencia: row.get(8)?,
                    notas: row.get(9)?,
                    movimientos: Vec::new(),
                    ingresos: 0.0,
                    retiros: 0.0,
                    gastos: 0.0,
                    ventas_efectivo: 0.0,
                    cobros_credito_efectivo: 0.0,
                    esperado_actual: 0.0,
                })
            },
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(mut sesion) = row else {
        return Ok(None);
    };
    let (ingresos, retiros, gastos, ventas_efectivo, cobros_credito, esperado) =
        calcular_totales(conn, sesion.id, sesion.fondo_inicial, &sesion.abierta_at)?;
    sesion.movimientos = movimientos_sesion(conn, sesion.id)?;
    sesion.ingresos = ingresos;
    sesion.retiros = retiros;
    sesion.gastos = gastos;
    sesion.ventas_efectivo = ventas_efectivo;
    sesion.cobros_credito_efectivo = cobros_credito;
    sesion.esperado_actual = esperado;
    if sesion.estado == "cerrada" {
        sesion.esperado_actual = sesion.efectivo_esperado.unwrap_or(esperado);
    }
    Ok(Some(sesion))
}

/// Cierra la caja abierta comparando el efectivo esperado con el contado.
#[tauri::command]
pub fn cerrar_caja(
    db: State<'_, Database>,
    efectivo_contado: f64,
    notas: Option<String>,
) -> Result<SesionCaja, String> {
    db.licencia.validar()?;
    let contado = r2(efectivo_contado);
    if !contado.is_finite() || contado < 0.0 {
        return Err("El efectivo contado no puede ser negativo".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sesion = sesion_abierta(&conn)?
        .ok_or_else(|| "No hay una caja abierta".to_string())?;
    let now = ahora();
    let diferencia = r2(contado - sesion.esperado_actual);
    conn.execute(
        "UPDATE caja_sesiones
         SET estado='cerrada', cerrada_at=?1, efectivo_esperado=?2, efectivo_contado=?3,
             diferencia=?4, notas=?5
         WHERE id=?6",
        rusqlite::params![
            now,
            sesion.esperado_actual,
            contado,
            diferencia,
            notas.unwrap_or_default().trim().to_string(),
            sesion.id,
        ],
    )
    .map_err(|e| e.to_string())?;

    // Auditoría del cierre en la bitácora general.
    let desc = format!(
        "Cierre de caja #{} ({}): esperado ${:.2}, contado ${:.2}, diferencia ${:.2}",
        sesion.id, sesion.usuario, sesion.esperado_actual, contado, diferencia
    );
    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('caja_cierre', ?1, ?2)",
        rusqlite::params![desc, now],
    )
    .map_err(|e| e.to_string())?;

    leer_sesion_por_id(&conn, sesion.id)?.ok_or_else(|| "No se pudo leer la caja cerrada".to_string())
}

/// Historial de cierres de caja (los más recientes primero).
#[tauri::command]
pub fn listar_sesiones_caja(db: State<'_, Database>, limite: Option<i64>) -> Result<Vec<SesionCaja>, String> {
    let lim = limite.unwrap_or(30).clamp(1, 200);
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, usuario, fondo_inicial, estado, abierta_at, cerrada_at,
                    efectivo_esperado, efectivo_contado, diferencia, COALESCE(notas,'')
             FROM caja_sesiones WHERE estado='cerrada'
             ORDER BY cerrada_at DESC, id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![lim], |row| {
            Ok(SesionCaja {
                id: row.get(0)?,
                usuario: row.get(1)?,
                fondo_inicial: row.get(2)?,
                estado: row.get(3)?,
                abierta_at: row.get(4)?,
                cerrada_at: row.get(5)?,
                efectivo_esperado: row.get(6)?,
                efectivo_contado: row.get(7)?,
                diferencia: row.get(8)?,
                notas: row.get(9)?,
                movimientos: Vec::new(),
                ingresos: 0.0,
                retiros: 0.0,
                gastos: 0.0,
                ventas_efectivo: 0.0,
                cobros_credito_efectivo: 0.0,
                esperado_actual: 0.0,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn_prueba() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE caja_movimientos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sesion_id INTEGER NOT NULL,
                tipo TEXT NOT NULL,
                monto REAL NOT NULL,
                descripcion TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );
            CREATE TABLE sales (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                total REAL NOT NULL,
                monto_efectivo REAL,
                monto_transferencia REAL,
                modo_pago TEXT,
                estado TEXT,
                created_at TEXT
            );
            CREATE TABLE credit_payments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sale_id INTEGER NOT NULL,
                monto_efectivo REAL NOT NULL DEFAULT 0,
                monto_transferencia REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn calcula_esperado_con_ventas_abonos_y_movimientos() {
        let conn = conn_prueba();
        conn.execute_batch(
            "INSERT INTO sales (total, monto_efectivo, monto_transferencia, modo_pago, estado, created_at) VALUES
                (100, 100, 0, 'efectivo', 'completada', '2026-01-01 09:00:00'),
                (50, 20, 30, 'mixto', 'completada', '2026-01-01 10:00:00'),
                (200, 0, 0, 'credito', 'pendiente', '2026-01-01 11:00:00');
             INSERT INTO credit_payments (sale_id, monto_efectivo, monto_transferencia, created_at) VALUES
                (3, 80, 0, '2026-01-01 12:00:00');
             INSERT INTO caja_movimientos (sesion_id, tipo, monto, descripcion, created_at) VALUES
                (1, 'ingreso', 25, 'cambio', '2026-01-01 12:30:00'),
                (1, 'retiro', 40, '', '2026-01-01 13:00:00'),
                (1, 'gasto', 10, '', '2026-01-01 13:30:00');",
        )
        .unwrap();

        let (ing, ret, gas, ventas_ef, cobros, esperado) =
            calcular_totales(&conn, 1, 500.0, "2026-01-01 08:00:00").unwrap();
        assert_eq!((ing, ret, gas), (25.0, 40.0, 10.0));
        assert_eq!(ventas_ef, 120.0);
        assert_eq!(cobros, 80.0);
        assert_eq!(esperado, 500.0 + 120.0 + 80.0 + 25.0 - 40.0 - 10.0);
    }

    #[test]
    fn venta_credito_completada_con_pagos_no_se_duplica() {
        let conn = conn_prueba();
        conn.execute_batch(
            "INSERT INTO sales (total, monto_efectivo, monto_transferencia, modo_pago, estado, created_at)
                VALUES (100, 100, 0, 'efectivo', 'completada', '2026-01-01 10:00:00');
             INSERT INTO credit_payments (sale_id, monto_efectivo, monto_transferencia, created_at)
                VALUES (1, 60, 0, '2026-01-01 11:00:00');",
        )
        .unwrap();
        let (_, _, _, ventas_ef, cobros, esperado) =
            calcular_totales(&conn, 1, 0.0, "2026-01-01 08:00:00").unwrap();
        assert_eq!(ventas_ef, 0.0);
        assert_eq!(cobros, 60.0);
        assert_eq!(esperado, 60.0);
    }

    fn db_caja(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_caja_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    fn abrir_sesion_prueba(db: &Database) -> i64 {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO caja_sesiones (usuario, fondo_inicial, estado, abierta_at)
             VALUES (?1, ?2, 'abierta', ?3)",
            rusqlite::params!["cajero", 1000.0, "2026-01-01 08:00:00"],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn retiro_dentro_de_esperado_se_registra_y_actualiza() {
        let (db, dir) = db_caja("retiro_ok");
        let sesion_id = abrir_sesion_prueba(&db);
        let out = registrar_movimiento_caja_inner(&db, "retiro", 500.0, Some("gasto menor")).unwrap();
        assert_eq!(out.id, sesion_id);
        assert!((out.esperado_actual - 500.0).abs() < 0.001);
        let conn = db.conn.lock().unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM caja_movimientos WHERE sesion_id=?1",
                rusqlite::params![sesion_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn retiro_que_excede_esperado_se_rechaza_sin_insertar() {
        let (db, dir) = db_caja("retiro_excede");
        let sesion_id = abrir_sesion_prueba(&db);
        let res = registrar_movimiento_caja_inner(&db, "retiro", 1500.0, Some("demasiado"));
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Efectivo insuficiente"));
        let conn = db.conn.lock().unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM caja_movimientos WHERE sesion_id=?1",
                rusqlite::params![sesion_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn gasto_exacto_al_esperado_se_permite() {
        let (db, dir) = db_caja("gasto_tope");
        let sesion_id = abrir_sesion_prueba(&db);
        let out = registrar_movimiento_caja_inner(&db, "gasto", 1000.0, Some("tope")).unwrap();
        assert!((out.esperado_actual).abs() < 0.001);
        let conn = db.conn.lock().unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM caja_movimientos WHERE sesion_id=?1",
                rusqlite::params![sesion_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ingreso_no_tiene_limite_de_esperado() {
        let (db, dir) = db_caja("ingreso_libre");
        let _sesion_id = abrir_sesion_prueba(&db);
        let out = registrar_movimiento_caja_inner(&db, "ingreso", 5000.0, Some("abono")).unwrap();
        assert!((out.esperado_actual - 6000.0).abs() < 0.001);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn movimiento_sin_caja_abierta_falla() {
        let (db, dir) = db_caja("sin_caja");
        let res = registrar_movimiento_caja_inner(&db, "retiro", 100.0, None);
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("No hay una caja abierta"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
