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

#[tauri::command]
pub fn crear_cliente(db: State<Database>, input: ClienteInput) -> Result<Cliente, String> {
    db.licencia.validar()?;
    let (nombre, limite) = validar(&input)?;
    let now = ahora();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO clientes (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?6)",
        rusqlite::params![
            nombre,
            limpiar_opcional(input.telefono),
            limpiar_opcional(input.direccion),
            limpiar_opcional(input.notas),
            limite,
            now,
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    drop(conn);
    obtener_cliente_por_id(&db, id)?.ok_or_else(|| "No se pudo leer el cliente creado".to_string())
}

fn obtener_cliente_por_id(db: &State<Database>, id: i64) -> Result<Option<Cliente>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql = format!("{} WHERE c.id = ?1", SELECT_CLIENTE);
    conn.query_row(&sql, rusqlite::params![id], leer_cliente_con_saldo)
        .optional()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn editar_cliente(db: State<Database>, id: i64, input: ClienteInput) -> Result<Cliente, String> {
    db.licencia.validar()?;
    let (nombre, limite) = validar(&input)?;
    let now = ahora();
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let cambiadas = conn
            .execute(
                "UPDATE clientes SET nombre=?1, telefono=?2, direccion=?3, notas=?4, limite_credito=?5, updated_at=?6
                 WHERE id=?7 AND activo=1",
                rusqlite::params![
                    nombre,
                    limpiar_opcional(input.telefono),
                    limpiar_opcional(input.direccion),
                    limpiar_opcional(input.notas),
                    limite,
                    now,
                    id,
                ],
            )
            .map_err(|e| e.to_string())?;
        if cambiadas == 0 {
            return Err("El cliente no existe o está inactivo".to_string());
        }
    }
    obtener_cliente_por_id(&db, id)?.ok_or_else(|| "No se pudo leer el cliente actualizado".to_string())
}

/// Elimina un cliente sin ventas; si tiene ventas asociadas solo se desactiva
/// para conservar el historial y los saldos.
#[tauri::command]
pub fn eliminar_cliente(db: State<Database>, id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let ventas: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sales WHERE cliente_id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if ventas > 0 {
        conn.execute(
            "UPDATE clientes SET activo=0, updated_at=?1 WHERE id=?2",
            rusqlite::params![ahora(), id],
        )
        .map_err(|e| e.to_string())?;
        Ok("Cliente desactivado (conserva su historial de ventas)".to_string())
    } else {
        conn.execute("DELETE FROM clientes WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;
        Ok("Cliente eliminado".to_string())
    }
}
