//! Clientes del módulo «Vuelve y gana» (tabla `vyg_clientes`), con teléfono
//! único. No lleva clave foránea hacia `clientes`: es una lista propia del
//! módulo para buscar o registrar al cliente desde la venta por su teléfono.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use super::puntos::normalizar_fecha;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ClienteVyg {
    pub id: i64,
    pub telefono: String,
    pub nombre: String,
    pub saldo_puntos: i64,
    pub vencen_en: Option<String>,
}

fn cliente_desde_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ClienteVyg> {
    Ok(ClienteVyg {
        id: row.get(0)?,
        telefono: row.get(1)?,
        nombre: row.get(2)?,
        saldo_puntos: row.get(3)?,
        vencen_en: row.get(4)?,
    })
}

/// Registra un cliente nuevo por teléfono único. Recorta espacios y rechaza
/// teléfono o nombre vacíos.
pub(crate) fn crear_cliente(
    conn: &Connection,
    telefono: &str,
    nombre: &str,
    fecha: &str,
) -> Result<i64, String> {
    let telefono = telefono.trim();
    let nombre = nombre.trim();
    if telefono.is_empty() {
        return Err("El teléfono es obligatorio".to_string());
    }
    if nombre.is_empty() {
        return Err("El nombre es obligatorio".to_string());
    }
    let fecha = normalizar_fecha(fecha)?;

    if buscar_cliente_por_telefono(conn, telefono)?.is_some() {
        return Err("Ya existe un cliente con ese teléfono".to_string());
    }

    match conn.execute(
        "INSERT INTO vyg_clientes
            (telefono, nombre, saldo_puntos, vencen_en, created_at, updated_at)
         VALUES (?1, ?2, 0, NULL, ?3, ?3)",
        rusqlite::params![telefono, nombre, fecha],
    ) {
        Ok(_) => Ok(conn.last_insert_rowid()),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err("Ya existe un cliente con ese teléfono".to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

pub(crate) fn buscar_cliente_por_telefono(
    conn: &Connection,
    telefono: &str,
) -> Result<Option<ClienteVyg>, String> {
    conn.query_row(
        "SELECT id, telefono, nombre, saldo_puntos, vencen_en
         FROM vyg_clientes WHERE telefono = ?1",
        rusqlite::params![telefono.trim()],
        cliente_desde_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

pub(crate) fn obtener_cliente(
    conn: &Connection,
    id: i64,
) -> Result<Option<ClienteVyg>, String> {
    conn.query_row(
        "SELECT id, telefono, nombre, saldo_puntos, vencen_en
         FROM vyg_clientes WHERE id = ?1",
        rusqlite::params![id],
        cliente_desde_row,
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Busca clientes por nombre (parcial, LIKE %texto%).
pub(crate) fn buscar_clientes_por_nombre(
    conn: &Connection,
    texto: &str,
) -> Result<Vec<ClienteVyg>, String> {
    let patron = format!("%{}%", texto.trim());
    let mut stmt = conn
        .prepare(
            "SELECT id, telefono, nombre, saldo_puntos, vencen_en
             FROM vyg_clientes
             WHERE nombre LIKE ?1
             ORDER BY nombre ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![patron], cliente_desde_row)
        .map_err(|e| e.to_string())?;
    let mut clientes = Vec::new();
    for fila in filas {
        clientes.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(clientes)
}

/// Edita teléfono y nombre de un cliente, validando unicidad del teléfono.
pub(crate) fn editar_cliente(
    conn: &Connection,
    id: i64,
    telefono: &str,
    nombre: &str,
    fecha: &str,
) -> Result<(), String> {
    let telefono = telefono.trim();
    let nombre = nombre.trim();
    if telefono.is_empty() {
        return Err("El teléfono es obligatorio".to_string());
    }
    if nombre.is_empty() {
        return Err("El nombre es obligatorio".to_string());
    }
    let fecha = normalizar_fecha(fecha)?;

    let actual = obtener_cliente(conn, id)?.ok_or_else(|| "Cliente no encontrado".to_string())?;
    if actual.telefono != telefono {
        if buscar_cliente_por_telefono(conn, telefono)?.is_some() {
            return Err("Ya existe un cliente con ese teléfono".to_string());
        }
    }

    match conn.execute(
        "UPDATE vyg_clientes SET telefono=?1, nombre=?2, updated_at=?3 WHERE id=?4",
        rusqlite::params![telefono, nombre, fecha, id],
    ) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            Err("Ya existe un cliente con ese teléfono".to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Lista todos los clientes del módulo ordenados por nombre (desempate por id).
pub(crate) fn listar_clientes(conn: &Connection) -> Result<Vec<ClienteVyg>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, telefono, nombre, saldo_puntos, vencen_en
             FROM vyg_clientes
             ORDER BY nombre ASC, id ASC",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], cliente_desde_row)
        .map_err(|e| e.to_string())?;
    let mut clientes = Vec::new();
    for fila in filas {
        clientes.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(clientes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_cli_{}_{}",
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

    #[test]
    fn telefono_unico_rechaza_duplicados_y_conserva_el_primero() {
        let (db, dir) = db_temporal("telefono_unico");
        {
            let conn = db.conn.lock().unwrap();
            let id = crear_cliente(&conn, " 555-0101 ", " Ana Pérez ", "2026-01-01 10:00:00")
                .unwrap();

            let error = crear_cliente(
                &conn,
                "555-0101",
                "Otro Nombre",
                "2026-01-02 10:00:00",
            )
            .unwrap_err();
            assert_eq!(error, "Ya existe un cliente con ese teléfono");

            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_clientes", [], |r| r.get(0))
                .unwrap();
            assert_eq!(total, 1, "el duplicado no debe insertarse");

            let cliente = buscar_cliente_por_telefono(&conn, "555-0101")
                .unwrap()
                .expect("el cliente debe existir");
            assert_eq!(cliente.id, id);
            assert_eq!(cliente.telefono, "555-0101");
            assert_eq!(cliente.nombre, "Ana Pérez");
            assert_eq!(cliente.saldo_puntos, 0);
            assert_eq!(cliente.vencen_en, None);
            assert_eq!(obtener_cliente(&conn, id).unwrap(), Some(cliente));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn crear_cliente_valida_campos_y_busca_inexistentes() {
        let (db, dir) = db_temporal("validaciones");
        {
            let conn = db.conn.lock().unwrap();
            assert!(crear_cliente(&conn, "   ", "Ana", "2026-01-01 10:00:00").is_err());
            assert!(crear_cliente(&conn, "555", "   ", "2026-01-01 10:00:00").is_err());
            assert!(crear_cliente(&conn, "555", "Ana", "2026-01-01").is_err());

            let id = crear_cliente(&conn, "555-0202", "Luis", "2026-01-01 10:00:00").unwrap();
            assert_eq!(buscar_cliente_por_telefono(&conn, "555-9999").unwrap(), None);
            assert_eq!(obtener_cliente(&conn, id + 99).unwrap(), None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn listar_clientes_ordena_por_nombre_con_desempate_por_id() {
        let (db, dir) = db_temporal("listar_orden");
        {
            let conn = db.conn.lock().unwrap();
            assert!(listar_clientes(&conn).unwrap().is_empty());

            let id_b = crear_cliente(&conn, "555-0301", "Beatriz", "2026-01-01 10:00:00").unwrap();
            let id_a1 = crear_cliente(&conn, "555-0302", "Ana", "2026-01-01 10:01:00").unwrap();
            let id_c = crear_cliente(&conn, "555-0303", "Carlos", "2026-01-01 10:02:00").unwrap();
            let id_a2 = crear_cliente(&conn, "555-0304", "Ana", "2026-01-01 10:03:00").unwrap();

            let clientes = listar_clientes(&conn).unwrap();
            let ids: Vec<i64> = clientes.iter().map(|c| c.id).collect();
            assert_eq!(ids, vec![id_a1, id_a2, id_b, id_c]);
            assert_eq!(clientes[0].nombre, "Ana");
            assert_eq!(clientes[0].telefono, "555-0302");
            assert_eq!(clientes[0].saldo_puntos, 0);
            assert_eq!(clientes[0].vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }
}
