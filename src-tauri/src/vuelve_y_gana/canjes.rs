//! Premios y canje de puntos del módulo «Vuelve y gana».
//!
//! Las funciones de datos reciben `&rusqlite::Connection` y NO abren
//! transacciones propias: el llamador (comando Tauri) garantiza la atomicidad
//! del canje con `Database::with_transaction`. No se deben anidar
//! transacciones dentro de estas funciones.
//!
//! Reglas del canje:
//! - Solo con el módulo activo y desde 100 puntos.
//! - Se bloquea si el cliente tiene un aviso pendiente de revisión.
//! - Los puntos vencidos (`fecha > vencen_en` estricto) no se pueden canjear.
//! - El premio debe existir, estar activo, tener al menos 100 puntos y no
//!   superar el saldo del cliente.
//! - El canje no reinicia el plazo de vencimiento: si queda saldo positivo se
//!   conserva el `vencen_en` existente; si el saldo queda `<= 0` se deja NULL.
//! - `solicitud_id` es obligatoria y única: impide procesar dos veces el mismo
//!   canje (además de la transacción externa).

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use super::clientes::obtener_cliente;
use super::config::modulo_activo;
use super::permisos::requerir_miniseccion;
use super::puntos::{
    fecha_posterior_a, normalizar_fecha, procesar_vencimiento_cliente, TIPO_CANJE,
};
use super::sesion::DuenoSesion;

const PUNTOS_MINIMOS_CANJE: i64 = 100;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Premio {
    pub id: i64,
    pub nombre: String,
    pub puntos: i64,
    pub costo_maximo: f64,
    pub activo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ResultadoCanje {
    pub cliente_id: i64,
    pub premio_id: i64,
    pub premio_nombre: String,
    pub puntos_canjeados: i64,
    pub saldo_final: i64,
    pub vencen_en: Option<String>,
    pub solicitud_id: String,
    pub movimiento_id: i64,
}

fn premio_desde_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Premio> {
    Ok(Premio {
        id: row.get(0)?,
        nombre: row.get(1)?,
        puntos: row.get(2)?,
        costo_maximo: row.get(3)?,
        activo: row.get::<_, i64>(4)? != 0,
    })
}

/// Lista los premios ordenados por puntos (desempate por id).
pub(crate) fn listar_premios(conn: &Connection) -> Result<Vec<Premio>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, nombre, puntos, costo_maximo, activo
             FROM vyg_premios
             ORDER BY puntos ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], premio_desde_row)
        .map_err(|e| e.to_string())?;
    let mut premios = Vec::new();
    for fila in filas {
        premios.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(premios)
}

fn obtener_premio(conn: &Connection, premio_id: i64) -> Result<Premio, String> {
    conn.query_row(
        "SELECT id, nombre, puntos, costo_maximo, activo
         FROM vyg_premios WHERE id = ?1",
        rusqlite::params![premio_id],
        premio_desde_row,
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "Premio no encontrado".to_string())
}

/// Activa o desactiva un premio (requiere sesión de Vuelve y gana con
/// minisección `panel`). No se puede activar un premio con menos de 100 puntos
/// porque el canje es desde 100 puntos.
pub(crate) fn activar_premio(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
    premio_id: i64,
    activo: bool,
) -> Result<Premio, String> {
    requerir_miniseccion(conn, sesion, "panel")?;
    let premio = obtener_premio(conn, premio_id)?;
    if activo && premio.puntos < PUNTOS_MINIMOS_CANJE {
        return Err(format!(
            "No se puede activar el premio «{}»: el canje es desde {} puntos",
            premio.nombre, PUNTOS_MINIMOS_CANJE
        ));
    }
    conn.execute(
        "UPDATE vyg_premios SET activo = ?1 WHERE id = ?2",
        rusqlite::params![if activo { 1_i64 } else { 0_i64 }, premio_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(Premio { activo, ..premio })
}

/// Canjea un premio para un cliente.
///
/// No abre transacción propia: debe llamarse dentro de
/// `Database::with_transaction` para que todas las escrituras (movimiento,
/// saldo del cliente y solicitud) sean atómicas. Procesa el vencimiento del
/// cliente antes de validar el saldo (si el llamador revierte la transacción
/// al fallar, ese vencimiento se revierte también; el comando `vyg_canjear`
/// normaliza el vencimiento en una transacción previa para conservarlo). Si
/// falla el registro de la solicitud por clave duplicada, devuelve error para
/// que la transacción externa haga rollback.
pub(crate) fn canjear_premio(
    conn: &Connection,
    cliente_id: i64,
    premio_id: i64,
    solicitud_id: &str,
    usuario: &str,
    fecha: &str,
) -> Result<ResultadoCanje, String> {
    // Exige módulo activo.
    if !modulo_activo(conn)? {
        return Err("El módulo «Vuelve y gana» está desactivado".to_string());
    }

    let fecha = normalizar_fecha(fecha)?;
    let solicitud_id = solicitud_id.trim();
    if solicitud_id.is_empty() {
        return Err("La solicitud de canje es obligatoria".to_string());
    }

    // Idempotencia: una solicitud ya procesada no se vuelve a canjear.
    let solicitudes_previas: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM vyg_canje_solicitudes WHERE solicitud_id = ?1",
            rusqlite::params![solicitud_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if solicitudes_previas > 0 {
        return Err("Esta solicitud de canje ya fue procesada".to_string());
    }

    // Normaliza el usuario antes de procesar el vencimiento para que el
    // movimiento `vencimiento` quede con el mismo usuario que el canje.
    let usuario = usuario.trim();
    let usuario = if usuario.is_empty() {
        "sistema"
    } else {
        usuario
    };

    // Los puntos vencidos se eliminan antes de validar el saldo. Cuando esta
    // función se llama dentro de la transacción del comando y el canje falla,
    // la transacción externa revierte; por eso `vyg_canjear` normaliza el
    // vencimiento en una transacción previa. En llamadas directas sin
    // transacción el vencimiento queda persistido igualmente.
    let puntos_vencidos = procesar_vencimiento_cliente(conn, cliente_id, usuario, &fecha)?;

    let cliente = obtener_cliente(conn, cliente_id)?
        .ok_or_else(|| "Cliente no encontrado".to_string())?;

    // Un aviso pendiente de revisión bloquea nuevos canjes del cliente.
    let avisos_pendientes: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM vyg_avisos
             WHERE cliente_id = ?1 AND estado = 'pendiente'",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if avisos_pendientes > 0 {
        return Err(
            "El cliente tiene un aviso pendiente de revisión; no se puede canjear hasta que el dueño lo resuelva"
                .to_string(),
        );
    }

    if puntos_vencidos > 0 {
        return Err("Los puntos del cliente están vencidos".to_string());
    }

    // Puntos vencidos: `fecha > vencen_en` estricto (a las 23:59:59 del día 15
    // aún valen). Un saldo positivo sin fecha de vencimiento es un estado
    // inválido que el dueño debe corregir. Tras la normalización previa este
    // caso solo se da en datos inconsistentes.
    if cliente.saldo_puntos > 0 {
        match cliente.vencen_en.as_deref() {
            Some(vencen_en) => {
                if fecha_posterior_a(&fecha, vencen_en)? {
                    return Err("Los puntos del cliente están vencidos".to_string());
                }
            }
            None => {
                return Err(
                    "El cliente tiene puntos sin fecha de vencimiento (estado inválido); el dueño debe corregirlo"
                        .to_string(),
                );
            }
        }
    }

    // Canje desde 100 puntos, aunque exista un premio más barato.
    if cliente.saldo_puntos < PUNTOS_MINIMOS_CANJE {
        return Err(format!(
            "Se requieren al menos {} puntos para canjear (el cliente tiene {})",
            PUNTOS_MINIMOS_CANJE, cliente.saldo_puntos
        ));
    }

    let premio = obtener_premio(conn, premio_id)?;
    if !premio.activo {
        return Err(format!("El premio «{}» no está activo", premio.nombre));
    }
    if premio.puntos < PUNTOS_MINIMOS_CANJE {
        return Err(format!(
            "El premio «{}» no se puede canjear: el canje es desde {} puntos",
            premio.nombre, PUNTOS_MINIMOS_CANJE
        ));
    }
    if premio.puntos > cliente.saldo_puntos {
        return Err(format!(
            "Saldo insuficiente para canjear «{}»: se requieren {} puntos y el cliente tiene {}",
            premio.nombre, premio.puntos, cliente.saldo_puntos
        ));
    }

    let saldo_final = cliente.saldo_puntos - premio.puntos;

    conn.execute(
        "INSERT INTO vyg_movimientos
            (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
         VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            cliente_id,
            TIPO_CANJE,
            -premio.puntos,
            saldo_final,
            premio.nombre,
            usuario,
            fecha
        ],
    )
    .map_err(|e| e.to_string())?;
    let movimiento_id = conn.last_insert_rowid();

    // El canje no reinicia el plazo: conserva el vencimiento existente si
    // queda saldo positivo; si el saldo queda <= 0, deja vencen_en = NULL.
    let vencen_en = if saldo_final > 0 {
        cliente.vencen_en.clone()
    } else {
        None
    };
    conn.execute(
        "UPDATE vyg_clientes
         SET saldo_puntos = ?1, vencen_en = ?2, updated_at = ?3
         WHERE id = ?4",
        rusqlite::params![saldo_final, vencen_en.as_deref(), fecha, cliente_id],
    )
    .map_err(|e| e.to_string())?;

    match conn.execute(
        "INSERT INTO vyg_canje_solicitudes
            (solicitud_id, cliente_id, movimiento_id, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![solicitud_id, cliente_id, movimiento_id, fecha],
    ) {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            return Err("Esta solicitud de canje ya fue procesada".to_string());
        }
        Err(e) => return Err(e.to_string()),
    }

    Ok(ResultadoCanje {
        cliente_id,
        premio_id,
        premio_nombre: premio.nombre,
        puntos_canjeados: premio.puntos,
        saldo_final,
        vencen_en,
        solicitud_id: solicitud_id.to_string(),
        movimiento_id,
    })
}


#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MermaCanje {
    pub producto_id: i64,
    pub cantidad: f64,
    pub tipo_origen: String,
    pub justificacion: String,
}

/// Canjea un premio y registra la merma asociada en la misma operación.
///
/// No abre transacción propia: el llamador debe envolverla en
/// `Database::with_transaction` para que el canje, el descuento de stock, la
/// merma y el movimiento sean atómicos. Valida la merma y el stock antes de
/// cualquier escritura y captura el inicio del día (`stock_snapshots`) antes
/// de mover stock de tienda. El costo de la merma se toma de
/// `products.precio_unitario`, igual que `commands::waste::registrar_merma`.
pub(crate) fn canjear_premio_con_merma(
    conn: &Connection,
    cliente_id: i64,
    premio_id: i64,
    solicitud_id: &str,
    usuario: &str,
    fecha: &str,
    merma: &MermaCanje,
) -> Result<ResultadoCanje, String> {
    let justificacion = merma.justificacion.trim();
    if justificacion.is_empty() {
        return Err("La justificación de la merma es obligatoria".to_string());
    }
    if merma.tipo_origen != "general" && merma.tipo_origen != "tienda" {
        return Err("El origen debe ser 'general' o 'tienda'".to_string());
    }
    let cantidad = crate::util::r2(merma.cantidad);
    if !cantidad.is_finite() || cantidad <= 0.0 {
        return Err("La cantidad de merma debe ser mayor a 0".to_string());
    }

    let fecha = normalizar_fecha(fecha)?;

    // Lecturas y validaciones previas a cualquier escritura.
    let (nombre, precio_costo, um): (String, f64, String) = conn
        .query_row(
            "SELECT nombre, precio_unitario, unidad_medida
             FROM products WHERE id = ?1 AND activo = 1",
            rusqlite::params![merma.producto_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|_| "Producto no encontrado o inactivo".to_string())?;

    if merma.tipo_origen == "general" {
        let cant_gral: f64 = conn
            .query_row(
                "SELECT cantidad_general FROM products WHERE id = ?1",
                rusqlite::params![merma.producto_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if cant_gral < cantidad {
            return Err(format!(
                "Stock insuficiente en inventario general de '{}': disponible {} {}",
                nombre, cant_gral, um
            ));
        }
    } else {
        let cant_tienda: f64 = conn
            .query_row(
                "SELECT COALESCE(cantidad, 0) FROM store_inventory WHERE product_id = ?1",
                rusqlite::params![merma.producto_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .unwrap_or(0.0);
        if cant_tienda < cantidad {
            return Err(format!(
                "Stock insuficiente en tienda de '{}': disponible {} {}",
                nombre, cant_tienda, um
            ));
        }
    }

    // Captura el stock de tienda al inicio del día antes de descontar. En el
    // llamador normal todo va en la misma transacción, así que un fallo
    // posterior revierte también este snapshot.
    crate::commands::history::capturar_inicio_dia(conn)?;

    let resultado = canjear_premio(conn, cliente_id, premio_id, solicitud_id, usuario, &fecha)?;

    let now = fecha.clone();

    if merma.tipo_origen == "general" {
        conn.execute(
            "UPDATE products SET cantidad_general = cantidad_general - ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![cantidad, now, merma.producto_id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id = ?3",
            rusqlite::params![cantidad, now, merma.producto_id],
        )
        .map_err(|e| e.to_string())?;
    }

    conn.execute(
        "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            merma.producto_id,
            cantidad,
            precio_costo,
            justificacion,
            merma.tipo_origen,
            1,
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    let waste_id = conn.last_insert_rowid();

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at)
         VALUES ('waste', ?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            format!(
                "Merma: {} {} de '{}' con destino '{}' (costo: ${:.2})",
                cantidad, um, nombre, justificacion, precio_costo
            ),
            merma.producto_id,
            cantidad,
            um,
            waste_id,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(resultado)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::vuelve_y_gana::clientes::crear_cliente;
    use crate::vuelve_y_gana::config::set_modulo_activo;
    use crate::vuelve_y_gana::operaciones_dueno::resolver_aviso;
    use crate::vuelve_y_gana::puntos::sumar_puntos;
    use crate::vuelve_y_gana::sesion::pruebas::{
        crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar,
    };
    use crate::vuelve_y_gana::sesion::DuenoSesion;
    use std::path::PathBuf;

    fn activar_modulo(conn: &Connection) {
        set_modulo_activo(conn, true).unwrap();
    }

    fn cliente_con_puntos(
        conn: &Connection,
        telefono: &str,
        puntos: i64,
        venta_id: i64,
    ) -> i64 {
        let id = crear_cliente(conn, telefono, "Cliente Prueba", "2026-01-01 09:00:00").unwrap();
        sumar_puntos(
            conn,
            id,
            Some(venta_id),
            puntos,
            &format!("Compra #{}", venta_id),
            "cajero",
            "2026-01-01 10:00:00",
        )
        .unwrap();
        id
    }

    fn premio_id_por_puntos(conn: &Connection, puntos: i64) -> i64 {
        conn.query_row(
            "SELECT id FROM vyg_premios WHERE puntos = ?1",
            rusqlite::params![puntos],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn contar_canje(conn: &Connection, cliente_id: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_movimientos
             WHERE cliente_id = ?1 AND tipo = 'canje'",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn contar_solicitudes(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM vyg_canje_solicitudes", [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    #[test]
    fn canje_exitoso_descuenta_conserva_vencimiento_y_registra_todo() {
        let (db, dir): (Database, PathBuf) = db_temporal("canje_exitoso");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);

            // Canje parcial: conserva el vencimiento existente.
            let cliente_parcial =
                cliente_con_puntos(&conn, "555-3001", 250, 1);
            let res = canjear_premio(
                &conn,
                cliente_parcial,
                premio_id,
                "  sol-1  ",
                "  Cajera Ana  ",
                "2026-01-05 11:00:00",
            )
            .unwrap();
            assert_eq!(res.cliente_id, cliente_parcial);
            assert_eq!(res.premio_id, premio_id);
            assert_eq!(res.premio_nombre, "Premio 100");
            assert_eq!(res.puntos_canjeados, 100);
            assert_eq!(res.saldo_final, 150);
            assert_eq!(res.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(res.solicitud_id, "sol-1");
            assert!(res.movimiento_id > 0);

            let cli = obtener_cliente(&conn, cliente_parcial).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 150);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            let mov: (i64, Option<i64>, String, i64, i64, String, String, String) = conn
                .query_row(
                    "SELECT id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at
                     FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![res.movimiento_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(mov.0, res.movimiento_id);
            assert_eq!(mov.1, None);
            assert_eq!(mov.2, "canje");
            assert_eq!(mov.3, -100);
            assert_eq!(mov.4, 150);
            assert_eq!(mov.5, "Premio 100");
            assert_eq!(mov.6, "Cajera Ana");
            assert_eq!(mov.7, "2026-01-05 11:00:00");

            let sol: (i64, i64, String) = conn
                .query_row(
                    "SELECT cliente_id, movimiento_id, created_at
                     FROM vyg_canje_solicitudes WHERE solicitud_id = 'sol-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(sol.0, cliente_parcial);
            assert_eq!(sol.1, res.movimiento_id);
            assert_eq!(sol.2, "2026-01-05 11:00:00");

            // Canje total: saldo 0 y vencen_en NULL; usuario vacío -> sistema.
            let cliente_total = cliente_con_puntos(&conn, "555-3002", 100, 2);
            let res2 = canjear_premio(
                &conn,
                cliente_total,
                premio_id,
                "sol-2",
                "",
                "2026-01-05 12:00:00",
            )
            .unwrap();
            assert_eq!(res2.saldo_final, 0);
            assert_eq!(res2.vencen_en, None);
            let cli2 = obtener_cliente(&conn, cliente_total).unwrap().unwrap();
            assert_eq!(cli2.saldo_puntos, 0);
            assert_eq!(cli2.vencen_en, None);
            let usuario: String = conn
                .query_row(
                    "SELECT usuario FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![res2.movimiento_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(usuario, "sistema");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn no_canjea_con_menos_de_100_puntos() {
        let (db, dir) = db_temporal("canje_menos_100");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = cliente_con_puntos(&conn, "555-3011", 50, 1);
            let premio_id = premio_id_por_puntos(&conn, 100);

            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-pocos",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("al menos 100 puntos"), "error: {error}");
            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 50);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn no_canjea_saldo_insuficiente_para_premio_250_activo() {
        let (db, dir) = db_temporal("canje_saldo_insuficiente");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let dueno = crear_gerente_con_sesion(&conn, "Dueño");
            let premio_250 = premio_id_por_puntos(&conn, 250);
            let activado = activar_premio(&conn, Some(&dueno), premio_250, true).unwrap();
            assert!(activado.activo);

            let cliente_id = cliente_con_puntos(&conn, "555-3021", 100, 1);
            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_250,
                "sol-insuficiente",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("Saldo insuficiente"), "error: {error}");
            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 100);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn no_canjea_puntos_vencidos_y_respeta_fin_del_dia_15() {
        let (db, dir) = db_temporal("canje_vencidos");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);

            // Compra 1/1/2026 10:00 -> vence 16/1/2026 23:59:59.
            let cliente_vencido = cliente_con_puntos(&conn, "555-3031", 100, 1);
            let error = canjear_premio(
                &conn,
                cliente_vencido,
                premio_id,
                "sol-vencido",
                "cajero",
                "2026-01-17 00:00:00",
            )
            .unwrap_err();
            assert_eq!(error, "Los puntos del cliente están vencidos");
            assert_eq!(contar_canje(&conn, cliente_vencido), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            // El rechazo no deja el saldo vencido en 100: se persiste el
            // vencimiento (saldo 0, vencen_en NULL y movimiento vencimiento).
            let cli = obtener_cliente(&conn, cliente_vencido).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let (puntos, saldo_despues, usuario, created_at): (i64, i64, String, String) = conn
                .query_row(
                    "SELECT puntos, saldo_despues, usuario, created_at
                     FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![cliente_vencido],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(puntos, -100);
            assert_eq!(saldo_despues, 0);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-17 00:00:00");

            // A las 23:59:59 del día 15 aún se puede canjear.
            let cliente_limite = cliente_con_puntos(&conn, "555-3032", 100, 2);
            let res = canjear_premio(
                &conn,
                cliente_limite,
                premio_id,
                "sol-limite",
                "cajero",
                "2026-01-16 23:59:59",
            )
            .unwrap();
            assert_eq!(res.saldo_final, 0);
            assert_eq!(res.vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn bloqueo_por_aviso_pendiente_y_desbloqueo_tras_resolver() {
        let (db, dir) = db_temporal("canje_aviso_pendiente");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let dueno = crear_gerente_con_sesion(&conn, "Dueña");
            let cliente_id = cliente_con_puntos(&conn, "555-3041", 100, 1);
            let premio_id = premio_id_por_puntos(&conn, 100);

            conn.execute(
                "INSERT INTO vyg_avisos
                    (cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                     premio_canjeado, saldo_actual, estado, usuario, created_at)
                 VALUES (?1, 10, 'revision', 'Aviso de prueba', 50, 'Premio 100', 100,
                         'pendiente', 'cajero', '2026-01-03 10:00:00')",
                rusqlite::params![cliente_id],
            )
            .unwrap();
            let aviso_id = conn.last_insert_rowid();

            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-bloqueada",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("aviso pendiente"), "error: {error}");
            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 100);

            let resuelto = resolver_aviso(
                &conn,
                Some(&dueno),
                aviso_id,
                "Se revisó el caso con el cliente",
                "2026-01-05 10:05:00",
            )
            .unwrap();
            assert_eq!(resuelto.estado, "resuelto");

            // El mismo cliente puede canjear y la solicitud bloqueada no quedó
            // consumida (se reutiliza el mismo id).
            let res = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-bloqueada",
                "cajero",
                "2026-01-05 10:10:00",
            )
            .unwrap();
            assert_eq!(res.saldo_final, 0);
            assert_eq!(contar_canje(&conn, cliente_id), 1);
            assert_eq!(contar_solicitudes(&conn), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_no_se_procesa_dos_veces_con_la_misma_solicitud() {
        let (db, dir) = db_temporal("canje_doble_solicitud");
        let (cliente_id, premio_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = cliente_con_puntos(&conn, "555-3051", 250, 1);
            let premio_id = premio_id_por_puntos(&conn, 100);
            (cliente_id, premio_id)
        };

        let primera = db
            .with_transaction(|conn| {
                canjear_premio(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-unica",
                    "cajero",
                    "2026-01-05 10:00:00",
                )
            })
            .unwrap();
        assert_eq!(primera.saldo_final, 150);

        let segunda = db.with_transaction(|conn| {
            canjear_premio(
                conn,
                cliente_id,
                premio_id,
                "sol-unica",
                "cajero",
                "2026-01-05 10:01:00",
            )
        });
        let error = segunda.unwrap_err();
        assert!(
            error.contains("ya fue procesada"),
            "error inesperado: {error}"
        );

        {
            let conn = db.conn.lock().unwrap();
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 150, "el saldo se descontó una sola vez");
            assert_eq!(contar_canje(&conn, cliente_id), 1);
            let total_canje: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos WHERE tipo = 'canje'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(total_canje, 1);
            assert_eq!(contar_solicitudes(&conn), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_hace_rollback_si_la_transaccion_falla_despues() {
        let (db, dir) = db_temporal("canje_rollback");
        let (cliente_id, premio_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = cliente_con_puntos(&conn, "555-3061", 150, 1);
            let premio_id = premio_id_por_puntos(&conn, 100);
            (cliente_id, premio_id)
        };

        let intento: Result<(), String> = db.with_transaction(|conn| {
            let res = canjear_premio(
                conn,
                cliente_id,
                premio_id,
                "sol-rollback",
                "cajero",
                "2026-01-05 10:00:00",
            )?;
            assert!(res.movimiento_id > 0);
            Err("fallo posterior a la escritura".to_string())
        });
        assert_eq!(intento.unwrap_err(), "fallo posterior a la escritura");

        {
            let conn = db.conn.lock().unwrap();
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 150);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let total_movimientos: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(total_movimientos, 1, "solo debe quedar la suma original");
        }

        // La solicitud revertida no quedó registrada: se puede usar después.
        let res = db
            .with_transaction(|conn| {
                canjear_premio(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-rollback",
                    "cajero",
                    "2026-01-05 10:05:00",
                )
            })
            .unwrap();
        assert_eq!(res.saldo_final, 50);

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn rechaza_premio_inactivo_modulo_desactivado_y_inexistente() {
        let (db, dir) = db_temporal("canje_rechazos");
        {
            let conn = db.conn.lock().unwrap();
            let premio_100 = premio_id_por_puntos(&conn, 100);
            let premio_250 = premio_id_por_puntos(&conn, 250);

            // Módulo desactivado (por defecto).
            let cliente_id = cliente_con_puntos(&conn, "555-3071", 500, 1);
            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_100,
                "sol-modulo-off",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");

            activar_modulo(&conn);

            // Premio inactivo (el 250 arranca inactivo).
            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_250,
                "sol-inactivo",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("no está activo"), "error: {error}");

            // Premio inexistente.
            let error = canjear_premio(
                &conn,
                cliente_id,
                999999,
                "sol-inexistente",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("no encontrado"), "error: {error}");

            // Premio activo con menos de 100 puntos (dato forzado): no se canjea.
            conn.execute(
                "INSERT INTO vyg_premios (nombre, puntos, costo_maximo, activo, created_at)
                 VALUES ('Premio Mini', 50, 50.0, 1, '2026-01-01 09:00:00')",
                [],
            )
            .unwrap();
            let premio_mini = conn.last_insert_rowid();
            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_mini,
                "sol-mini",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("100 puntos"), "error: {error}");

            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 500);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn activar_premio_exige_sesion_y_miniseccion_panel() {
        let (db, dir) = db_temporal("activar_premio");
        {
            let conn = db.conn.lock().unwrap();
            let premio_100 = premio_id_por_puntos(&conn, 100);
            let premio_250 = premio_id_por_puntos(&conn, 250);

            let error = activar_premio(&conn, None, premio_250, true).unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            assert!(activar_premio(&conn, Some(&sesion_cajero), premio_250, true).is_err());

            let inactivo = insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            let sesion_inactivo = DuenoSesion {
                usuario_id: inactivo,
                nombre: "Gerente Inactivo".to_string(),
            };
            assert!(activar_premio(&conn, Some(&sesion_inactivo), premio_250, true).is_err());

            // Ningún intento fallido cambió el estado.
            let premios = listar_premios(&conn).unwrap();
            assert_eq!(
                premios.iter().map(|p| p.puntos).collect::<Vec<_>>(),
                vec![100, 250, 500]
            );
            assert!(!premios.iter().find(|p| p.puntos == 250).unwrap().activo);

            // Un gerente activo sin PIN es aceptado.
            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };
            let activado = activar_premio(&conn, Some(&sesion_sin_pin), premio_250, true).unwrap();
            assert_eq!(
                activado,
                Premio {
                    id: premio_250,
                    nombre: "Premio 250".to_string(),
                    puntos: 250,
                    costo_maximo: 250.0,
                    activo: true,
                }
            );
            assert!(
                listar_premios(&conn)
                    .unwrap()
                    .iter()
                    .find(|p| p.id == premio_250)
                    .unwrap()
                    .activo
            );

            let desactivado = activar_premio(&conn, Some(&sesion_sin_pin), premio_250, false).unwrap();
            assert!(!desactivado.activo);
            assert!(
                !listar_premios(&conn)
                    .unwrap()
                    .iter()
                    .find(|p| p.id == premio_250)
                    .unwrap()
                    .activo
            );

            // No gerente con página: default clientes no basta para panel.
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            crate::vuelve_y_gana::sesion::pruebas::otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion_dep = DuenoSesion {
                usuario_id: dep,
                nombre: "Dependiente".to_string(),
            };
            let error = activar_premio(&conn, Some(&sesion_dep), premio_250, true).unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(
                !listar_premios(&conn)
                    .unwrap()
                    .iter()
                    .find(|p| p.id == premio_250)
                    .unwrap()
                    .activo
            );

            // Con minisección panel concedida sí puede activar.
            crate::vuelve_y_gana::permisos::guardar_minisecciones(
                &conn,
                dep,
                &["panel".to_string()],
            )
            .unwrap();
            assert!(activar_premio(&conn, Some(&sesion_dep), premio_250, true).unwrap().activo);
            assert!(!activar_premio(&conn, Some(&sesion_dep), premio_250, false).unwrap().activo);

            // Premio con menos de 100 puntos no se puede activar.
            conn.execute(
                "INSERT INTO vyg_premios (nombre, puntos, costo_maximo, activo, created_at)
                 VALUES ('Premio Mini', 50, 50.0, 0, '2026-01-01 09:00:00')",
                [],
            )
            .unwrap();
            let premio_mini = conn.last_insert_rowid();
            let error = activar_premio(&conn, Some(&sesion_sin_pin), premio_mini, true).unwrap_err();
            assert!(error.contains("100 puntos"), "error: {error}");
            assert!(
                !listar_premios(&conn)
                    .unwrap()
                    .iter()
                    .find(|p| p.id == premio_mini)
                    .unwrap()
                    .activo
            );
            // Orden por puntos incluyendo el premio nuevo.
            let puntos: Vec<i64> = listar_premios(&conn)
                .unwrap()
                .into_iter()
                .map(|p| p.puntos)
                .collect();
            assert_eq!(puntos, vec![50, 100, 250, 500]);

            // Premio inexistente.
            let error = activar_premio(&conn, Some(&sesion_sin_pin), 999999, true).unwrap_err();
            assert!(error.contains("no encontrado"), "error: {error}");

            // El premio 100 arranca activo y se puede desactivar.
            assert!(listar_premios(&conn)
                .unwrap()
                .iter()
                .find(|p| p.id == premio_100)
                .unwrap()
                .activo);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_rechaza_estado_invalido_saldo_positivo_sin_vencimiento() {
        let (db, dir) = db_temporal("canje_estado_invalido");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id =
                crear_cliente(&conn, "555-3081", "Invalido", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 150, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![cliente_id],
            )
            .unwrap();

            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-invalido",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert!(error.contains("sin fecha de vencimiento"), "error: {error}");
            assert!(error.contains("estado inválido"), "error: {error}");
            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 150);
            assert_eq!(cli.vencen_en, None);
            let movimientos: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                movimientos, 0,
                "con vencen_en NULL no debe registrar vencimiento ni canje"
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_valida_solicitud_cliente_y_fecha() {
        let (db, dir) = db_temporal("canje_validaciones");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-3091", 100, 1);

            for solicitud in ["", "   ", "\t\n"] {
                let error = canjear_premio(
                    &conn,
                    cliente_id,
                    premio_id,
                    solicitud,
                    "cajero",
                    "2026-01-05 10:00:00",
                )
                .unwrap_err();
                assert_eq!(error, "La solicitud de canje es obligatoria");
            }

            let error = canjear_premio(
                &conn,
                999999,
                premio_id,
                "sol-inexistente",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap_err();
            assert_eq!(error, "Cliente no encontrado");

            let error = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-fecha",
                "cajero",
                "2026-01-05",
            )
            .unwrap_err();
            assert_eq!(error, "Fecha inválida (use YYYY-MM-DD HH:MM:SS)");

            assert_eq!(contar_canje(&conn, cliente_id), 0);
            assert_eq!(contar_solicitudes(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 100);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn aviso_pendiente_de_otro_cliente_no_bloquea_canje() {
        let (db, dir) = db_temporal("canje_aviso_otro_cliente");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_bloqueado = cliente_con_puntos(&conn, "555-3101", 100, 1);
            conn.execute(
                "INSERT INTO vyg_avisos
                    (cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                     premio_canjeado, saldo_actual, estado, usuario, created_at)
                 VALUES (?1, 10, 'revision', 'Aviso de otro cliente', 50, 'Premio 100', 100,
                         'pendiente', 'cajero', '2026-01-03 10:00:00')",
                rusqlite::params![cliente_bloqueado],
            )
            .unwrap();
            let cliente_libre = cliente_con_puntos(&conn, "555-3102", 100, 2);

            let res = canjear_premio(
                &conn,
                cliente_libre,
                premio_id,
                "sol-otro-cliente",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap();
            assert_eq!(res.saldo_final, 0);
            assert_eq!(contar_canje(&conn, cliente_libre), 1);
            assert_eq!(contar_canje(&conn, cliente_bloqueado), 0);
            assert_eq!(contar_solicitudes(&conn), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn dos_canjes_consecutivos_con_solicitudes_distintas() {
        let (db, dir) = db_temporal("canje_consecutivos");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-3111", 300, 1);

            let r1 = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-a",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap();
            assert_eq!(r1.saldo_final, 200);
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            let r2 = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-b",
                "cajero",
                "2026-01-05 11:00:00",
            )
            .unwrap();
            assert_eq!(r2.saldo_final, 100);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            let r3 = canjear_premio(
                &conn,
                cliente_id,
                premio_id,
                "sol-c",
                "cajero",
                "2026-01-05 12:00:00",
            )
            .unwrap();
            assert_eq!(r3.saldo_final, 0);
            assert_eq!(r3.vencen_en, None);

            assert_eq!(contar_canje(&conn, cliente_id), 3);
            assert_eq!(contar_solicitudes(&conn), 3);
            let saldos: Vec<i64> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT saldo_despues FROM vyg_movimientos
                         WHERE cliente_id = ?1 AND tipo = 'canje'
                         ORDER BY id ASC",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map(rusqlite::params![cliente_id], |r| r.get(0))
                    .unwrap();
                filas.map(|f| f.unwrap()).collect()
            };
            assert_eq!(saldos, vec![200, 100, 0]);
        }
        drop(db);
        limpiar(&dir);
    }

    fn crear_producto_general(
        conn: &Connection,
        nombre: &str,
        precio_unitario: f64,
        cantidad_general: f64,
        activo: bool,
    ) -> i64 {
        conn.execute(
            "INSERT INTO products
                (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'Unidades', ?4, '2026-01-01 09:00:00', '2026-01-01 09:00:00')",
            rusqlite::params![
                nombre,
                precio_unitario,
                cantidad_general,
                if activo { 1_i64 } else { 0_i64 }
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn crear_producto_tienda(
        conn: &Connection,
        nombre: &str,
        precio_unitario: f64,
        cantidad_tienda: f64,
        activo: bool,
    ) -> i64 {
        let id = crear_producto_general(conn, nombre, precio_unitario, 0.0, activo);
        conn.execute(
            "INSERT INTO store_inventory
                (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, ?2, 0, ?3, 'Unidades', '2026-01-01 09:00:00')",
            rusqlite::params![id, cantidad_tienda, precio_unitario],
        )
        .unwrap();
        id
    }

    fn merma_canje(
        producto_id: i64,
        cantidad: f64,
        tipo_origen: &str,
        justificacion: &str,
    ) -> MermaCanje {
        MermaCanje {
            producto_id,
            cantidad,
            tipo_origen: tipo_origen.to_string(),
            justificacion: justificacion.to_string(),
        }
    }

    fn contar_waste(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM waste", [], |row| row.get(0))
            .unwrap()
    }

    fn contar_movimientos_legacy(conn: &Connection, tipo: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM movements WHERE tipo = ?1",
            rusqlite::params![tipo],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn canje_con_merma_general_descuenta_stock_y_registra_todo() {
        let (db, dir) = db_temporal("canje_merma_general");
        let (cliente_id, premio_id, producto_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-4001", 250, 1);
            let producto_id = crear_producto_general(&conn, "Harina", 12.5, 10.0, true);
            (cliente_id, premio_id, producto_id)
        };
        let merma = merma_canje(producto_id, 2.5, "general", "  Se dañó bolsa  ");
        let resultado = db
            .with_transaction(|conn| {
                canjear_premio_con_merma(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-merma-general",
                    "cajero",
                    "2026-01-05 10:00:00",
                    &merma,
                )
            })
            .unwrap();
        assert_eq!(resultado.cliente_id, cliente_id);
        assert_eq!(resultado.premio_id, premio_id);
        assert_eq!(resultado.puntos_canjeados, 100);
        assert_eq!(resultado.saldo_final, 150);
        assert_eq!(resultado.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        assert_eq!(resultado.solicitud_id, "sol-merma-general");

        let conn = db.conn.lock().unwrap();
        let (cant_general, updated_at): (f64, String) = conn
            .query_row(
                "SELECT cantidad_general, updated_at FROM products WHERE id = ?1",
                rusqlite::params![producto_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(cant_general, 7.5);
        assert_eq!(updated_at, "2026-01-05 10:00:00");

        let (waste_id, w_producto, w_cantidad, w_costo, w_destino, w_origen, w_incluir, w_fecha): (
            i64,
            i64,
            f64,
            f64,
            String,
            String,
            i64,
            String,
        ) = conn
            .query_row(
                "SELECT id, product_id, cantidad, precio_costo, destino, tipo_origen,
                        incluir_en_calculo, created_at
                 FROM waste",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(w_producto, producto_id);
        assert_eq!(w_cantidad, 2.5);
        assert_eq!(w_costo, 12.5);
        assert_eq!(w_destino, "Se dañó bolsa");
        assert_eq!(w_origen, "general");
        assert_eq!(w_incluir, 1);
        assert_eq!(w_fecha, "2026-01-05 10:00:00");

        let mov: (String, i64, f64, String, i64, String) = conn
            .query_row(
                "SELECT descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at
                 FROM movements WHERE tipo = 'waste'",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(mov.0, "Merma: 2.5 Unidades de 'Harina' con destino 'Se dañó bolsa' (costo: $12.50)");
        assert_eq!(mov.1, producto_id);
        assert_eq!(mov.2, 2.5);
        assert_eq!(mov.3, "Unidades");
        assert_eq!(mov.4, waste_id);
        assert_eq!(mov.5, "2026-01-05 10:00:00");
        assert_eq!(contar_movimientos_legacy(&conn, "waste"), 1);

        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 150);
        assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        assert_eq!(contar_canje(&conn, cliente_id), 1);
        assert_eq!(contar_solicitudes(&conn), 1);
        let (sol_cliente, sol_movimiento, sol_fecha): (i64, i64, String) = conn
            .query_row(
                "SELECT cliente_id, movimiento_id, created_at
                 FROM vyg_canje_solicitudes WHERE solicitud_id = ?1",
                rusqlite::params!["sol-merma-general"],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(sol_cliente, cliente_id);
        assert_eq!(sol_movimiento, resultado.movimiento_id);
        assert_eq!(sol_fecha, "2026-01-05 10:00:00");

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_con_merma_tienda_captura_snapshot_antes_de_descontar() {
        let (db, dir) = db_temporal("canje_merma_tienda");
        let hoy = chrono::Local::now().format("%Y-%m-%d").to_string();
        let (cliente_id, premio_id, producto_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-4011", 150, 1);
            let producto_id = crear_producto_tienda(&conn, "Aceite", 25.0, 8.0, true);
            (cliente_id, premio_id, producto_id)
        };
        let merma = merma_canje(producto_id, 3.0, "tienda", "  Derrame  ");
        let resultado = db
            .with_transaction(|conn| {
                canjear_premio_con_merma(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-merma-tienda",
                    "cajero",
                    "2026-01-05 11:00:00",
                    &merma,
                )
            })
            .unwrap();
        assert_eq!(resultado.saldo_final, 50);

        let conn = db.conn.lock().unwrap();
        let cant_tienda: f64 = conn
            .query_row(
                "SELECT cantidad FROM store_inventory WHERE product_id = ?1",
                rusqlite::params![producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_tienda, 5.0);
        let cant_general: f64 = conn
            .query_row(
                "SELECT cantidad_general FROM products WHERE id = ?1",
                rusqlite::params![producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_general, 0.0);
        let snapshot: f64 = conn
            .query_row(
                "SELECT cantidad FROM stock_snapshots WHERE fecha = ?1 AND product_id = ?2",
                rusqlite::params![hoy, producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            snapshot, 8.0,
            "el snapshot debe guardar el stock de tienda previo al descuento"
        );

        let (w_cantidad, w_costo, w_destino, w_origen, w_incluir): (f64, f64, String, String, i64) =
            conn.query_row(
                "SELECT cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo
                 FROM waste WHERE product_id = ?1",
                rusqlite::params![producto_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(w_cantidad, 3.0);
        assert_eq!(w_costo, 25.0);
        assert_eq!(w_destino, "Derrame");
        assert_eq!(w_origen, "tienda");
        assert_eq!(w_incluir, 1);
        assert_eq!(contar_movimientos_legacy(&conn, "waste"), 1);

        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 50);
        assert_eq!(contar_canje(&conn, cliente_id), 1);
        assert_eq!(contar_solicitudes(&conn), 1);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_con_merma_rechazos_no_dejan_efectos() {
        let (db, dir) = db_temporal("canje_merma_rechazos");
        let conn = db.conn.lock().unwrap();
        activar_modulo(&conn);
        let premio_id = premio_id_por_puntos(&conn, 100);
        let cliente_id = cliente_con_puntos(&conn, "555-4101", 100, 1);
        let prod_general = crear_producto_general(&conn, "Harina", 10.0, 5.0, true);
        let prod_tienda = crear_producto_tienda(&conn, "Aceite", 20.0, 5.0, true);
        let prod_inactivo = crear_producto_general(&conn, "Inactivo", 10.0, 100.0, false);
        let prod_sin_tienda = crear_producto_general(&conn, "SinTienda", 10.0, 0.0, true);

        let fecha = "2026-01-05 10:00:00";
        let casos = [
            (
                merma_canje(999_999, 1.0, "general", "Motivo"),
                "Producto no encontrado o inactivo",
            ),
            (
                merma_canje(prod_inactivo, 1.0, "general", "Motivo"),
                "Producto no encontrado o inactivo",
            ),
            (
                merma_canje(prod_general, 6.0, "general", "Motivo"),
                "Stock insuficiente en inventario general de 'Harina': disponible 5 Unidades",
            ),
            (
                merma_canje(prod_tienda, 6.0, "tienda", "Motivo"),
                "Stock insuficiente en tienda de 'Aceite': disponible 5 Unidades",
            ),
            (
                merma_canje(prod_sin_tienda, 1.0, "tienda", "Motivo"),
                "Stock insuficiente en tienda de 'SinTienda': disponible 0 Unidades",
            ),
            (
                merma_canje(prod_general, 1.0, "almacen", "Motivo"),
                "El origen debe ser 'general' o 'tienda'",
            ),
            (
                merma_canje(prod_general, 0.0, "general", "Motivo"),
                "La cantidad de merma debe ser mayor a 0",
            ),
            (
                merma_canje(prod_general, -1.5, "general", "Motivo"),
                "La cantidad de merma debe ser mayor a 0",
            ),
            (
                merma_canje(prod_general, f64::NAN, "general", "Motivo"),
                "La cantidad de merma debe ser mayor a 0",
            ),
            (
                merma_canje(prod_general, 1.0, "general", ""),
                "La justificación de la merma es obligatoria",
            ),
            (
                merma_canje(prod_general, 1.0, "general", "   "),
                "La justificación de la merma es obligatoria",
            ),
        ];
        for (i, (merma, esperado)) in casos.iter().enumerate() {
            let error = canjear_premio_con_merma(
                &conn,
                cliente_id,
                premio_id,
                &format!("sol-rechazo-{}", i),
                "cajero",
                fecha,
                merma,
            )
            .unwrap_err();
            assert_eq!(error, *esperado, "caso {}", i);
        }

        let error = canjear_premio_con_merma(
            &conn,
            cliente_id,
            premio_id,
            "sol-fecha-mala",
            "cajero",
            "2026-01-05",
            &merma_canje(prod_general, 1.0, "general", "Motivo"),
        )
        .unwrap_err();
        assert_eq!(error, "Fecha inválida (use YYYY-MM-DD HH:MM:SS)");

        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 100);
        assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        assert_eq!(contar_canje(&conn, cliente_id), 0);
        assert_eq!(contar_solicitudes(&conn), 0);
        assert_eq!(contar_waste(&conn), 0);
        assert_eq!(contar_movimientos_legacy(&conn, "waste"), 0);
        let total_vyg: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1",
                rusqlite::params![cliente_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total_vyg, 1, "solo debe quedar la suma original");
        let cant_general: f64 = conn
            .query_row(
                "SELECT cantidad_general FROM products WHERE id = ?1",
                rusqlite::params![prod_general],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_general, 5.0);
        let cant_inactivo: f64 = conn
            .query_row(
                "SELECT cantidad_general FROM products WHERE id = ?1",
                rusqlite::params![prod_inactivo],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_inactivo, 100.0);
        let cant_tienda: f64 = conn
            .query_row(
                "SELECT cantidad FROM store_inventory WHERE product_id = ?1",
                rusqlite::params![prod_tienda],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_tienda, 5.0);
        let snapshots: i64 = conn
            .query_row("SELECT COUNT(*) FROM stock_snapshots", [], |r| r.get(0))
            .unwrap();
        assert_eq!(snapshots, 0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_con_merma_revierte_todo_si_falla_insertar_waste() {
        let (db, dir) = db_temporal("canje_merma_rollback");
        let hoy = chrono::Local::now().format("%Y-%m-%d").to_string();
        let (cliente_id, premio_id, producto_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-4201", 250, 1);
            let producto_id = crear_producto_tienda(&conn, "Aceite", 20.0, 9.0, true);
            conn.execute_batch(
                "CREATE TRIGGER fallo_waste BEFORE INSERT ON waste
                 BEGIN SELECT RAISE(ABORT, 'fallo'); END;",
            )
            .unwrap();
            (cliente_id, premio_id, producto_id)
        };
        let merma = merma_canje(producto_id, 2.0, "tienda", "Derrame");
        let error = db
            .with_transaction(|conn| {
                canjear_premio_con_merma(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-rollback-merma",
                    "cajero",
                    "2026-01-05 10:00:00",
                    &merma,
                )
            })
            .unwrap_err();
        assert!(error.contains("fallo"), "error inesperado: {error}");

        let conn = db.conn.lock().unwrap();
        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 250);
        assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
        assert_eq!(contar_canje(&conn, cliente_id), 0);
        assert_eq!(contar_solicitudes(&conn), 0);
        assert_eq!(contar_waste(&conn), 0);
        assert_eq!(contar_movimientos_legacy(&conn, "waste"), 0);
        let cant_tienda: f64 = conn
            .query_row(
                "SELECT cantidad FROM store_inventory WHERE product_id = ?1",
                rusqlite::params![producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_tienda, 9.0);
        let snapshots: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM stock_snapshots WHERE fecha = ?1 AND product_id = ?2",
                rusqlite::params![hoy, producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(snapshots, 0, "el snapshot capturado también se revierte");
        let total_vyg: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1",
                rusqlite::params![cliente_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(total_vyg, 1);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_con_merma_con_solicitud_repetida_no_aplica_merma_adicional() {
        let (db, dir) = db_temporal("canje_merma_doble");
        let (cliente_id, premio_id, producto_id) = {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let premio_id = premio_id_por_puntos(&conn, 100);
            let cliente_id = cliente_con_puntos(&conn, "555-4301", 250, 1);
            let producto_id = crear_producto_general(&conn, "Harina", 10.0, 10.0, true);
            (cliente_id, premio_id, producto_id)
        };
        let merma = merma_canje(producto_id, 2.0, "general", "Motivo");
        let primera = db
            .with_transaction(|conn| {
                canjear_premio_con_merma(
                    conn,
                    cliente_id,
                    premio_id,
                    "sol-merma-unica",
                    "cajero",
                    "2026-01-05 10:00:00",
                    &merma,
                )
            })
            .unwrap();
        assert_eq!(primera.saldo_final, 150);

        let segunda = db.with_transaction(|conn| {
            canjear_premio_con_merma(
                conn,
                cliente_id,
                premio_id,
                "sol-merma-unica",
                "cajero",
                "2026-01-05 10:05:00",
                &merma,
            )
        });
        let error = segunda.unwrap_err();
        assert!(error.contains("ya fue procesada"), "error inesperado: {error}");

        let conn = db.conn.lock().unwrap();
        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 150);
        assert_eq!(contar_canje(&conn, cliente_id), 1);
        assert_eq!(contar_solicitudes(&conn), 1);
        assert_eq!(contar_waste(&conn), 1);
        let cant_general: f64 = conn
            .query_row(
                "SELECT cantidad_general FROM products WHERE id = ?1",
                rusqlite::params![producto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cant_general, 8.0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }
}
