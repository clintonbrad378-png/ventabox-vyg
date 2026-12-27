//! Datos del panel del dueño y aviso de vencimiento del módulo «Vuelve y
//! gana».
//!
//! Funciones de lectura: reciben `&rusqlite::Connection` y no escriben en la
//! base. `construir_panel` agrupa la configuración, clientes inscritos y que
//! volvieron, clientes por vencer, pasivo en puntos (excluyendo saldos ya
//! vencidos), efectivo/transferencia desde la activación, pérdida estimada,
//! avisos pendientes y premios.
//!
//! Decisión «ventas válidas» del panel: ventas de `sales` con
//! `COALESCE(estado,'completada') = 'completada'`, que no sean a crédito
//! (`COALESCE(modo_pago,'efectivo') <> 'credito'`) y con
//! `created_at >= config.fecha_activacion` (si la fecha de activación está
//! vacía, no se suma ninguna venta). Los pagos mixtos se reparten con
//! `monto_efectivo`/`monto_transferencia`; si ambos son 0 se usa `total` según
//! el `modo_pago`, igual que `commands/history.rs::resumen_caja`. No hay
//! registro de retiros.

use std::collections::BTreeMap;

use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::Connection;
use serde::Serialize;

use super::canjes::{listar_premios, Premio};
use super::config::{obtener_config_modulo, ConfigModulo};
use super::operaciones_dueno::{listar_avisos_pendientes, AvisoRevision};
use super::puntos::{fecha_posterior_a, normalizar_fecha, DIAS_VIGENCIA};
use crate::util::r2;

pub(crate) const DIAS_AVISO_VENCIMIENTO: i64 = 3;
const META_CLIENTES: i64 = 20;
const FORMATO_FECHA: &str = "%Y-%m-%d %H:%M:%S";
const FORMATO_DIA: &str = "%Y-%m-%d";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ClientePorVencer {
    pub id: i64,
    pub telefono: String,
    pub nombre: String,
    pub saldo_puntos: i64,
    pub vencen_en: String,
    pub dias_restantes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct PanelVyg {
    pub config: ConfigModulo,
    pub clientes_inscritos: i64,
    pub meta_clientes: i64,
    pub clientes_que_volvieron: i64,
    pub clientes_por_vencer: Vec<ClientePorVencer>,
    pub puntos_sin_canjear: i64,
    pub maximo_a_deber: f64,
    pub efectivo: f64,
    pub transferencia: f64,
    pub porcentaje_perdida: f64,
    pub perdida_estimada: f64,
    pub avisos_pendientes: Vec<AvisoRevision>,
    pub premios: Vec<Premio>,
}

/// Clientes con saldo positivo cuyo vencimiento está a 0..=3 días de
/// calendario de `fecha`, sin estar vencidos todavía (`fecha <= vencen_en`
/// estricto: a las 23:59:59 del día de vencimiento aún aparece con 0 días).
/// Solo lectura: no procesa vencimientos ni modifica la base.
pub(crate) fn clientes_por_vencer(
    conn: &Connection,
    fecha: &str,
) -> Result<Vec<ClientePorVencer>, String> {
    let fecha = normalizar_fecha(fecha)?;
    let fecha_dt = NaiveDateTime::parse_from_str(&fecha, FORMATO_FECHA)
        .map_err(|_| "Fecha inválida (use YYYY-MM-DD HH:MM:SS)".to_string())?;

    let filas: Vec<(i64, String, String, i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, telefono, nombre, saldo_puntos, vencen_en
                 FROM vyg_clientes
                 WHERE saldo_puntos > 0 AND vencen_en IS NOT NULL
                 ORDER BY vencen_en ASC, id ASC",
            )
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut lista = Vec::new();
        for fila in filas {
            lista.push(fila.map_err(|e| e.to_string())?);
        }
        lista
    };

    let mut resultado = Vec::new();
    for (id, telefono, nombre, saldo_puntos, vencen_en) in filas {
        if fecha_posterior_a(&fecha, &vencen_en)? {
            continue;
        }
        let vence_dt = NaiveDateTime::parse_from_str(&vencen_en, FORMATO_FECHA).map_err(|_| {
            format!(
                "Fecha de vencimiento inválida en el cliente #{}: {}",
                id, vencen_en
            )
        })?;
        let dias_restantes = (vence_dt.date() - fecha_dt.date()).num_days();
        if (0..=DIAS_AVISO_VENCIMIENTO).contains(&dias_restantes) {
            resultado.push(ClientePorVencer {
                id,
                telefono,
                nombre,
                saldo_puntos,
                vencen_en,
                dias_restantes,
            });
        }
    }
    Ok(resultado)
}

/// Cuenta clientes que volvieron: al menos dos compras válidas (`suma` con
/// `venta_id` y sin `reversion` de esa misma venta) en días distintos, con una
/// pareja de compras consecutivas (por día) separada por 1..=15 días. Compras
/// el mismo día no cuentan; más de 15 días tampoco.
fn contar_clientes_que_volvieron(conn: &Connection) -> Result<i64, String> {
    let filas: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT m.cliente_id, substr(m.created_at, 1, 10) AS dia
                 FROM vyg_movimientos m
                 WHERE m.tipo = 'suma'
                   AND m.venta_id IS NOT NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM vyg_movimientos r
                       WHERE r.cliente_id = m.cliente_id
                         AND r.venta_id = m.venta_id
                         AND r.tipo = 'reversion'
                   )
                 ORDER BY m.cliente_id ASC, dia ASC",
            )
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        let mut lista = Vec::new();
        for fila in filas {
            lista.push(fila.map_err(|e| e.to_string())?);
        }
        lista
    };

    let mut dias_por_cliente: BTreeMap<i64, Vec<NaiveDate>> = BTreeMap::new();
    for (cliente_id, dia) in filas {
        let fecha = NaiveDate::parse_from_str(dia.trim(), FORMATO_DIA)
            .map_err(|_| format!("Fecha inválida en movimiento de puntos: {}", dia))?;
        let dias = dias_por_cliente.entry(cliente_id).or_default();
        if dias.last().copied() != Some(fecha) && !dias.contains(&fecha) {
            dias.push(fecha);
        }
    }

    let mut total = 0_i64;
    for dias in dias_por_cliente.values() {
        let volvio = dias.windows(2).any(|par| {
            let diferencia = (par[1] - par[0]).num_days();
            (1..=DIAS_VIGENCIA).contains(&diferencia)
        });
        if volvio {
            total += 1;
        }
    }
    Ok(total)
}

/// Reparte las ventas válidas desde la activación entre efectivo y
/// transferencia (crédito, no completadas y anteriores a la activación quedan
/// fuera). Redondea con `r2` al final, como `resumen_caja`.
fn totales_efectivo_transferencia(
    conn: &Connection,
    fecha_activacion: &str,
) -> Result<(f64, f64), String> {
    let fecha_activacion = fecha_activacion.trim();
    if fecha_activacion.is_empty() {
        return Ok((0.0, 0.0));
    }

    let filas: Vec<(f64, String, f64, f64)> = {
        let mut stmt = conn
            .prepare(
                "SELECT total, COALESCE(modo_pago, 'efectivo'),
                        COALESCE(monto_efectivo, 0), COALESCE(monto_transferencia, 0)
                 FROM sales
                 WHERE COALESCE(estado, 'completada') = 'completada'
                   AND COALESCE(modo_pago, 'efectivo') <> 'credito'
                   AND created_at >= ?1",
            )
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map(rusqlite::params![fecha_activacion], |row| {
                Ok((
                    row.get::<_, f64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, f64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        let mut lista = Vec::new();
        for fila in filas {
            lista.push(fila.map_err(|e| e.to_string())?);
        }
        lista
    };

    let mut total_efectivo = 0.0;
    let mut total_transferencia = 0.0;
    for (total, modo_pago, monto_efectivo, monto_transferencia) in filas {
        if monto_efectivo + monto_transferencia <= 0.005 {
            if modo_pago == "transferencia" {
                total_transferencia += total;
            } else {
                total_efectivo += total;
            }
        } else {
            total_efectivo += monto_efectivo;
            total_transferencia += monto_transferencia;
        }
    }
    Ok((r2(total_efectivo), r2(total_transferencia)))
}

/// Construye los datos del panel del dueño a la fecha indicada. Solo lectura.
pub(crate) fn construir_panel(conn: &Connection, fecha: &str) -> Result<PanelVyg, String> {
    let fecha = normalizar_fecha(fecha)?;
    let config = obtener_config_modulo(conn)?;

    let clientes_inscritos: i64 = conn
        .query_row("SELECT COUNT(*) FROM vyg_clientes", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    let clientes_que_volvieron = contar_clientes_que_volvieron(conn)?;
    let clientes_por_vencer = clientes_por_vencer(conn, &fecha)?;
    // Solo lectura: además de que `vyg_obtener_panel` barre los vencimientos
    // antes de construir el panel, aquí se excluyen los saldos vencidos por si
    // la función se invoca sin el barrido previo.
    let puntos_sin_canjear: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(saldo_puntos), 0)
             FROM vyg_clientes
             WHERE saldo_puntos > 0
               AND (vencen_en IS NULL OR vencen_en >= ?1)",
            rusqlite::params![fecha],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let maximo_a_deber = puntos_sin_canjear as f64;
    let (efectivo, transferencia) =
        totales_efectivo_transferencia(conn, &config.fecha_activacion)?;
    let porcentaje_perdida = config.porcentaje_perdida;
    let perdida_estimada = r2(transferencia * porcentaje_perdida / 100.0);
    let avisos_pendientes = listar_avisos_pendientes(conn)?;
    let premios = listar_premios(conn)?;

    Ok(PanelVyg {
        config,
        clientes_inscritos,
        meta_clientes: META_CLIENTES,
        clientes_que_volvieron,
        clientes_por_vencer,
        puntos_sin_canjear,
        maximo_a_deber,
        efectivo,
        transferencia,
        porcentaje_perdida,
        perdida_estimada,
        avisos_pendientes,
        premios,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::vuelve_y_gana::clientes::crear_cliente;
    use crate::vuelve_y_gana::config::{
        set_fecha_activacion, set_modulo_activo, set_porcentaje_perdida,
    };
    use crate::vuelve_y_gana::puntos::sumar_puntos;
    use crate::vuelve_y_gana::sesion::pruebas::{db_temporal, limpiar};
    use crate::vuelve_y_gana::ventas::revertir_puntos_venta;

    fn por_vencer(db: &Database, fecha: &str) -> Vec<ClientePorVencer> {
        let conn = db.conn.lock().unwrap();
        clientes_por_vencer(&conn, fecha).unwrap()
    }

    fn insertar_venta(
        conn: &Connection,
        total: f64,
        modo_pago: &str,
        monto_efectivo: f64,
        monto_transferencia: f64,
        estado: &str,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO sales
                (total, dependiente, modo_pago, monto_efectivo, monto_transferencia,
                 estado, cliente, created_at)
             VALUES (?1, '', ?2, ?3, ?4, ?5, '', ?6)",
            rusqlite::params![
                total,
                modo_pago,
                monto_efectivo,
                monto_transferencia,
                estado,
                created_at
            ],
        )
        .unwrap();
    }

    fn insertar_aviso(
        conn: &Connection,
        cliente_id: i64,
        estado: &str,
        descripcion: &str,
    ) -> i64 {
        conn.execute(
            "INSERT INTO vyg_avisos
                (cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                 premio_canjeado, saldo_actual, estado, usuario, resuelto_por,
                 resolucion, resuelto_en, created_at)
             VALUES (?1, 5, 'revision', ?2, 0, '', 0, ?3, 'cajero', '', '', NULL,
                     '2026-01-02 10:00:00')",
            rusqlite::params![cliente_id, descripcion, estado],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn aviso_vencimiento_respeta_limites_y_excluye_sin_saldo_o_sin_fecha() {
        let (db, dir) = db_temporal("panel_por_vencer");
        let cliente_principal = {
            let conn = db.conn.lock().unwrap();
            let cliente_id =
                crear_cliente(&conn, "555-5001", "Ana", "2025-12-31 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                10,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            cliente_id
        };

        // Compra 1/1/2026 10:00 -> vence 16/1/2026 23:59:59.
        assert!(por_vencer(&db, "2026-01-12 23:59:59").is_empty());
        let el_13 = por_vencer(&db, "2026-01-13 00:00:00");
        assert_eq!(el_13.len(), 1);
        assert_eq!(
            el_13[0],
            ClientePorVencer {
                id: cliente_principal,
                telefono: "555-5001".to_string(),
                nombre: "Ana".to_string(),
                saldo_puntos: 10,
                vencen_en: "2026-01-16 23:59:59".to_string(),
                dias_restantes: 3,
            }
        );

        let el_15 = por_vencer(&db, "2026-01-15 10:00:00");
        assert_eq!(el_15.len(), 1);
        assert_eq!(el_15[0].dias_restantes, 1);

        let el_16 = por_vencer(&db, "2026-01-16 23:59:59");
        assert_eq!(el_16.len(), 1);
        assert_eq!(el_16[0].dias_restantes, 0);

        assert!(por_vencer(&db, "2026-01-17 00:00:00").is_empty());

        // Excluye saldo 0 (aunque tenga vencen_en) y saldo > 0 sin vencen_en.
        {
            let conn = db.conn.lock().unwrap();
            let sin_saldo =
                crear_cliente(&conn, "555-5002", "Sin Saldo", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 0, vencen_en = '2026-01-15 23:59:59'
                 WHERE id = ?1",
                rusqlite::params![sin_saldo],
            )
            .unwrap();
            let sin_fecha =
                crear_cliente(&conn, "555-5003", "Sin Fecha", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 25, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![sin_fecha],
            )
            .unwrap();
        }
        let el_15 = por_vencer(&db, "2026-01-15 10:00:00");
        assert_eq!(el_15.len(), 1);
        assert_eq!(el_15[0].id, cliente_principal);

        // Orden por vencen_en (y luego id): un cliente que vence antes va primero.
        let cliente_antes = {
            let conn = db.conn.lock().unwrap();
            let cliente_id =
                crear_cliente(&conn, "555-5004", "Beto", "2025-12-29 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                cliente_id,
                Some(2),
                5,
                "Compra #2",
                "cajero",
                "2025-12-30 10:00:00",
            )
            .unwrap();
            cliente_id
        };
        let el_13 = por_vencer(&db, "2026-01-13 00:00:00");
        let ids: Vec<i64> = el_13.iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![cliente_antes, cliente_principal]);
        let dias: Vec<i64> = el_13.iter().map(|c| c.dias_restantes).collect();
        assert_eq!(dias, vec![1, 3]);

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn construir_panel_agrega_clientes_dinero_y_perdida() {
        let (db, dir) = db_temporal("panel_agregados");
        {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            set_fecha_activacion(&conn, "2026-01-10 00:00:00").unwrap();
            set_porcentaje_perdida(&conn, 30.0).unwrap();

            // A: dos compras en días distintos a 4 días -> volvió.
            let a = crear_cliente(&conn, "555-6001", "Ana", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                a,
                Some(101),
                100,
                "Compra #101",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                a,
                Some(102),
                50,
                "Compra #102",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap();

            // B: dos compras el mismo día -> no volvió.
            let b = crear_cliente(&conn, "555-6002", "Beto", "2026-01-02 08:00:00").unwrap();
            sumar_puntos(
                &conn,
                b,
                Some(103),
                20,
                "Compra #103",
                "cajero",
                "2026-01-02 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                b,
                Some(104),
                20,
                "Compra #104",
                "cajero",
                "2026-01-02 18:00:00",
            )
            .unwrap();

            // C: compras a 19 días -> no volvió (los 10 de enero vencen antes).
            let c = crear_cliente(&conn, "555-6003", "Carla", "2026-01-01 07:00:00").unwrap();
            sumar_puntos(
                &conn,
                c,
                Some(105),
                10,
                "Compra #105",
                "cajero",
                "2026-01-01 08:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                c,
                Some(106),
                10,
                "Compra #106",
                "cajero",
                "2026-01-20 08:00:00",
            )
            .unwrap();

            // D: la segunda venta se revierte -> solo queda una compra válida.
            let d = crear_cliente(&conn, "555-6004", "Dani", "2026-01-03 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                d,
                Some(107),
                30,
                "Compra #107",
                "cajero",
                "2026-01-03 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                d,
                Some(108),
                30,
                "Compra #108",
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap();
            let reversion = revertir_puntos_venta(&conn, 108, "cajero", "2026-01-04 11:00:00")
                .unwrap()
                .expect("la venta 108 tenía suma");
            assert_eq!(reversion.saldo_final, 30);

            // E: saldo negativo (deuda) que no debe reducir el pasivo.
            let e = crear_cliente(&conn, "555-6005", "Eva", "2026-01-05 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = -25, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![e],
            )
            .unwrap();

            // Ventas para efectivo/transferencia (activación 2026-01-10 00:00:00).
            insertar_venta(
                &conn,
                100.0,
                "efectivo",
                100.0,
                0.0,
                "completada",
                "2026-01-10 08:00:00",
            );
            insertar_venta(
                &conn,
                200.0,
                "mixto",
                50.0,
                150.0,
                "completada",
                "2026-01-11 09:00:00",
            );
            // Fallback por modo_pago cuando ambos montos son 0.
            insertar_venta(
                &conn,
                80.0,
                "transferencia",
                0.0,
                0.0,
                "completada",
                "2026-01-12 09:00:00",
            );
            insertar_venta(
                &conn,
                60.0,
                "efectivo",
                0.0,
                0.0,
                "completada",
                "2026-01-12 10:00:00",
            );
            // Excluidas: crédito, no completada y anterior a la activación.
            insertar_venta(
                &conn,
                500.0,
                "credito",
                0.0,
                0.0,
                "completada",
                "2026-01-13 09:00:00",
            );
            insertar_venta(
                &conn,
                400.0,
                "efectivo",
                400.0,
                0.0,
                "pendiente",
                "2026-01-13 10:00:00",
            );
            insertar_venta(
                &conn,
                300.0,
                "efectivo",
                300.0,
                0.0,
                "completada",
                "2026-01-09 23:59:59",
            );

            let panel = construir_panel(&conn, "2026-01-14 09:00:00").unwrap();
            assert!(panel.config.activo);
            assert_eq!(panel.config.nombre, "Vuelve y gana");
            assert_eq!(panel.config.fecha_activacion, "2026-01-10 00:00:00");
            assert_eq!(panel.config.porcentaje_perdida, 30.0);
            assert_eq!(panel.clientes_inscritos, 5);
            assert_eq!(panel.meta_clientes, 20);
            assert_eq!(panel.clientes_que_volvieron, 1);
            // Saldos positivos: A 150 + B 40 + C 10 + D 30 = 230; E -25 se ignora.
            assert_eq!(panel.puntos_sin_canjear, 230);
            assert_eq!(panel.maximo_a_deber, 230.0);
            assert_eq!(panel.efectivo, 210.0);
            assert_eq!(panel.transferencia, 230.0);
            assert_eq!(panel.porcentaje_perdida, 30.0);
            assert_eq!(panel.perdida_estimada, 69.0);

            // Sin fecha de activación no se suman ventas.
            set_fecha_activacion(&conn, "").unwrap();
            let sin_activacion = construir_panel(&conn, "2026-01-14 09:00:00").unwrap();
            assert_eq!(sin_activacion.efectivo, 0.0);
            assert_eq!(sin_activacion.transferencia, 0.0);
            assert_eq!(sin_activacion.perdida_estimada, 0.0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn clientes_que_volvieron_borde_15_dias_y_primera_compra_revertida() {
        let (db, dir) = db_temporal("panel_volvieron_borde");
        {
            let conn = db.conn.lock().unwrap();

            // Exactamente 15 días de diferencia: cuenta como que volvió.
            let exacto =
                crear_cliente(&conn, "555-6101", "Exacto", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                exacto,
                Some(201),
                10,
                "Compra #201",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                exacto,
                Some(202),
                10,
                "Compra #202",
                "cajero",
                "2026-01-16 09:00:00",
            )
            .unwrap();

            // 16 días de diferencia: no cuenta.
            let dieciseis =
                crear_cliente(&conn, "555-6102", "Dieciséis", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                dieciseis,
                Some(203),
                10,
                "Compra #203",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                dieciseis,
                Some(204),
                10,
                "Compra #204",
                "cajero",
                "2026-01-17 09:00:00",
            )
            .unwrap();

            // Primera compra revertida: no cuenta como compra válida.
            let revertida =
                crear_cliente(&conn, "555-6103", "Revertida", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                revertida,
                Some(205),
                10,
                "Compra #205",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            let reversion = revertir_puntos_venta(&conn, 205, "cajero", "2026-01-02 09:00:00")
                .unwrap()
                .expect("la venta 205 tenía suma");
            assert_eq!(reversion.saldo_final, 0);
            sumar_puntos(
                &conn,
                revertida,
                Some(206),
                10,
                "Compra #206",
                "cajero",
                "2026-01-03 09:00:00",
            )
            .unwrap();

            assert_eq!(
                contar_clientes_que_volvieron(&conn).unwrap(),
                1,
                "solo el cliente con compras separadas exactamente 15 días vuelve"
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn panel_excluye_puntos_vencidos_y_el_barrido_normaliza_la_base() {
        use crate::vuelve_y_gana::clientes::obtener_cliente;
        use crate::vuelve_y_gana::puntos::procesar_vencimientos;

        let (db, dir) = db_temporal("panel_vencidos");
        {
            let conn = db.conn.lock().unwrap();
            let vencido =
                crear_cliente(&conn, "555-6201", "Vencido", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                vencido,
                Some(1),
                100,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();

            // Lectura del panel sin barrido: excluye el saldo vencido y no toca la base.
            let panel = construir_panel(&conn, "2026-01-17 00:00:00").unwrap();
            assert_eq!(panel.puntos_sin_canjear, 0);
            assert_eq!(panel.maximo_a_deber, 0.0);
            assert!(panel.clientes_por_vencer.is_empty());
            let cli = obtener_cliente(&conn, vencido).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 100, "construir_panel es solo lectura");
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Tras el barrido, la base queda normalizada y el panel sigue en 0.
            let total = procesar_vencimientos(&conn, "sistema", "2026-01-17 00:00:00").unwrap();
            assert_eq!(total, 100);
            let panel = construir_panel(&conn, "2026-01-17 00:00:00").unwrap();
            assert_eq!(panel.puntos_sin_canjear, 0);
            assert_eq!(panel.maximo_a_deber, 0.0);
            assert!(panel.clientes_por_vencer.is_empty());

            let cli = obtener_cliente(&conn, vencido).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let (puntos, saldo_despues, usuario, created_at): (i64, i64, String, String) = conn
                .query_row(
                    "SELECT puntos, saldo_despues, usuario, created_at
                     FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![vencido],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(puntos, -100);
            assert_eq!(saldo_despues, 0);
            assert_eq!(usuario, "sistema");
            assert_eq!(created_at, "2026-01-17 00:00:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn construir_panel_incluye_avisos_premios_y_por_vencer() {
        let (db, dir) = db_temporal("panel_avisos_premios");
        {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            set_fecha_activacion(&conn, "2026-01-01 00:00:00").unwrap();

            // V1: compra 1/1/2026 10:00 -> vence 16/1/2026 23:59:59.
            let v1 = crear_cliente(&conn, "555-7001", "Vera", "2025-12-31 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                v1,
                Some(1),
                10,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();

            // V2: compra 30/12/2025 10:00 -> vence 14/1/2026 23:59:59.
            let v2 = crear_cliente(&conn, "555-7002", "Vicente", "2025-12-29 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                v2,
                Some(2),
                20,
                "Compra #2",
                "cajero",
                "2025-12-30 10:00:00",
            )
            .unwrap();

            // V3: saldo 0 con vencen_en; V4: saldo positivo sin vencen_en.
            let v3 = crear_cliente(&conn, "555-7003", "Sin Saldo", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 0, vencen_en = '2026-01-15 23:59:59'
                 WHERE id = ?1",
                rusqlite::params![v3],
            )
            .unwrap();
            let v4 = crear_cliente(&conn, "555-7004", "Sin Fecha", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 10, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![v4],
            )
            .unwrap();

            let aviso_pendiente =
                insertar_aviso(&conn, v1, "pendiente", "Pendiente de revisar");
            let _aviso_resuelto = insertar_aviso(&conn, v2, "resuelto", "Ya resuelto");

            let panel = construir_panel(&conn, "2026-01-14 09:00:00").unwrap();

            assert!(panel.config.activo);
            assert_eq!(panel.config.fecha_activacion, "2026-01-01 00:00:00");
            assert_eq!(panel.config.porcentaje_perdida, 25.0);
            assert_eq!(panel.clientes_inscritos, 4);
            assert_eq!(panel.meta_clientes, 20);
            assert_eq!(panel.clientes_que_volvieron, 0);
            assert_eq!(panel.puntos_sin_canjear, 40);
            assert_eq!(panel.maximo_a_deber, 40.0);
            assert_eq!(panel.efectivo, 0.0);
            assert_eq!(panel.transferencia, 0.0);
            assert_eq!(panel.porcentaje_perdida, 25.0);
            assert_eq!(panel.perdida_estimada, 0.0);

            assert_eq!(
                panel.clientes_por_vencer,
                vec![
                    ClientePorVencer {
                        id: v2,
                        telefono: "555-7002".to_string(),
                        nombre: "Vicente".to_string(),
                        saldo_puntos: 20,
                        vencen_en: "2026-01-14 23:59:59".to_string(),
                        dias_restantes: 0,
                    },
                    ClientePorVencer {
                        id: v1,
                        telefono: "555-7001".to_string(),
                        nombre: "Vera".to_string(),
                        saldo_puntos: 10,
                        vencen_en: "2026-01-16 23:59:59".to_string(),
                        dias_restantes: 2,
                    },
                ]
            );

            let pendientes = listar_avisos_pendientes(&conn).unwrap();
            assert_eq!(pendientes.len(), 1);
            assert_eq!(pendientes[0].id, aviso_pendiente);
            assert_eq!(pendientes[0].estado, "pendiente");
            assert_eq!(panel.avisos_pendientes, pendientes);

            let premios = listar_premios(&conn).unwrap();
            assert_eq!(panel.premios, premios);
            assert_eq!(
                panel.premios.iter().map(|p| p.puntos).collect::<Vec<_>>(),
                vec![100, 250, 500]
            );
            assert_eq!(
                panel.premios.iter().map(|p| p.activo).collect::<Vec<_>>(),
                vec![true, false, false]
            );
        }
        drop(db);
        limpiar(&dir);
    }
}
