//! Cálculo de puntos, productos «sin puntos», vencimiento a 15 días y
//! reinicio del plazo.
//!
//! Todas las funciones que usan la base reciben `&rusqlite::Connection` y NO
//! abren transacciones propias: están pensadas para ejecutarse dentro de
//! `Database::with_transaction` (que no es reentrante).

use std::collections::HashSet;

use chrono::{Duration, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension};

pub(crate) const DIAS_VIGENCIA: i64 = 15;

pub(crate) const TIPO_SUMA: &str = "suma";
pub(crate) const TIPO_CANJE: &str = "canje";
pub(crate) const TIPO_VENCIMIENTO: &str = "vencimiento";
pub(crate) const TIPO_REVERSION: &str = "reversion";
pub(crate) const TIPO_CORRECCION: &str = "correccion";

const FORMATO_FECHA: &str = "%Y-%m-%d %H:%M:%S";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultadoSuma {
    pub puntos_sumados: i64,
    pub puntos_vencidos: i64,
    pub saldo_final: i64,
    pub vencen_en: Option<String>,
}

fn parse_fecha(fecha: &str) -> Result<NaiveDateTime, String> {
    NaiveDateTime::parse_from_str(fecha.trim(), FORMATO_FECHA)
        .map_err(|_| "Fecha inválida (use YYYY-MM-DD HH:MM:SS)".to_string())
}

/// Valida una fecha/hora `YYYY-MM-DD HH:MM:SS` y la devuelve normalizada.
pub(crate) fn normalizar_fecha(fecha: &str) -> Result<String, String> {
    Ok(parse_fecha(fecha)?.format(FORMATO_FECHA).to_string())
}

/// Vigencia hasta el final del día 15 (hora local): si la compra es el día D,
/// vence el día D+15 a las `23:59:59` (`YYYY-MM-DD 23:59:59`).
pub(crate) fn fin_de_vigencia(fecha: &str) -> Result<String, String> {
    let dt = parse_fecha(fecha)?;
    let dia = (dt + Duration::days(DIAS_VIGENCIA)).date();
    let fin = dia
        .and_hms_opt(23, 59, 59)
        .ok_or_else(|| "Fecha inválida".to_string())?;
    Ok(fin.format(FORMATO_FECHA).to_string())
}

/// `true` si `fecha_actual` es estrictamente posterior a `fecha_limite`
/// (ambas `YYYY-MM-DD HH:MM:SS`).
pub(crate) fn fecha_posterior_a(fecha_actual: &str, fecha_limite: &str) -> Result<bool, String> {
    Ok(parse_fecha(fecha_actual)? > parse_fecha(fecha_limite)?)
}

/// 2 puntos por cada 100 CUP completos de los productos que sí suman.
///
/// `items` son pares `(producto_id, importe_subtotal)`. El redondeo se hace
/// sobre la SUMA de los productos que suman: se excluyen los productos
/// marcados «sin puntos» y se trabaja en centavos redondeados para evitar
/// errores de punto flotante. No recibe método de pago: el precio y los
/// puntos son iguales en efectivo y transferencia.
pub(crate) fn calcular_puntos(items: &[(i64, f64)], sin_puntos: &HashSet<i64>) -> i64 {
    let mut total_centavos: i64 = 0;
    for (producto_id, importe) in items {
        if sin_puntos.contains(producto_id) {
            continue;
        }
        if !importe.is_finite() || *importe <= 0.0 {
            continue;
        }
        total_centavos += (*importe * 100.0).round() as i64;
    }
    let bloques = total_centavos / 10_000;
    bloques * 2
}

pub(crate) fn productos_sin_puntos(conn: &Connection) -> Result<HashSet<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT producto_id FROM vyg_productos_sin_puntos")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    let mut resultado = HashSet::new();
    for fila in filas {
        resultado.insert(fila.map_err(|e| e.to_string())?);
    }
    Ok(resultado)
}

/// Lista los ids de productos marcados «sin puntos», ordenados por id.
pub(crate) fn listar_productos_sin_puntos(conn: &Connection) -> Result<Vec<i64>, String> {
    let mut stmt = conn
        .prepare("SELECT producto_id FROM vyg_productos_sin_puntos ORDER BY producto_id ASC")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| row.get::<_, i64>(0))
        .map_err(|e| e.to_string())?;
    let mut resultado = Vec::new();
    for fila in filas {
        resultado.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(resultado)
}

/// Marca un producto como «sin puntos». Idempotente: si ya estaba marcado no
/// cambia quién lo marcó ni la fecha original.
pub(crate) fn marcar_producto_sin_puntos(
    conn: &Connection,
    producto_id: i64,
    usuario: &str,
    fecha: &str,
) -> Result<(), String> {
    let fecha = normalizar_fecha(fecha)?;
    conn.execute(
        "INSERT OR IGNORE INTO vyg_productos_sin_puntos
            (producto_id, creado_por, created_at)
         VALUES (?1, ?2, ?3)",
        rusqlite::params![producto_id, usuario.trim(), fecha],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub(crate) fn quitar_producto_sin_puntos(
    conn: &Connection,
    producto_id: i64,
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM vyg_productos_sin_puntos WHERE producto_id = ?1",
        rusqlite::params![producto_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Expira los puntos de un cliente si su plazo ya venció
/// (`fecha > vencen_en` estricto: a las `23:59:59` del día 15 aún valen y a
/// las `00:00:00` del día siguiente vencen).
///
/// Si vence con saldo positivo deja un movimiento `vencimiento` con
/// `venta_id = NULL`, `puntos = -saldo`, saldo 0 y `vencen_en = NULL`.
/// Si el saldo es `<= 0`, limpia un `vencen_en` residual sin registrar
/// movimiento. Devuelve los puntos vencidos (0 si no había nada que vencer).
pub(crate) fn procesar_vencimiento_cliente(
    conn: &Connection,
    cliente_id: i64,
    usuario: &str,
    fecha: &str,
) -> Result<i64, String> {
    let fecha = normalizar_fecha(fecha)?;
    let datos: Option<(i64, Option<String>)> = conn
        .query_row(
            "SELECT saldo_puntos, vencen_en FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![cliente_id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<String>>(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((saldo, vencen_en)) = datos else {
        return Err("Cliente no encontrado".to_string());
    };

    let Some(vencen_en) = vencen_en else {
        return Ok(0);
    };

    let vence_dt = parse_fecha(&vencen_en)?;
    let fecha_dt = parse_fecha(&fecha)?;

    if saldo > 0 && fecha_dt > vence_dt {
        conn.execute(
            "INSERT INTO vyg_movimientos
                (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
             VALUES (?1, NULL, ?2, ?3, 0, 'Vencimiento de puntos', ?4, ?5)",
            rusqlite::params![cliente_id, TIPO_VENCIMIENTO, -saldo, usuario, fecha],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE vyg_clientes
             SET saldo_puntos = 0, vencen_en = NULL, updated_at = ?1
             WHERE id = ?2",
            rusqlite::params![fecha, cliente_id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(saldo);
    }

    // Sin saldo positivo no hay nada que vencer; se limpia un vencen_en
    // residual sin registrar movimiento.
    if saldo <= 0 {
        conn.execute(
            "UPDATE vyg_clientes
             SET vencen_en = NULL, updated_at = ?1
             WHERE id = ?2 AND vencen_en IS NOT NULL",
            rusqlite::params![fecha, cliente_id],
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(0)
}

/// Procesa el vencimiento de todos los clientes con puntos vencidos a la
/// fecha indicada. Devuelve el total de puntos vencidos.
pub(crate) fn procesar_vencimientos(
    conn: &Connection,
    usuario: &str,
    fecha: &str,
) -> Result<i64, String> {
    let fecha = normalizar_fecha(fecha)?;
    let fecha_dt = parse_fecha(&fecha)?;

    // Se recolectan los candidatos antes de escribir para no mantener un
    // cursor abierto mientras se insertan movimientos. Se incluyen también
    // saldos <= 0 con `vencen_en` residual para limpiarlo.
    let candidatos: Vec<(i64, String, i64)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, vencen_en, saldo_puntos FROM vyg_clientes
                 WHERE vencen_en IS NOT NULL
                 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut lista = Vec::new();
        for fila in filas {
            lista.push(fila.map_err(|e| e.to_string())?);
        }
        lista
    };

    let mut total_vencido = 0_i64;
    for (cliente_id, vencen_en, saldo) in candidatos {
        let vence_dt = parse_fecha(&vencen_en)?;
        if saldo <= 0 || fecha_dt > vence_dt {
            total_vencido += procesar_vencimiento_cliente(conn, cliente_id, usuario, &fecha)?;
        }
    }
    Ok(total_vencido)
}

/// Suma puntos a un cliente. Solo acepta `puntos >= 0` (rechaza negativos);
/// los canjes, reversiones y correcciones usarán sus propios movimientos en
/// fases posteriores y no restan a través de esta función.
///
/// Una venta del módulo requiere `venta_id`: se rechaza si falta, incluso con
/// 0 puntos. Toda venta válida registra SIEMPRE un movimiento `suma` (aunque
/// los puntos sean 0) para que el índice único `(venta_id, tipo)` impida
/// procesarla dos veces y para contar compras/«volvió».
///
/// Orden:
/// 1. Se exige `venta_id` y se rechaza una segunda suma para la misma venta.
/// 2. Se expiran primero los puntos vencidos del cliente, antes de sumar los
///    nuevos (el movimiento de vencimiento queda con id menor).
/// 3. Se inserta el movimiento `suma` (siempre) y se actualiza el saldo.
/// 4. Cada compra reinicia el plazo: si el saldo resultante es positivo,
///    `vencen_en` = fin del día 15 (hora local) de esta fecha; si es `<= 0`,
///    `vencen_en = NULL`. Esto aplica aunque la compra haya dado 0 puntos.
pub(crate) fn sumar_puntos(
    conn: &Connection,
    cliente_id: i64,
    venta_id: Option<i64>,
    puntos: i64,
    descripcion: &str,
    usuario: &str,
    fecha: &str,
) -> Result<ResultadoSuma, String> {
    if puntos < 0 {
        return Err("Los puntos a sumar no pueden ser negativos".to_string());
    }
    let Some(venta_id) = venta_id else {
        return Err("Una venta del módulo requiere venta_id".to_string());
    };
    let fecha = normalizar_fecha(fecha)?;

    let ya_existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM vyg_movimientos
             WHERE venta_id = ?1 AND tipo = ?2",
            rusqlite::params![venta_id, TIPO_SUMA],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if ya_existe > 0 {
        return Err(format!(
            "La venta #{} ya fue registrada en puntos",
            venta_id
        ));
    }

    // Los puntos vencidos se eliminan antes de sumar los nuevos.
    let puntos_vencidos = procesar_vencimiento_cliente(conn, cliente_id, usuario, &fecha)?;

    let saldo_actual: i64 = conn
        .query_row(
            "SELECT saldo_puntos FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let saldo_final = saldo_actual + puntos;

    let resultado = conn.execute(
        "INSERT INTO vyg_movimientos
            (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            cliente_id,
            venta_id,
            TIPO_SUMA,
            puntos,
            saldo_final,
            descripcion,
            usuario,
            fecha
        ],
    );
    match resultado {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            return Err(format!(
                "La venta #{} ya fue registrada en puntos",
                venta_id
            ));
        }
        Err(e) => return Err(e.to_string()),
    }

    let vencen_en = if saldo_final > 0 {
        Some(fin_de_vigencia(&fecha)?)
    } else {
        None
    };

    conn.execute(
        "UPDATE vyg_clientes
         SET saldo_puntos = ?1, vencen_en = ?2, updated_at = ?3
         WHERE id = ?4",
        rusqlite::params![saldo_final, vencen_en, fecha, cliente_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(ResultadoSuma {
        puntos_sumados: puntos,
        puntos_vencidos,
        saldo_final,
        vencen_en,
    })
}

/// Registra los puntos de una compra para un cliente. Lee los productos «sin
/// puntos» de la base, calcula con `calcular_puntos` y suma en una sola
/// operación sobre la conexión recibida (sin abrir transacción propia).
pub(crate) fn registrar_compra(
    conn: &Connection,
    cliente_id: i64,
    venta_id: i64,
    items: &[(i64, f64)],
    usuario: &str,
    fecha: &str,
) -> Result<ResultadoSuma, String> {
    let sin_puntos = productos_sin_puntos(conn)?;
    let puntos = calcular_puntos(items, &sin_puntos);
    let descripcion = format!("Compra #{}", venta_id);
    sumar_puntos(
        conn,
        cliente_id,
        Some(venta_id),
        puntos,
        &descripcion,
        usuario,
        fecha,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::vuelve_y_gana::clientes::{crear_cliente, obtener_cliente};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_pts_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    fn limpiar(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    fn crear_cliente_prueba(conn: &Connection, telefono: &str) -> i64 {
        crear_cliente(conn, telefono, "Cliente Prueba", "2026-01-01 09:00:00").unwrap()
    }

    fn contar_movimientos(conn: &Connection, cliente_id: i64, tipo: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1 AND tipo = ?2",
            rusqlite::params![cliente_id, tipo],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn calcular_puntos_bloques_completos_de_100_cup() {
        let sin_puntos = HashSet::new();
        let casos: &[(f64, i64)] = &[
            (99.99, 0),
            (100.0, 2),
            (199.99, 2),
            (200.0, 4),
            (999.0, 18),
            (1000.0, 20),
        ];
        for (importe, esperado) in casos {
            assert_eq!(
                calcular_puntos(&[(1, *importe)], &sin_puntos),
                *esperado,
                "importe {importe}"
            );
        }
        assert_eq!(calcular_puntos(&[], &sin_puntos), 0);
        // El redondeo es sobre la suma: 50 + 50 = 100 completos -> 2.
        assert_eq!(
            calcular_puntos(&[(1, 50.0), (2, 50.0)], &sin_puntos),
            2
        );
        // 60 + 60 = 120 -> 1 bloque completo -> 2.
        assert_eq!(
            calcular_puntos(&[(1, 60.0), (2, 60.0)], &sin_puntos),
            2
        );
        // Importes negativos o cero no restan ni suman.
        assert_eq!(calcular_puntos(&[(1, -100.0)], &sin_puntos), 0);
        assert_eq!(calcular_puntos(&[(1, 0.0)], &sin_puntos), 0);
    }

    #[test]
    fn calcular_puntos_excluye_productos_sin_puntos() {
        let sin_puntos: HashSet<i64> = [2_i64].into_iter().collect();
        // 100 regular + 500 sin puntos -> solo cuenta el regular -> 2.
        assert_eq!(
            calcular_puntos(&[(1, 100.0), (2, 500.0)], &sin_puntos),
            2
        );
        // Solo productos sin puntos -> 0.
        assert_eq!(calcular_puntos(&[(2, 500.0)], &sin_puntos), 0);
        // El regular de 50 + 50 sin puntos no completa bloque -> 0.
        assert_eq!(
            calcular_puntos(&[(1, 50.0), (2, 50.0)], &sin_puntos),
            0
        );
    }

    #[test]
    fn productos_sin_puntos_marcar_es_idempotente_y_quitar() {
        let (db, dir) = db_temporal("sin_puntos_marcar");
        {
            let conn = db.conn.lock().unwrap();
            assert!(productos_sin_puntos(&conn).unwrap().is_empty());
            assert!(listar_productos_sin_puntos(&conn).unwrap().is_empty());

            marcar_producto_sin_puntos(&conn, 9, "dueno", "2026-01-01 10:00:00").unwrap();
            marcar_producto_sin_puntos(&conn, 7, "dueno", "2026-01-01 10:00:00").unwrap();
            marcar_producto_sin_puntos(&conn, 7, "otro", "2026-02-01 10:00:00").unwrap();

            let marcados = productos_sin_puntos(&conn).unwrap();
            assert_eq!(marcados, HashSet::from([7_i64, 9_i64]));
            assert_eq!(listar_productos_sin_puntos(&conn).unwrap(), vec![7, 9]);

            let (creado_por, created_at): (String, String) = conn
                .query_row(
                    "SELECT creado_por, created_at FROM vyg_productos_sin_puntos
                     WHERE producto_id = 7",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(creado_por, "dueno");
            assert_eq!(created_at, "2026-01-01 10:00:00");

            let filas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_productos_sin_puntos WHERE producto_id = 7",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(filas, 1);

            quitar_producto_sin_puntos(&conn, 7).unwrap();
            quitar_producto_sin_puntos(&conn, 7).unwrap();
            assert_eq!(
                productos_sin_puntos(&conn).unwrap(),
                HashSet::from([9_i64])
            );
            assert_eq!(listar_productos_sin_puntos(&conn).unwrap(), vec![9]);
            quitar_producto_sin_puntos(&conn, 9).unwrap();
            assert!(productos_sin_puntos(&conn).unwrap().is_empty());
            assert!(listar_productos_sin_puntos(&conn).unwrap().is_empty());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn registrar_compra_aplica_sin_puntos_y_registra_suma_cero() {
        let (db, dir) = db_temporal("registrar_compra_sin_puntos");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-1000");
            marcar_producto_sin_puntos(&conn, 2, "dueno", "2026-01-01 09:00:00").unwrap();

            // 100 regular (producto 1) + 500 sin puntos (producto 2) -> 2.
            let resultado = registrar_compra(
                &conn,
                cliente_id,
                10,
                &[(1, 100.0), (2, 500.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(resultado.puntos_sumados, 2);
            assert_eq!(resultado.saldo_final, 2);
            assert_eq!(resultado.puntos_vencidos, 0);
            assert_eq!(
                resultado.vencen_en.as_deref(),
                Some("2026-01-16 23:59:59")
            );
            let (descripcion, usuario, created_at): (String, String, String) = conn
                .query_row(
                    "SELECT descripcion, usuario, created_at FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'suma' AND venta_id = 10",
                    rusqlite::params![cliente_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(descripcion, "Compra #10");
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-01 10:00:00");

            // Solo productos sin puntos -> 0 puntos, SÍ se registra movimiento
            // `suma` con 0 y el plazo se reinicia con el saldo anterior.
            let resultado_cero = registrar_compra(
                &conn,
                cliente_id,
                11,
                &[(2, 500.0)],
                "cajero",
                "2026-01-10 10:00:00",
            )
            .unwrap();
            assert_eq!(resultado_cero.puntos_sumados, 0);
            assert_eq!(resultado_cero.saldo_final, 2);
            assert_eq!(
                resultado_cero.vencen_en.as_deref(),
                Some("2026-01-25 23:59:59")
            );
            let (puntos, saldo_despues, usuario, created_at): (i64, i64, String, String) = conn
                .query_row(
                    "SELECT puntos, saldo_despues, usuario, created_at FROM vyg_movimientos
                     WHERE venta_id = 11 AND tipo = 'suma'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(puntos, 0);
            assert_eq!(saldo_despues, 2);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-10 10:00:00");
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'suma'",
                    rusqlite::params![cliente_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                2
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn vencimiento_a_los_15_dias_registra_movimiento() {
        let (db, dir) = db_temporal("vencimiento_15_dias");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-2000");

            let resultado = sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                2,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(
                resultado,
                ResultadoSuma {
                    puntos_sumados: 2,
                    puntos_vencidos: 0,
                    saldo_final: 2,
                    vencen_en: Some("2026-01-16 23:59:59".to_string()),
                }
            );

            // Hasta las 23:59:59 del día 15 aún valen (vence estricto >).
            let limites = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-16 23:59:59",
            )
            .unwrap();
            assert_eq!(limites, 0);
            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 2);
            assert_eq!(cliente.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 0);

            // A las 00:00:00 del día 17 (día siguiente al fin del plazo) ya
            // vence y registra movimiento.
            let vencidos = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-17 00:00:00",
            )
            .unwrap();
            assert_eq!(vencidos, 2);
            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 0);
            assert_eq!(cliente.vencen_en, None);
            let (puntos, saldo_despues, usuario, created_at, descripcion): (
                i64,
                i64,
                String,
                String,
                String,
            ) = conn
                .query_row(
                    "SELECT puntos, saldo_despues, usuario, created_at, descripcion
                     FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![cliente_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .unwrap();
            assert_eq!(puntos, -2);
            assert_eq!(saldo_despues, 0);
            assert_eq!(usuario, "sistema");
            assert_eq!(created_at, "2026-01-17 00:00:00");
            assert_eq!(descripcion, "Vencimiento de puntos");

            // Llamar de nuevo ya vencido no duplica ni inserta movimientos.
            let otra_vez = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-18 10:00:00",
            )
            .unwrap();
            assert_eq!(otra_vez, 0);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 1);

            // Pasados los 15 días también expira.
            let cliente2 = crear_cliente_prueba(&conn, "555-2001");
            sumar_puntos(
                &conn,
                cliente2,
                Some(2),
                2,
                "Compra #2",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            let vencidos2 = procesar_vencimiento_cliente(
                &conn,
                cliente2,
                "sistema",
                "2026-01-20 08:00:00",
            )
            .unwrap();
            assert_eq!(vencidos2, 2);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn vencimiento_ocurre_antes_de_sumar_nuevos_puntos() {
        let (db, dir) = db_temporal("vencimiento_antes_de_sumar");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-3000");

            sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                2,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();

            // El 17/01 ya pasó el fin del día 15 (16/01 23:59:59): primero
            // vencen los 2 puntos anteriores y luego se suman los nuevos.
            let resultado = sumar_puntos(
                &conn,
                cliente_id,
                Some(2),
                4,
                "Compra #2",
                "cajero",
                "2026-01-17 11:00:00",
            )
            .unwrap();
            assert_eq!(
                resultado,
                ResultadoSuma {
                    puntos_sumados: 4,
                    puntos_vencidos: 2,
                    saldo_final: 4,
                    vencen_en: Some("2026-02-01 23:59:59".to_string()),
                }
            );

            let movimientos: Vec<(i64, Option<i64>, String, i64, i64, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, venta_id, tipo, puntos, saldo_despues, created_at
                         FROM vyg_movimientos
                         WHERE cliente_id = ?1
                         ORDER BY id",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map(rusqlite::params![cliente_id], |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    })
                    .unwrap();
                filas.filter_map(|r| r.ok()).collect()
            };
            assert_eq!(movimientos.len(), 3);
            assert_eq!(movimientos[0].2, TIPO_SUMA);
            assert_eq!(movimientos[0].1, Some(1));
            assert_eq!(movimientos[0].3, 2);
            assert_eq!(movimientos[0].4, 2);

            assert_eq!(movimientos[1].2, TIPO_VENCIMIENTO);
            assert_eq!(movimientos[1].1, None);
            assert_eq!(movimientos[1].3, -2);
            assert_eq!(movimientos[1].4, 0);
            assert_eq!(movimientos[1].5, "2026-01-17 11:00:00");
            assert!(movimientos[1].0 < movimientos[2].0, "vencimiento va antes que la suma");

            assert_eq!(movimientos[2].2, TIPO_SUMA);
            assert_eq!(movimientos[2].1, Some(2));
            assert_eq!(movimientos[2].3, 4);
            assert_eq!(movimientos[2].4, 4);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn cada_compra_reinicia_el_plazo_a_15_dias() {
        let (db, dir) = db_temporal("reinicio_plazo");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-4000");

            let r1 = sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                2,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Segunda compra el 10 de enero: acumula y reinicia el plazo.
            let r2 = sumar_puntos(
                &conn,
                cliente_id,
                Some(2),
                2,
                "Compra #2",
                "cajero",
                "2026-01-10 09:00:00",
            )
            .unwrap();
            assert_eq!(r2.saldo_final, 4);
            assert_eq!(r2.puntos_vencidos, 0);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));
            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));

            // El 16 de enero ya no vence nada: el plazo se corrió al 25.
            let vencidos_16 = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-16 10:00:00",
            )
            .unwrap();
            assert_eq!(vencidos_16, 0);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 0);
            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 4);

            // A las 23:59:59 del día 25 aún valen; vencen al día siguiente.
            let vencidos_25 = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-25 23:59:59",
            )
            .unwrap();
            assert_eq!(vencidos_25, 0);
            let vencidos_26 = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-26 00:00:00",
            )
            .unwrap();
            assert_eq!(vencidos_26, 4);
            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 0);
            assert_eq!(cliente.vencen_en, None);
            let movimiento_puntos: i64 = conn
                .query_row(
                    "SELECT puntos FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'
                     ORDER BY id DESC LIMIT 1",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movimiento_puntos, -4);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn procesar_vencimientos_masivo_solo_toca_a_los_vencidos() {
        let (db, dir) = db_temporal("vencimientos_masivo");
        {
            let conn = db.conn.lock().unwrap();
            let c1 = crear_cliente_prueba(&conn, "555-5001");
            let c2 = crear_cliente_prueba(&conn, "555-5002");
            let c3 = crear_cliente_prueba(&conn, "555-5003");

            sumar_puntos(&conn, c1, Some(1), 2, "Compra #1", "cajero", "2026-01-01 10:00:00")
                .unwrap();
            sumar_puntos(&conn, c2, Some(2), 4, "Compra #2", "cajero", "2026-01-02 10:00:00")
                .unwrap();
            sumar_puntos(&conn, c3, Some(3), 2, "Compra #3", "cajero", "2026-01-10 10:00:00")
                .unwrap();

            // c1 vence 16/01 23:59:59, c2 vence 17/01 23:59:59, c3 vence 25/01 23:59:59.
            let total = procesar_vencimientos(&conn, "sistema", "2026-01-18 00:00:00").unwrap();
            assert_eq!(total, 6);

            assert_eq!(obtener_cliente(&conn, c1).unwrap().unwrap().saldo_puntos, 0);
            assert_eq!(obtener_cliente(&conn, c1).unwrap().unwrap().vencen_en, None);
            assert_eq!(obtener_cliente(&conn, c2).unwrap().unwrap().saldo_puntos, 0);
            assert_eq!(obtener_cliente(&conn, c2).unwrap().unwrap().vencen_en, None);

            let vigente = obtener_cliente(&conn, c3).unwrap().unwrap();
            assert_eq!(vigente.saldo_puntos, 2);
            assert_eq!(vigente.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));

            assert_eq!(contar_movimientos(&conn, c1, TIPO_VENCIMIENTO), 1);
            assert_eq!(contar_movimientos(&conn, c2, TIPO_VENCIMIENTO), 1);
            assert_eq!(contar_movimientos(&conn, c3, TIPO_VENCIMIENTO), 0);

            let (puntos_c2, usuario, created_at): (i64, String, String) = conn
                .query_row(
                    "SELECT puntos, usuario, created_at FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![c2],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(puntos_c2, -4);
            assert_eq!(usuario, "sistema");
            assert_eq!(created_at, "2026-01-18 00:00:00");

            // Repetir no duplica vencimientos.
            let repetido = procesar_vencimientos(&conn, "sistema", "2026-01-18 00:00:00").unwrap();
            assert_eq!(repetido, 0);
            assert_eq!(contar_movimientos(&conn, c1, TIPO_VENCIMIENTO), 1);
            assert_eq!(contar_movimientos(&conn, c2, TIPO_VENCIMIENTO), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn indice_unico_venta_tipo_impide_sumar_dos_veces_y_permite_vencimientos_null() {
        let (db, dir) = db_temporal("indice_venta_tipo");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-6000");

            let primero = sumar_puntos(
                &conn,
                cliente_id,
                Some(42),
                2,
                "Compra #42",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(primero.saldo_final, 2);

            let error = sumar_puntos(
                &conn,
                cliente_id,
                Some(42),
                2,
                "Compra #42 repetida",
                "cajero",
                "2026-01-01 10:05:00",
            )
            .unwrap_err();
            assert_eq!(error, "La venta #42 ya fue registrada en puntos");

            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 2, "no debe duplicar puntos");
            let movimientos_suma: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos
                     WHERE venta_id = 42 AND tipo = 'suma'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movimientos_suma, 1);

            // El índice único subyacente también rechaza un INSERT directo.
            let directo = conn.execute(
                "INSERT INTO vyg_movimientos
                    (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                 VALUES (?1, 42, 'suma', 2, 4, 'duplicado', 'cajero', '2026-01-01 10:06:00')",
                rusqlite::params![cliente_id],
            );
            assert!(directo.is_err());

            // Varios vencimientos con venta_id NULL sí se permiten (NULL no
            // colisiona en el índice único de SQLite).
            let otro_cliente = crear_cliente_prueba(&conn, "555-6001");
            sumar_puntos(
                &conn,
                otro_cliente,
                Some(43),
                2,
                "Compra #43",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                cliente_id,
                Some(44),
                2,
                "Compra #44",
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap();

            // cliente1 reinició su plazo con la compra 44 (2+2=4 puntos,
            // vencen el 17/01 10:00); cliente2 tiene 2 que vencen el 16/01.
            let vencidos = procesar_vencimientos(&conn, "sistema", "2026-01-20 10:00:00").unwrap();
            assert_eq!(vencidos, 6);
            let vencimientos_null: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos
                     WHERE venta_id IS NULL AND tipo = 'vencimiento'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(vencimientos_null, 2);

            // Dos vencimientos seguidos del mismo cliente (dos ciclos) también
            // conviven con venta_id NULL.
            sumar_puntos(
                &conn,
                cliente_id,
                Some(45),
                2,
                "Compra #45",
                "cajero",
                "2026-01-21 10:00:00",
            )
            .unwrap();
            let vencidos2 = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-02-06 10:00:00",
            )
            .unwrap();
            assert_eq!(vencidos2, 2);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 2);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn fechas_invalidas_y_puntos_negativos_se_rechazan() {
        let (db, dir) = db_temporal("validaciones");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-7000");
            let error = sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                2,
                "Compra #1",
                "cajero",
                "2026-01-01",
            )
            .unwrap_err();
            assert_eq!(error, "Fecha inválida (use YYYY-MM-DD HH:MM:SS)");

            let error = sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                -2,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap_err();
            assert_eq!(error, "Los puntos a sumar no pueden ser negativos");

            let error = procesar_vencimiento_cliente(&conn, 9999, "sistema", "2026-01-01 10:00:00")
                .unwrap_err();
            assert_eq!(error, "Cliente no encontrado");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn tipos_de_movimiento_constantes_coinciden_con_el_check() {
        assert_eq!(TIPO_SUMA, "suma");
        assert_eq!(TIPO_CANJE, "canje");
        assert_eq!(TIPO_VENCIMIENTO, "vencimiento");
        assert_eq!(TIPO_REVERSION, "reversion");
        assert_eq!(TIPO_CORRECCION, "correccion");

        let (db, dir) = db_temporal("tipos_movimiento");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-8000");
            for tipo in [
                TIPO_SUMA,
                TIPO_CANJE,
                TIPO_VENCIMIENTO,
                TIPO_REVERSION,
                TIPO_CORRECCION,
            ] {
                conn.execute(
                    "INSERT INTO vyg_movimientos
                        (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                     VALUES (?1, NULL, ?2, 0, 0, '', 'test', '2026-01-01 10:00:00')",
                    rusqlite::params![cliente_id, tipo],
                )
                .unwrap_or_else(|e| panic!("el tipo {tipo} debe ser válido: {e}"));
            }
            let invalido = conn.execute(
                "INSERT INTO vyg_movimientos
                    (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                 VALUES (?1, NULL, 'otro', 0, 0, '', 'test', '2026-01-01 10:00:00')",
                rusqlite::params![cliente_id],
            );
            assert!(invalido.is_err(), "el CHECK debe rechazar tipos desconocidos");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn fin_de_vigencia_es_fin_del_dia_15_local() {
        assert_eq!(
            fin_de_vigencia("2026-01-01 10:00:00").unwrap(),
            "2026-01-16 23:59:59"
        );
        // Sin importar la hora de la compra, vence al final del día 15.
        assert_eq!(
            fin_de_vigencia("2026-01-01 23:59:59").unwrap(),
            "2026-01-16 23:59:59"
        );
        assert_eq!(
            fin_de_vigencia("2026-01-20 08:15:30").unwrap(),
            "2026-02-04 23:59:59"
        );
        assert_eq!(
            fin_de_vigencia("2028-02-20 12:00:00").unwrap(),
            "2028-03-06 23:59:59"
        );
        assert!(fin_de_vigencia("2026-01-01").is_err());

        // Vencimiento estricto: a las 23:59:59 aún vale; 00:00:00 del día
        // siguiente ya vence.
        assert!(!fecha_posterior_a("2026-01-16 23:59:59", "2026-01-16 23:59:59").unwrap());
        assert!(fecha_posterior_a("2026-01-17 00:00:00", "2026-01-16 23:59:59").unwrap());
        assert!(!fecha_posterior_a("2026-01-16 23:59:58", "2026-01-16 23:59:59").unwrap());
    }

    #[test]
    fn sumar_sin_venta_id_falla_sin_modificar_nada() {
        let (db, dir) = db_temporal("sin_venta_id");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id = crear_cliente_prueba(&conn, "555-9100");

            for puntos in [2_i64, 0_i64] {
                let error = sumar_puntos(
                    &conn,
                    cliente_id,
                    None,
                    puntos,
                    "Suma sin venta",
                    "cajero",
                    "2026-01-01 10:00:00",
                )
                .unwrap_err();
                assert_eq!(error, "Una venta del módulo requiere venta_id");
            }

            let cliente = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cliente.saldo_puntos, 0);
            assert_eq!(cliente.vencen_en, None);
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1",
                    rusqlite::params![cliente_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                0
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn saldo_cero_o_negativo_no_deja_fecha_y_vencimientos_limpia_residual() {
        let (db, dir) = db_temporal("saldo_cero_negativo");
        {
            let conn = db.conn.lock().unwrap();
            let c1 = crear_cliente_prueba(&conn, "555-9200");
            let c2 = crear_cliente_prueba(&conn, "555-9201");
            let c3 = crear_cliente_prueba(&conn, "555-9202");

            // Saldos residuales <= 0 con vencen_en presente.
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 0, vencen_en = '2026-01-16 23:59:59' WHERE id = ?1",
                rusqlite::params![c1],
            )
            .unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = -5, vencen_en = '2026-01-16 23:59:59' WHERE id = ?1",
                rusqlite::params![c2],
            )
            .unwrap();

            // El barrido masivo también limpia residuales con saldo <= 0,
            // incluso antes de la fecha de vencimiento y sin movimiento.
            let total = procesar_vencimientos(&conn, "sistema", "2026-01-10 10:00:00").unwrap();
            assert_eq!(total, 0);
            let cliente1 = obtener_cliente(&conn, c1).unwrap().unwrap();
            assert_eq!(cliente1.saldo_puntos, 0);
            assert_eq!(cliente1.vencen_en, None);
            let cliente2 = obtener_cliente(&conn, c2).unwrap().unwrap();
            assert_eq!(cliente2.saldo_puntos, -5);
            assert_eq!(cliente2.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, c1, TIPO_VENCIMIENTO), 0);
            assert_eq!(contar_movimientos(&conn, c2, TIPO_VENCIMIENTO), 0);

            // procesar_vencimiento_cliente puntual también limpia residual.
            conn.execute(
                "UPDATE vyg_clientes SET vencen_en = '2026-01-16 23:59:59' WHERE id = ?1",
                rusqlite::params![c1],
            )
            .unwrap();
            assert_eq!(
                procesar_vencimiento_cliente(&conn, c1, "sistema", "2026-01-10 10:00:00").unwrap(),
                0
            );
            assert_eq!(obtener_cliente(&conn, c1).unwrap().unwrap().vencen_en, None);

            // Compra que da 0 puntos con saldo 0: movimiento `suma` y sin fecha.
            let r_cero = sumar_puntos(
                &conn,
                c3,
                Some(1),
                0,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r_cero.saldo_final, 0);
            assert_eq!(r_cero.vencen_en, None);
            let cliente3 = obtener_cliente(&conn, c3).unwrap().unwrap();
            assert_eq!(cliente3.saldo_puntos, 0);
            assert_eq!(cliente3.vencen_en, None);

            // Compra que deja saldo negativo tampoco deja fecha.
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = -5, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![c3],
            )
            .unwrap();
            let r_neg = sumar_puntos(
                &conn,
                c3,
                Some(2),
                2,
                "Compra #2",
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap();
            assert_eq!(r_neg.saldo_final, -3);
            assert_eq!(r_neg.vencen_en, None);
            let cliente3 = obtener_cliente(&conn, c3).unwrap().unwrap();
            assert_eq!(cliente3.saldo_puntos, -3);
            assert_eq!(cliente3.vencen_en, None);
            let saldo_mov: i64 = conn
                .query_row(
                    "SELECT saldo_despues FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = 'suma'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(saldo_mov, -3);
        }
        drop(db);
        limpiar(&dir);
    }
}
