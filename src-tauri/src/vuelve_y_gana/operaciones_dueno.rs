//! Operaciones de la minisección `panel`: resolver avisos de revisión y
//! corregir puntos manualmente.
//!
//! Todas las funciones reciben `&rusqlite::Connection` y NO abren
//! transacciones propias: el llamador (comando Tauri) las envuelve en
//! `Database::with_transaction`. La sesión se valida siempre contra la base con
//! `requerir_miniseccion(..., "panel")`, que devuelve el nombre actual del
//! usuario; nunca se confía en el nombre enviado por el frontend.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use super::permisos::requerir_miniseccion;
use super::puntos::{
    fin_de_vigencia, normalizar_fecha, procesar_vencimiento_cliente, TIPO_CORRECCION,
};
use super::sesion::DuenoSesion;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct AvisoRevision {
    pub id: i64,
    pub cliente_id: i64,
    pub venta_id: Option<i64>,
    pub tipo: String,
    pub descripcion: String,
    pub puntos_revertidos: i64,
    pub premio_canjeado: String,
    pub saldo_actual: i64,
    pub estado: String,
    pub usuario: String,
    pub resuelto_por: String,
    pub resolucion: String,
    pub resuelto_en: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ResultadoCorreccion {
    pub cliente_id: i64,
    pub movimiento_id: i64,
    pub ajuste: i64,
    pub saldo_final: i64,
    pub vencen_en: Option<String>,
    pub usuario: String,
    pub fecha: String,
}

const SQL_SELECT_AVISO: &str =
    "SELECT id, cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
            premio_canjeado, saldo_actual, estado, usuario, resuelto_por,
            resolucion, resuelto_en, created_at
     FROM vyg_avisos";

fn aviso_desde_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AvisoRevision> {
    Ok(AvisoRevision {
        id: row.get(0)?,
        cliente_id: row.get(1)?,
        venta_id: row.get(2)?,
        tipo: row.get(3)?,
        descripcion: row.get(4)?,
        puntos_revertidos: row.get(5)?,
        premio_canjeado: row.get(6)?,
        saldo_actual: row.get(7)?,
        estado: row.get(8)?,
        usuario: row.get(9)?,
        resuelto_por: row.get(10)?,
        resolucion: row.get(11)?,
        resuelto_en: row.get(12)?,
        created_at: row.get(13)?,
    })
}

fn obtener_aviso(conn: &Connection, aviso_id: i64) -> Result<AvisoRevision, String> {
    conn.query_row(
        &format!("{} WHERE id = ?1", SQL_SELECT_AVISO),
        rusqlite::params![aviso_id],
        aviso_desde_row,
    )
    .optional()
    .map_err(|e| e.to_string())?
    .ok_or_else(|| "Aviso no encontrado".to_string())
}

/// Lista los avisos de revisión pendientes, ordenados por id.
pub(crate) fn listar_avisos_pendientes(conn: &Connection) -> Result<Vec<AvisoRevision>, String> {
    let mut stmt = conn
        .prepare(&format!(
            "{} WHERE estado = 'pendiente' ORDER BY id ASC",
            SQL_SELECT_AVISO
        ))
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], aviso_desde_row)
        .map_err(|e| e.to_string())?;
    let mut avisos = Vec::new();
    for fila in filas {
        avisos.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(avisos)
}

/// Resuelve un aviso pendiente (minisección `panel`). Guarda quién
/// (`resuelto_por`), cuándo (`resuelto_en`) y por qué (`resolucion`).
pub(crate) fn resolver_aviso(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
    aviso_id: i64,
    resolucion: &str,
    fecha: &str,
) -> Result<AvisoRevision, String> {
    let dueno = requerir_miniseccion(conn, sesion, "panel")?;
    let motivo = resolucion.trim();
    if motivo.is_empty() {
        return Err("La resolución del aviso no puede estar vacía".to_string());
    }
    let fecha = normalizar_fecha(fecha)?;

    let aviso = obtener_aviso(conn, aviso_id)?;
    if aviso.estado != "pendiente" {
        return Err(format!(
            "El aviso #{} ya no está pendiente (estado: {})",
            aviso_id, aviso.estado
        ));
    }

    let filas = conn
        .execute(
            "UPDATE vyg_avisos
             SET estado = 'resuelto', resuelto_por = ?1, resolucion = ?2, resuelto_en = ?3
             WHERE id = ?4 AND estado = 'pendiente'",
            rusqlite::params![&dueno.nombre, motivo, &fecha, aviso_id],
        )
        .map_err(|e| e.to_string())?;
    if filas == 0 {
        return Err(format!("El aviso #{} ya no está pendiente", aviso_id));
    }

    obtener_aviso(conn, aviso_id)
}

/// Corrige manualmente los puntos de un cliente (minisección `panel`).
///
/// No abre transacción propia: debe llamarse dentro de
/// `Database::with_transaction`. Registra en el movimiento `correccion` quién
/// (`usuario` = nombre real del usuario en la base), cuándo (`created_at`),
/// cuánto (`puntos` = ajuste) y por qué (`descripcion = "Corrección: motivo"`).
///
/// Antes de aplicar el ajuste procesa el vencimiento del cliente con la fecha
/// indicada. Invariante del plazo: si el saldo final es `> 0`, `vencen_en`
/// nunca queda `NULL`; si ya existía un vencimiento vigente se conserva, y si
/// faltaba se fija a 15 días desde la fecha de la corrección (`fin_de_vigencia`).
/// Si el saldo final es `<= 0`, `vencen_en` queda `NULL`.
pub(crate) fn corregir_puntos(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
    cliente_id: i64,
    ajuste: i64,
    motivo: &str,
    fecha: &str,
) -> Result<ResultadoCorreccion, String> {
    let dueno = requerir_miniseccion(conn, sesion, "panel")?;

    let motivo = motivo.trim();
    if motivo.is_empty() {
        return Err("El motivo de la corrección no puede estar vacío".to_string());
    }
    let fecha = normalizar_fecha(fecha)?;
    if ajuste == 0 {
        return Err("El ajuste de puntos no puede ser 0".to_string());
    }

    let existe: Option<i64> = conn
        .query_row(
            "SELECT id FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if existe.is_none() {
        return Err("Cliente no encontrado".to_string());
    }

    // Los puntos vencidos se procesan antes de aplicar la corrección.
    procesar_vencimiento_cliente(conn, cliente_id, &dueno.nombre, &fecha)?;

    let (saldo_actual, vencen_actual): (i64, Option<String>) = conn
        .query_row(
            "SELECT saldo_puntos, vencen_en FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![cliente_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Cliente no encontrado".to_string())?;

    let saldo_final = saldo_actual
        .checked_add(ajuste)
        .ok_or_else(|| "El ajuste de puntos es demasiado grande".to_string())?;

    let vencen_en = if saldo_final > 0 {
        match vencen_actual {
            Some(vencen_en) => Some(vencen_en),
            None => Some(fin_de_vigencia(&fecha)?),
        }
    } else {
        None
    };

    let descripcion = format!("Corrección: {}", motivo);
    conn.execute(
        "INSERT INTO vyg_movimientos
            (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
         VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            cliente_id,
            TIPO_CORRECCION,
            ajuste,
            saldo_final,
            descripcion,
            &dueno.nombre,
            &fecha
        ],
    )
    .map_err(|e| e.to_string())?;
    let movimiento_id = conn.last_insert_rowid();

    conn.execute(
        "UPDATE vyg_clientes
         SET saldo_puntos = ?1, vencen_en = ?2, updated_at = ?3
         WHERE id = ?4",
        rusqlite::params![saldo_final, vencen_en.as_deref(), &fecha, cliente_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(ResultadoCorreccion {
        cliente_id,
        movimiento_id,
        ajuste,
        saldo_final,
        vencen_en,
        usuario: dueno.nombre,
        fecha,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vuelve_y_gana::clientes::{crear_cliente, obtener_cliente};
    use crate::vuelve_y_gana::puntos::sumar_puntos;
    use crate::vuelve_y_gana::permisos::guardar_minisecciones;
    use crate::vuelve_y_gana::sesion::pruebas::{
        crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar, otorgar_seccion,
    };
    use crate::vuelve_y_gana::sesion::DuenoSesion;

    fn insertar_aviso_pendiente(conn: &Connection, cliente_id: i64) -> i64 {
        conn.execute(
            "INSERT INTO vyg_avisos
                (cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                 premio_canjeado, saldo_actual, estado, usuario, created_at)
             VALUES (?1, 42, 'revision', 'Aviso de prueba', 100, 'Premio 100', -100,
                     'pendiente', 'cajero', '2026-01-04 10:00:00')",
            rusqlite::params![cliente_id],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn contar_correcciones(conn: &Connection, cliente_id: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_movimientos
             WHERE cliente_id = ?1 AND tipo = 'correccion'",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    type FilaMovimiento = (Option<i64>, i64, i64, String, String, String, String);

    fn movimiento_por_id(conn: &Connection, movimiento_id: i64) -> FilaMovimiento {
        conn.query_row(
            "SELECT venta_id, puntos, saldo_despues, descripcion, usuario, created_at, tipo
             FROM vyg_movimientos WHERE id = ?1",
            rusqlite::params![movimiento_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .unwrap()
    }

    #[test]
    fn resolver_aviso_exige_dueno_y_guarda_quien_cuando_y_por_que() {
        let (db, dir) = db_temporal("resolver_aviso");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id =
                crear_cliente(&conn, "555-4001", "Ana", "2026-01-01 09:00:00").unwrap();
            let aviso1 = insertar_aviso_pendiente(&conn, cliente_id);
            let aviso2 = insertar_aviso_pendiente(&conn, cliente_id);

            let pendientes = listar_avisos_pendientes(&conn).unwrap();
            assert_eq!(
                pendientes.iter().map(|a| a.id).collect::<Vec<_>>(),
                vec![aviso1, aviso2],
                "orden por id"
            );
            assert_eq!(pendientes[0].cliente_id, cliente_id);
            assert_eq!(pendientes[0].venta_id, Some(42));
            assert_eq!(pendientes[0].tipo, "revision");
            assert_eq!(pendientes[0].descripcion, "Aviso de prueba");
            assert_eq!(pendientes[0].puntos_revertidos, 100);
            assert_eq!(pendientes[0].premio_canjeado, "Premio 100");
            assert_eq!(pendientes[0].saldo_actual, -100);
            assert_eq!(pendientes[0].estado, "pendiente");
            assert_eq!(pendientes[0].usuario, "cajero");
            assert_eq!(pendientes[0].resuelto_por, "");
            assert_eq!(pendientes[0].resolucion, "");
            assert_eq!(pendientes[0].resuelto_en, None);
            assert_eq!(pendientes[0].created_at, "2026-01-04 10:00:00");

            let fecha = "2026-01-10 10:00:00";

            // Sin sesión, cajero y gerente inactivo fallan sin cambiar estado.
            assert!(resolver_aviso(&conn, None, aviso1, "Motivo", fecha).is_err());

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            assert!(resolver_aviso(&conn, Some(&sesion_cajero), aviso1, "Motivo", fecha).is_err());

            let inactivo = insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            let sesion_inactivo = DuenoSesion {
                usuario_id: inactivo,
                nombre: "Gerente Inactivo".to_string(),
            };
            assert!(resolver_aviso(&conn, Some(&sesion_inactivo), aviso1, "Motivo", fecha).is_err());

            // No gerente con página pero sin minisección panel (default clientes).
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion_dep = DuenoSesion {
                usuario_id: dep,
                nombre: "Nombre Falso".to_string(),
            };
            let error =
                resolver_aviso(&conn, Some(&sesion_dep), aviso1, "Motivo", fecha).unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };

            let intacto = obtener_aviso(&conn, aviso1).unwrap();
            assert_eq!(intacto.estado, "pendiente");
            assert_eq!(intacto.resuelto_por, "");
            assert_eq!(intacto.resolucion, "");
            assert_eq!(intacto.resuelto_en, None);
            assert_eq!(listar_avisos_pendientes(&conn).unwrap().len(), 2);

            // El nombre del dueño se toma de la base, no de la sesión.
            let dueno_viejo = crear_gerente_con_sesion(&conn, "Dueña Original");
            conn.execute(
                "UPDATE usuarios SET nombre = 'Dueña Renombrada' WHERE id = ?1",
                rusqlite::params![dueno_viejo.usuario_id],
            )
            .unwrap();
            let resuelto = resolver_aviso(
                &conn,
                Some(&dueno_viejo),
                aviso1,
                "  Se revisó el caso  ",
                fecha,
            )
            .unwrap();
            assert_eq!(
                resuelto,
                AvisoRevision {
                    id: aviso1,
                    cliente_id,
                    venta_id: Some(42),
                    tipo: "revision".to_string(),
                    descripcion: "Aviso de prueba".to_string(),
                    puntos_revertidos: 100,
                    premio_canjeado: "Premio 100".to_string(),
                    saldo_actual: -100,
                    estado: "resuelto".to_string(),
                    usuario: "cajero".to_string(),
                    resuelto_por: "Dueña Renombrada".to_string(),
                    resolucion: "Se revisó el caso".to_string(),
                    resuelto_en: Some(fecha.to_string()),
                    created_at: "2026-01-04 10:00:00".to_string(),
                }
            );
            assert_eq!(
                listar_avisos_pendientes(&conn).unwrap(),
                vec![obtener_aviso(&conn, aviso2).unwrap()]
            );

            // Un aviso ya resuelto no se vuelve a resolver ni se sobrescribe.
            let error =
                resolver_aviso(&conn, Some(&dueno_viejo), aviso1, "Otro", "2026-01-11 10:00:00")
                    .unwrap_err();
            assert!(error.contains("ya no está pendiente"), "error: {error}");
            let tras = obtener_aviso(&conn, aviso1).unwrap();
            assert_eq!(tras.resolucion, "Se revisó el caso");
            assert_eq!(tras.resuelto_en.as_deref(), Some(fecha));

            // Motivo vacío y aviso inexistente fallan.
            let error =
                resolver_aviso(&conn, Some(&dueno_viejo), aviso2, "   ", fecha).unwrap_err();
            assert!(error.contains("vacía"), "error: {error}");
            assert_eq!(obtener_aviso(&conn, aviso2).unwrap().estado, "pendiente");
            assert!(
                resolver_aviso(&conn, Some(&dueno_viejo), 999999, "Motivo", fecha).is_err()
            );

            // Un gerente activo sin PIN es aceptado.
            let resuelto_sin_pin =
                resolver_aviso(&conn, Some(&sesion_sin_pin), aviso2, "Revisado", fecha).unwrap();
            assert_eq!(resuelto_sin_pin.estado, "resuelto");
            assert_eq!(resuelto_sin_pin.resuelto_por, "Gerente Sin Pin");
            assert_eq!(resuelto_sin_pin.resolucion, "Revisado");
            assert!(listar_avisos_pendientes(&conn).unwrap().is_empty());

            // Con minisección panel concedida, el no gerente puede resolver y
            // se guarda el nombre real de la BD, no el de la sesión.
            let aviso3 = insertar_aviso_pendiente(&conn, cliente_id);
            guardar_minisecciones(&conn, dep, &["panel".to_string()]).unwrap();
            let resuelto_dep =
                resolver_aviso(&conn, Some(&sesion_dep), aviso3, "Caso revisado", fecha).unwrap();
            assert_eq!(resuelto_dep.estado, "resuelto");
            assert_eq!(resuelto_dep.resuelto_por, "Dependiente");
            assert_eq!(resuelto_dep.resolucion, "Caso revisado");
            assert!(listar_avisos_pendientes(&conn).unwrap().is_empty());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn corregir_puntos_exige_dueno_y_registra_motivo_usuario_y_puntos() {
        let (db, dir) = db_temporal("corregir_permisos");
        {
            let conn = db.conn.lock().unwrap();
            let cliente_id =
                crear_cliente(&conn, "555-4101", "Luis", "2026-01-01 09:00:00").unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueño Real");
            let fecha = "2026-02-01 09:00:00";

            assert!(corregir_puntos(&conn, None, cliente_id, 10, "Motivo", fecha).is_err());

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            assert!(corregir_puntos(&conn, Some(&sesion_cajero), cliente_id, 10, "Motivo", fecha)
                .is_err());

            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };

            let inactivo =
                insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            let sesion_inactivo = DuenoSesion {
                usuario_id: inactivo,
                nombre: "Gerente Inactivo".to_string(),
            };
            assert!(
                corregir_puntos(&conn, Some(&sesion_inactivo), cliente_id, 10, "Motivo", fecha)
                    .is_err()
            );

            let inexistente = DuenoSesion {
                usuario_id: 99999,
                nombre: "Nadie".to_string(),
            };
            assert!(
                corregir_puntos(&conn, Some(&inexistente), cliente_id, 10, "Motivo", fecha)
                    .is_err()
            );

            // No gerente con página pero sin minisección panel (default clientes).
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion_dep = DuenoSesion {
                usuario_id: dep,
                nombre: "Nombre Falso".to_string(),
            };
            let error =
                corregir_puntos(&conn, Some(&sesion_dep), cliente_id, 10, "Motivo", fecha)
                    .unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            assert_eq!(contar_correcciones(&conn, cliente_id), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);

            // Sesión fabricada con nombre falso: se guarda el nombre real de la BD.
            let sesion_impostor = DuenoSesion {
                usuario_id: dueno.usuario_id,
                nombre: "Impostor".to_string(),
            };
            let res = corregir_puntos(
                &conn,
                Some(&sesion_impostor),
                cliente_id,
                10,
                "  Ajuste inicial  ",
                fecha,
            )
            .unwrap();
            assert_eq!(res.cliente_id, cliente_id);
            assert_eq!(res.ajuste, 10);
            assert_eq!(res.saldo_final, 10);
            assert_eq!(res.vencen_en.as_deref(), Some("2026-02-16 23:59:59"));
            assert_eq!(res.usuario, "Dueño Real");
            assert_eq!(res.fecha, "2026-02-01 09:00:00");
            assert!(res.movimiento_id > 0);
            assert_eq!(
                movimiento_por_id(&conn, res.movimiento_id),
                (
                    None,
                    10,
                    10,
                    "Corrección: Ajuste inicial".to_string(),
                    "Dueño Real".to_string(),
                    "2026-02-01 09:00:00".to_string(),
                    "correccion".to_string(),
                )
            );

            // Validaciones: ajuste 0, motivo vacío, fecha inválida y cliente inexistente.
            assert!(corregir_puntos(&conn, Some(&dueno), cliente_id, 0, "Motivo", fecha).is_err());
            assert!(
                corregir_puntos(&conn, Some(&dueno), cliente_id, 5, "   ", fecha).is_err()
            );
            assert!(corregir_puntos(
                &conn,
                Some(&dueno),
                cliente_id,
                5,
                "Motivo",
                "2026-02-02"
            )
            .is_err());
            assert!(corregir_puntos(
                &conn,
                Some(&dueno),
                999999,
                5,
                "Motivo",
                "2026-02-02 09:00:00"
            )
            .is_err());
            assert_eq!(contar_correcciones(&conn, cliente_id), 1);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 10);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-02-16 23:59:59"));

            // Si cambia el nombre en la base, la siguiente corrección usa el nuevo.
            conn.execute(
                "UPDATE usuarios SET nombre = 'Dueña Renombrada' WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            let res2 = corregir_puntos(
                &conn,
                Some(&dueno),
                cliente_id,
                -5,
                "  Devolución  ",
                "2026-02-02 09:00:00",
            )
            .unwrap();
            assert_eq!(res2.usuario, "Dueña Renombrada");
            assert_eq!(res2.ajuste, -5);
            assert_eq!(res2.saldo_final, 5);
            assert_eq!(res2.vencen_en.as_deref(), Some("2026-02-16 23:59:59"));
            assert_eq!(res2.fecha, "2026-02-02 09:00:00");
            assert_eq!(
                movimiento_por_id(&conn, res2.movimiento_id),
                (
                    None,
                    -5,
                    5,
                    "Corrección: Devolución".to_string(),
                    "Dueña Renombrada".to_string(),
                    "2026-02-02 09:00:00".to_string(),
                    "correccion".to_string(),
                )
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 5);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-02-16 23:59:59"));

            // Un gerente activo sin PIN es aceptado.
            let res_sin_pin = corregir_puntos(
                &conn,
                Some(&sesion_sin_pin),
                cliente_id,
                2,
                "Ajuste sin PIN",
                "2026-02-03 09:00:00",
            )
            .unwrap();
            assert_eq!(res_sin_pin.usuario, "Gerente Sin Pin");
            assert_eq!(res_sin_pin.ajuste, 2);
            assert_eq!(res_sin_pin.saldo_final, 7);

            // Con minisección panel concedida, el no gerente puede corregir y
            // se guarda el nombre real de la BD.
            guardar_minisecciones(&conn, dep, &["panel".to_string()]).unwrap();
            let res_dep = corregir_puntos(
                &conn,
                Some(&sesion_dep),
                cliente_id,
                3,
                "Ajuste dependiente",
                "2026-02-04 09:00:00",
            )
            .unwrap();
            assert_eq!(res_dep.usuario, "Dependiente");
            assert_eq!(res_dep.ajuste, 3);
            assert_eq!(res_dep.saldo_final, 10);
            assert_eq!(
                movimiento_por_id(&conn, res_dep.movimiento_id).4,
                "Dependiente"
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn correccion_aplica_invariante_de_vencimiento() {
        let (db, dir) = db_temporal("correccion_invariante");
        {
            let conn = db.conn.lock().unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueña");
            let fecha = "2026-03-10 08:00:00";
            let esperado = fin_de_vigencia(fecha).unwrap();
            assert_eq!(esperado, "2026-03-25 23:59:59");

            // Saldo 0 y vencen NULL + corrección positiva -> fija 15 días.
            let c1 = crear_cliente(&conn, "555-4201", "Cero", "2026-01-01 09:00:00").unwrap();
            let r1 = corregir_puntos(&conn, Some(&dueno), c1, 15, "Premio", fecha).unwrap();
            assert_eq!(r1.saldo_final, 15);
            assert_eq!(r1.vencen_en.as_deref(), Some(esperado.as_str()));
            let cli1 = obtener_cliente(&conn, c1).unwrap().unwrap();
            assert_eq!(cli1.saldo_puntos, 15);
            assert_eq!(cli1.vencen_en.as_deref(), Some(esperado.as_str()));

            // Dato legado: saldo positivo con vencen NULL + corrección negativa
            // que deja saldo positivo -> se fija el vencimiento.
            let c2 = crear_cliente(&conn, "555-4202", "Legado", "2026-01-01 09:00:00").unwrap();
            conn.execute(
                "UPDATE vyg_clientes SET saldo_puntos = 40, vencen_en = NULL WHERE id = ?1",
                rusqlite::params![c2],
            )
            .unwrap();
            let r2 = corregir_puntos(&conn, Some(&dueno), c2, -10, "Ajuste legado", fecha).unwrap();
            assert_eq!(r2.saldo_final, 30);
            assert_eq!(r2.vencen_en.as_deref(), Some(esperado.as_str()));
            let cli2 = obtener_cliente(&conn, c2).unwrap().unwrap();
            assert_eq!(cli2.saldo_puntos, 30);
            assert_eq!(cli2.vencen_en.as_deref(), Some(esperado.as_str()));

            // Un vencimiento vigente existente se conserva.
            let c3 = crear_cliente(&conn, "555-4203", "Vigente", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                c3,
                Some(1),
                50,
                "Compra #1",
                "cajero",
                "2026-03-01 09:00:00",
            )
            .unwrap();
            let r3 = corregir_puntos(&conn, Some(&dueno), c3, -10, "Ajuste", fecha).unwrap();
            assert_eq!(r3.saldo_final, 40);
            assert_eq!(r3.vencen_en.as_deref(), Some("2026-03-16 23:59:59"));

            // Si el saldo queda <= 0, vencen NULL.
            let c4 = crear_cliente(&conn, "555-4204", "Negativo", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                c4,
                Some(2),
                20,
                "Compra #2",
                "cajero",
                "2026-03-01 09:00:00",
            )
            .unwrap();
            let r4 = corregir_puntos(&conn, Some(&dueno), c4, -30, "Ajuste", fecha).unwrap();
            assert_eq!(r4.saldo_final, -10);
            assert_eq!(r4.vencen_en, None);
            let cli4 = obtener_cliente(&conn, c4).unwrap().unwrap();
            assert_eq!(cli4.saldo_puntos, -10);
            assert_eq!(cli4.vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn correccion_procesa_vencimiento_previo_antes_de_ajustar() {
        let (db, dir) = db_temporal("correccion_vencimiento_previo");
        {
            let conn = db.conn.lock().unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueño");
            let cliente_id =
                crear_cliente(&conn, "555-4301", "Vencido", "2026-01-01 09:00:00").unwrap();
            sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                100,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();

            let fecha = "2026-01-20 10:00:00";
            let res = corregir_puntos(
                &conn,
                Some(&dueno),
                cliente_id,
                25,
                "Ajuste tras vencimiento",
                fecha,
            )
            .unwrap();
            assert_eq!(res.saldo_final, 25);
            assert_eq!(res.ajuste, 25);
            assert_eq!(res.vencen_en.as_deref(), Some("2026-02-04 23:59:59"));
            assert_eq!(res.usuario, "Dueño");
            assert_eq!(res.fecha, fecha);

            let movimientos: Vec<(i64, String, i64, i64, String, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, tipo, puntos, saldo_despues, descripcion, usuario
                         FROM vyg_movimientos
                         WHERE cliente_id = ?1
                         ORDER BY id ASC",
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
                filas.filter_map(|f| f.ok()).collect()
            };
            assert_eq!(movimientos.len(), 3);
            assert_eq!(movimientos[0].1, "suma");
            assert_eq!(movimientos[1].1, "vencimiento");
            assert_eq!(movimientos[1].2, -100);
            assert_eq!(movimientos[1].3, 0);
            assert_eq!(movimientos[1].5, "Dueño");
            assert_eq!(movimientos[2].1, "correccion");
            assert_eq!(movimientos[2].2, 25);
            assert_eq!(movimientos[2].3, 25);
            assert_eq!(movimientos[2].4, "Corrección: Ajuste tras vencimiento");
            assert_eq!(movimientos[2].5, "Dueño");
            assert_eq!(movimientos[2].0, res.movimiento_id);
            assert!(movimientos[1].0 < movimientos[2].0);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 25);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-02-04 23:59:59"));
        }
        drop(db);
        limpiar(&dir);
    }
}
