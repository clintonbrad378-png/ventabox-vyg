//! Extracto mínimo de `src-tauri/src/sync.rs` de la app grande (Fase 1).
//!
//! El backend del gerente todavía no sincroniza (la sincronización por LAN /
//! Supabase es Fase 2), pero `commands/sales.rs` sí registra tombstones de
//! borrado para que, cuando el sync llegue, no se resuban filas eliminadas.
//! Se copian verbatim `TABLAS_CON_TOMBSTONE`, `registrar_tombstone` y
//! `registrar_tombstone_id`; el resto del módulo (HTTP con `ureq`, hilos,
//! configuración) queda fuera a propósito. Al portar el sync completo,
//! reemplazar este archivo por el original.

use rusqlite::{params, Connection};

/// Tablas cuyos borrados locales se propagan a la nube por clave concreta.
/// Nunca se reemplaza la tabla completa de ventas: eso borraría las ventas
/// registradas por otros equipos.
const TABLAS_CON_TOMBSTONE: [&str; 5] =
    ["sale_items", "sales", "movements", "waste", "day_closures"];

/// Registra un borrado local para que el próximo sync lo elimine también en
/// Supabase. Es idempotente: si ya había un tombstone para esa fila, se
/// conserva el original.
pub fn registrar_tombstone(conn: &Connection, tabla: &str, clave: &str) -> Result<(), String> {
    if !TABLAS_CON_TOMBSTONE.contains(&tabla) {
        return Err(format!("Tabla no válida para tombstone: {}", tabla));
    }
    let clave = clave.trim();
    if clave.is_empty() {
        return Err("La clave del tombstone no puede estar vacía".to_string());
    }
    conn.execute(
        "INSERT OR IGNORE INTO sync_tombstones (tabla, clave, created_at) VALUES (?1, ?2, ?3)",
        params![tabla, clave, chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn registrar_tombstone_id(conn: &Connection, tabla: &str, id: i64) -> Result<(), String> {
    registrar_tombstone(conn, tabla, &id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn_con_tombstones() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sync_tombstones (
                tabla TEXT NOT NULL,
                clave TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (tabla, clave)
            );",
        )
        .unwrap();
        conn
    }

    #[test]
    fn tombstone_id_es_idempotente() {
        let conn = conn_con_tombstones();
        registrar_tombstone_id(&conn, "sales", 7).unwrap();
        registrar_tombstone_id(&conn, "sales", 7).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_tombstones", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn tombstone_rechaza_tabla_no_permitida() {
        let conn = conn_con_tombstones();
        assert!(registrar_tombstone(&conn, "products", "1").is_err());
    }

    #[test]
    fn tombstone_rechaza_clave_vacia() {
        let conn = conn_con_tombstones();
        assert!(registrar_tombstone(&conn, "sales", "   ").is_err());
    }
}
