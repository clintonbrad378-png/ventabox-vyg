//! Clientes y cuenta corriente.
//!
//! Un cliente agrupa las ventas a crédito (fiados) por persona, con teléfono
//! para recordatorios y un límite de crédito opcional. El saldo pendiente se
//! calcula a partir de las ventas en estado `pendiente` menos lo ya abonado
//! (`sales.monto_pagado`), de modo que siempre coincide con Fiados.

use chrono::Local;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Cliente {
    pub id: i64,
    pub nombre: String,
    pub telefono: String,
    pub direccion: String,
    pub notas: String,
    pub limite_credito: f64,
    pub activo: bool,
    pub created_at: String,
    pub updated_at: String,
    pub saldo_pendiente: f64,
    pub num_pendientes: i64,
}

#[derive(Debug, Deserialize)]
pub struct ClienteInput {
    pub nombre: String,
    pub telefono: Option<String>,
    pub direccion: Option<String>,
    pub notas: Option<String>,
    pub limite_credito: Option<f64>,
}

fn ahora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn limpiar_opcional(v: Option<String>) -> String {
    v.unwrap_or_default().trim().to_string()
}

fn validar(input: &ClienteInput) -> Result<(String, f64), String> {
    let nombre = input.nombre.trim().to_string();
    if nombre.len() < 2 {
        return Err("El nombre del cliente debe tener al menos 2 caracteres".to_string());
    }
    if nombre.len() > 80 {
        return Err("El nombre del cliente no puede superar los 80 caracteres".to_string());
    }
    let limite = r2(input.limite_credito.unwrap_or(0.0).max(0.0));
    if !limite.is_finite() {
        return Err("El límite de crédito no es válido".to_string());
    }
    Ok((nombre, limite))
}

fn leer_cliente(row: &rusqlite::Row) -> rusqlite::Result<Cliente> {
    let activo: i64 = row.get(6)?;
    Ok(Cliente {
        id: row.get(0)?,
        nombre: row.get(1)?,
        telefono: row.get(2)?,
        direccion: row.get(3)?,
        notas: row.get(4)?,
        limite_credito: row.get(5)?,
        activo: activo != 0,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        saldo_pendiente: 0.0,
        num_pendientes: 0,
    })
}

const SELECT_CLIENTE: &str = "SELECT c.id, c.nombre, COALESCE(c.telefono,''), COALESCE(c.direccion,''),
        COALESCE(c.notas,''), COALESCE(c.limite_credito,0), c.activo, c.created_at, c.updated_at,
        COALESCE((SELECT SUM(s.total - COALESCE(s.monto_pagado,0)) FROM sales s
                  WHERE COALESCE(s.estado,'completada')='pendiente'
                    AND (s.cliente_id = c.id OR (s.cliente_id IS NULL AND lower(COALESCE(s.cliente,'')) = lower(c.nombre))
                    )), 0) AS saldo,
        (SELECT COUNT(*) FROM sales s
         WHERE COALESCE(s.estado,'completada')='pendiente'
           AND (s.cliente_id = c.id OR (s.cliente_id IS NULL AND lower(COALESCE(s.cliente,'')) = lower(c.nombre))
           )) AS pendientes
    FROM clientes c";

fn leer_cliente_con_saldo(row: &rusqlite::Row) -> rusqlite::Result<Cliente> {
    let mut cli = leer_cliente(row)?;
    cli.saldo_pendiente = r2(row.get(9)?);
    cli.num_pendientes = row.get(10)?;
    Ok(cli)
}

/// Lista los clientes activos con su saldo pendiente (fiado).
#[tauri::command]
pub fn listar_clientes(db: State<Database>) -> Result<Vec<Cliente>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql = format!("{} WHERE c.activo = 1 ORDER BY c.nombre COLLATE NOCASE", SELECT_CLIENTE);
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], leer_cliente_con_saldo)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Lógica sincrónica de creación (usada por el comando y tests).
/// Rechaza nombres duplicados sin distinguir mayúsculas/minúsculas.
pub(crate) fn crear_cliente_inner(db: &Database, input: &ClienteInput) -> Result<Cliente, String> {
    let (nombre, limite) = validar(input)?;
    let now = ahora();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM clientes WHERE LOWER(nombre)=LOWER(?1)",
            rusqlite::params![nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un cliente con ese nombre".to_string());
    }
    conn.execute(
        "INSERT INTO clientes (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)",
        rusqlite::params![
            nombre,
            limpiar_opcional(input.telefono.clone()),
            limpiar_opcional(input.direccion.clone()),
            limpiar_opcional(input.notas.clone()),
            limite,
            now,
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    drop(conn);
    obtener_cliente_por_id(db, id)?.ok_or_else(|| "No se pudo leer el cliente creado".to_string())
}

#[tauri::command(async)]
pub async fn crear_cliente(db: State<'_, Database>, input: ClienteInput) -> Result<Cliente, String> {
    db.licencia.validar()?;
    crear_cliente_inner(&db, &input)
}

fn obtener_cliente_por_id(db: &Database, id: i64) -> Result<Option<Cliente>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql = format!("{} WHERE c.id = ?1", SELECT_CLIENTE);
    conn.query_row(&sql, rusqlite::params![id], leer_cliente_con_saldo)
        .optional()
        .map_err(|e| e.to_string())
}

/// Lógica sincrónica de edición (usada por el comando y tests).
/// Rechaza nombres duplicados (case-insensitive) excluyendo el propio id.
pub(crate) fn editar_cliente_inner(
    db: &Database,
    id: i64,
    input: &ClienteInput,
) -> Result<Cliente, String> {
    let (nombre, limite) = validar(input)?;
    let now = ahora();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    // Nombre duplicado de otro cliente (case-insensitive), excluyendo a sí mismo.
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM clientes WHERE LOWER(nombre)=LOWER(?1) AND id<>?2",
            rusqlite::params![nombre, id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un cliente con ese nombre".to_string());
    }
    let cambiadas = conn
        .execute(
            "UPDATE clientes SET nombre=?1, telefono=?2, direccion=?3, notas=?4, limite_credito=?5, updated_at=?6
             WHERE id=?7 AND activo=1",
            rusqlite::params![
                nombre,
                limpiar_opcional(input.telefono.clone()),
                limpiar_opcional(input.direccion.clone()),
                limpiar_opcional(input.notas.clone()),
                limite,
                now,
                id,
            ],
        )
        .map_err(|e| e.to_string())?;
    if cambiadas == 0 {
        return Err("El cliente no existe o está inactivo".to_string());
    }
    drop(conn);
    obtener_cliente_por_id(db, id)?.ok_or_else(|| "No se pudo leer el cliente actualizado".to_string())
}

#[tauri::command(async)]
pub async fn editar_cliente(db: State<'_, Database>, id: i64, input: ClienteInput) -> Result<Cliente, String> {
    db.licencia.validar()?;
    editar_cliente_inner(&db, id, &input)
}

/// Lógica sincrónica de eliminación (usada por el comando y tests).
///
/// Cuenta ventas vinculadas por `cliente_id` y por nombre legacy
/// (`cliente_id IS NULL` o `cliente = nombre`). No borra físicamente si hay
/// deuda pendiente (mayor a 0.005) ni si hay ventas asociadas: en esos casos
/// solo se desactiva.
pub(crate) fn eliminar_cliente_inner(db: &Database, id: i64) -> Result<String, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM clientes WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        return Err("El cliente no existe".to_string());
    }
    let nombre: String = conn
        .query_row(
            "SELECT nombre FROM clientes WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Ventas vinculadas por cliente_id o por nombre legacy.
    let ventas: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sales s
             WHERE s.cliente_id = ?1
                OR (s.cliente_id IS NULL AND lower(COALESCE(s.cliente,'')) = lower(?2))",
            rusqlite::params![id, nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    // Deuda pendiente de las mismas ventas (estado pendiente, total menos abonado).
    let deuda: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(s.total - COALESCE(s.monto_pagado,0)), 0)
             FROM sales s
             WHERE COALESCE(s.estado,'completada') = 'pendiente'
               AND (s.cliente_id = ?1
                    OR (s.cliente_id IS NULL AND lower(COALESCE(s.cliente,'')) = lower(?2)))",
            rusqlite::params![id, nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    let deuda = r2(deuda);
    if deuda > 0.005 {
        conn.execute(
            "UPDATE clientes SET activo=0, updated_at=?1 WHERE id=?2",
            rusqlite::params![ahora(), id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(format!(
            "Cliente desactivado (tiene una deuda pendiente de ${:.2}).",
            deuda
        ));
    }
    if ventas > 0 {
        conn.execute(
            "UPDATE clientes SET activo=0, updated_at=?1 WHERE id=?2",
            rusqlite::params![ahora(), id],
        )
        .map_err(|e| e.to_string())?;
        return Ok("Cliente desactivado (conserva su historial de ventas).".to_string());
    }
    let borrados = conn
        .execute("DELETE FROM clientes WHERE id=?1", rusqlite::params![id])
        .map_err(|e| e.to_string())?;
    if borrados == 0 {
        return Err("El cliente no existe".to_string());
    }
    Ok("Cliente eliminado".to_string())
}

#[tauri::command(async)]
pub async fn eliminar_cliente(db: State<'_, Database>, id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    eliminar_cliente_inner(&db, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_clientes(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_cli_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    fn insertar_cliente(db: &Database, nombre: &str) -> i64 {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO clientes (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
             VALUES (?1, '', '', '', 0, 1, ?2, ?2)",
            rusqlite::params![nombre, ahora()],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn insertar_venta(
        db: &Database,
        cliente_id: Option<i64>,
        cliente_nombre: &str,
        total: f64,
        estado: &str,
        monto_pagado: f64,
    ) {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sales (total, monto_pagado, cliente_id, cliente, estado, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, '2026-01-01 10:00:00')",
            rusqlite::params![total, monto_pagado, cliente_id, cliente_nombre, estado],
        )
        .unwrap();
    }

    #[test]
    fn crear_cliente_rechaza_nombre_duplicado_case_insensitive() {
        let (db, dir) = db_clientes("dup_crear");
        insertar_cliente(&db, "Juan Perez");
        let input = ClienteInput {
            nombre: "JUAN PEREZ".to_string(),
            telefono: None,
            direccion: None,
            notas: None,
            limite_credito: None,
        };
        let res = crear_cliente_inner(&db, &input);
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Ya existe un cliente con ese nombre"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn editar_cliente_rechaza_nombre_duplicado_de_otro() {
        let (db, dir) = db_clientes("dup_editar");
        let _ana = insertar_cliente(&db, "Ana Lopez");
        let beto = insertar_cliente(&db, "Beto Ruiz");
        let input = ClienteInput {
            nombre: "ANA LOPEZ".to_string(),
            telefono: None,
            direccion: None,
            notas: None,
            limite_credito: None,
        };
        let res = editar_cliente_inner(&db, beto, &input);
        assert!(res.is_err());
        assert!(res.unwrap_err().contains("Ya existe un cliente con ese nombre"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn editar_cliente_permite_mantener_mismo_nombre() {
        let (db, dir) = db_clientes("mismo_nombre");
        let beto = insertar_cliente(&db, "Beto Ruiz");
        let input = ClienteInput {
            nombre: "Beto Ruiz".to_string(),
            telefono: None,
            direccion: None,
            notas: None,
            limite_credito: None,
        };
        assert!(editar_cliente_inner(&db, beto, &input).is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_cliente_sin_ventas_borra_fisicamente() {
        let (db, dir) = db_clientes("borra");
        let id = insertar_cliente(&db, "Solo");
        assert_eq!(
            eliminar_cliente_inner(&db, id),
            Ok("Cliente eliminado".to_string())
        );
        let conn = db.conn.lock().unwrap();
        let existe: i64 = conn
            .query_row("SELECT COUNT(*) FROM clientes WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert_eq!(existe, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_cliente_con_ventas_se_desactiva() {
        let (db, dir) = db_clientes("venta_desactiva");
        let id = insertar_cliente(&db, "Con Venta");
        insertar_venta(&db, Some(id), "Con Venta", 100.0, "completada", 100.0);
        assert_eq!(
            eliminar_cliente_inner(&db, id),
            Ok("Cliente desactivado (conserva su historial de ventas).".to_string())
        );
        let conn = db.conn.lock().unwrap();
        let activo: i64 = conn
            .query_row("SELECT activo FROM clientes WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert_eq!(activo, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_cliente_con_deuda_pendiente_se_desactiva_y_no_borra() {
        let (db, dir) = db_clientes("deuda");
        let id = insertar_cliente(&db, "Deudor");
        insertar_venta(&db, Some(id), "Deudor", 100.0, "pendiente", 0.0);
        let res = eliminar_cliente_inner(&db, id);
        assert!(res.is_ok());
        assert!(res.unwrap().contains("deuda pendiente"));
        let conn = db.conn.lock().unwrap();
        let activo: i64 = conn
            .query_row("SELECT activo FROM clientes WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert_eq!(activo, 0);
        let existe: i64 = conn
            .query_row("SELECT COUNT(*) FROM clientes WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert_eq!(existe, 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_cliente_venta_legacy_por_nombre_se_desactiva() {
        let (db, dir) = db_clientes("legacy_nombre");
        let id = insertar_cliente(&db, "Maria Gomez");
        // Venta legacy (cliente_id NULL, cliente=nombre), completada y pagada: sin deuda.
        insertar_venta(&db, None, "Maria Gomez", 50.0, "completada", 50.0);
        assert_eq!(
            eliminar_cliente_inner(&db, id),
            Ok("Cliente desactivado (conserva su historial de ventas).".to_string())
        );
        let conn = db.conn.lock().unwrap();
        let activo: i64 = conn
            .query_row("SELECT activo FROM clientes WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert_eq!(activo, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_cliente_no_existe_devuelve_error() {
        let (db, dir) = db_clientes("noexiste");
        assert!(eliminar_cliente_inner(&db, 999999).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
