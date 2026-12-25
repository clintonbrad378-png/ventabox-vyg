//! Migraciones propias del módulo «Vuelve y gana».
//!
//! Usan su propio control (`vyg_migraciones`) y su propia numeración; no
//! tocan `schema_migrations` (que sigue en la v39). Cada versión se aplica
//! dentro de una transacción atómica: si algo falla no queda marcada y se
//! reintenta en el siguiente arranque. Las tablas `vyg_` no llevan claves
//! foráneas hacia `sales` ni hacia tablas existentes para no bloquear los
//! borrados/limpiezas de historial.

use rusqlite::{Connection, Result};

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Aplica las migraciones pendientes del módulo. Idempotente: si ya está la
/// versión 1 no hace nada (no re-siembra premios ni configuración).
pub(crate) fn migrar(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vyg_migraciones (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL
        );",
    )?;

    let version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM vyg_migraciones",
        [],
        |row| row.get(0),
    )?;

    if version < 1 {
        // Transacción atómica: si la aplicación de v1 falla, el `Transaction`
        // hace rollback al salir por error y la versión no queda marcada.
        let tx = conn.unchecked_transaction()?;
        aplicar_v1(&tx)?;
        tx.execute(
            "INSERT INTO vyg_migraciones (version, applied_at) VALUES (1, ?1)",
            rusqlite::params![ahora()],
        )?;
        tx.commit()?;
    }

    Ok(())
}

fn aplicar_v1(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS vyg_clientes (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            telefono TEXT NOT NULL,
            nombre TEXT NOT NULL,
            saldo_puntos INTEGER NOT NULL DEFAULT 0,
            vencen_en TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_vyg_clientes_telefono
            ON vyg_clientes(telefono);

        CREATE TABLE IF NOT EXISTS vyg_movimientos (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            cliente_id INTEGER NOT NULL,
            venta_id INTEGER,
            tipo TEXT NOT NULL CHECK (tipo IN ('suma','canje','vencimiento','reversion','correccion')),
            puntos INTEGER NOT NULL,
            saldo_despues INTEGER NOT NULL DEFAULT 0,
            descripcion TEXT NOT NULL DEFAULT '',
            usuario TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        CREATE UNIQUE INDEX IF NOT EXISTS idx_vyg_movimientos_venta_tipo
            ON vyg_movimientos(venta_id, tipo);
        CREATE INDEX IF NOT EXISTS idx_vyg_movimientos_cliente
            ON vyg_movimientos(cliente_id);

        CREATE TABLE IF NOT EXISTS vyg_productos_sin_puntos (
            producto_id INTEGER PRIMARY KEY,
            creado_por TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS vyg_premios (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            nombre TEXT NOT NULL,
            puntos INTEGER NOT NULL UNIQUE,
            costo_maximo REAL NOT NULL,
            activo INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS vyg_avisos (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            cliente_id INTEGER NOT NULL,
            venta_id INTEGER,
            tipo TEXT NOT NULL DEFAULT 'revision',
            descripcion TEXT NOT NULL,
            puntos_revertidos INTEGER NOT NULL DEFAULT 0,
            premio_canjeado TEXT NOT NULL DEFAULT '',
            saldo_actual INTEGER NOT NULL DEFAULT 0,
            estado TEXT NOT NULL DEFAULT 'pendiente',
            usuario TEXT NOT NULL,
            resuelto_por TEXT NOT NULL DEFAULT '',
            resolucion TEXT NOT NULL DEFAULT '',
            created_at TEXT NOT NULL,
            resuelto_en TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_vyg_avisos_cliente
            ON vyg_avisos(cliente_id);
        CREATE INDEX IF NOT EXISTS idx_vyg_avisos_estado
            ON vyg_avisos(estado);",
    )?;

    let fecha = ahora();

    // Prueba piloto: solo el premio de 100 puntos arranca activo.
    for (nombre, puntos, costo_maximo, activo) in [
        ("Premio 100", 100_i64, 100.0_f64, 1_i64),
        ("Premio 250", 250, 250.0, 0),
        ("Premio 500", 500, 500.0, 0),
    ] {
        conn.execute(
            "INSERT OR IGNORE INTO vyg_premios
                (nombre, puntos, costo_maximo, activo, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![nombre, puntos, costo_maximo, activo, fecha],
        )?;
    }

    // Configuración del módulo en la tabla existente `app_config`.
    // `INSERT OR IGNORE`: no pisa valores que el dueño ya haya cambiado.
    for (clave, valor) in [
        ("vyg_modulo_activo", "false"),
        ("vyg_modulo_nombre", "Vuelve y gana"),
        ("vyg_fecha_activacion", ""),
        ("vyg_porcentaje_perdida", "25"),
    ] {
        conn.execute(
            "INSERT OR IGNORE INTO app_config (key, value) VALUES (?1, ?2)",
            rusqlite::params![clave, valor],
        )?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_mig_{}_{}",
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

    fn tabla_existe(conn: &Connection, tabla: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            rusqlite::params![tabla],
            |row| row.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false)
    }

    fn indice_existe(conn: &Connection, indice: &str) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name=?1",
            rusqlite::params![indice],
            |row| row.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .unwrap_or(false)
    }

    fn columnas_indice(conn: &Connection, indice: &str) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM pragma_index_info(?1) ORDER BY seqno")
            .unwrap();
        let filas = stmt
            .query_map(rusqlite::params![indice], |row| row.get::<_, String>(0))
            .unwrap();
        filas.filter_map(|r| r.ok()).collect()
    }

    #[test]
    fn migracion_v1_sobre_base_con_datos_conserva_todo_y_siembra_vyg() {
        let (db, dir) = db_temporal("copia_datos");
        {
            let conn = db.conn.lock().unwrap();
            // Datos existentes de la app (como en una base ya instalada, sin VYG).
            let fecha = "2026-01-01 10:00:00";
            conn.execute(
                "INSERT INTO products (nombre, descripcion, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Arroz', 'Grano', 100.0, 10, 'Unidades', 1, ?1, ?1)",
                rusqlite::params![fecha],
            )
            .unwrap();
            let producto_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO clientes (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
                 VALUES ('Cliente Previo', '555-0000', '', '', 0, 1, ?1, ?1)",
                rusqlite::params![fecha],
            )
            .unwrap();
            let cliente_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO sales (total, dependiente, modo_pago, estado, cliente, cliente_id, monto_pagado, created_at)
                 VALUES (100.0, 'Juan', 'efectivo', 'completada', 'Cliente Previo', ?1, 100.0, ?2)",
                rusqlite::params![cliente_id, fecha],
            )
            .unwrap();
            let venta_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal)
                 VALUES (?1, ?2, 1, 100.0, 100.0)",
                rusqlite::params![venta_id, producto_id],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_config (key, value) VALUES ('business_name', 'Bodega Central')",
                [],
            )
            .unwrap();

            // Simula una base anterior a VYG: sin tablas ni claves vyg_*.
            conn.execute_batch(
                "DROP TABLE IF EXISTS vyg_avisos;
                 DROP TABLE IF EXISTS vyg_premios;
                 DROP TABLE IF EXISTS vyg_productos_sin_puntos;
                 DROP TABLE IF EXISTS vyg_movimientos;
                 DROP TABLE IF EXISTS vyg_clientes;
                 DROP TABLE IF EXISTS vyg_migraciones;
                 DELETE FROM app_config WHERE key LIKE 'vyg_%';",
            )
            .unwrap();
            assert!(!tabla_existe(&conn, "vyg_clientes"));
        }
        drop(db);

        // Reabrir: se ejecuta la migración v1 igual que al arrancar la app.
        let db2 = Database::new(dir.clone()).unwrap();
        {
            let conn = db2.conn.lock().unwrap();
            let fecha = "2026-01-01 10:00:00";

            // Datos existentes intactos.
            let nombre_producto: String = conn
                .query_row("SELECT nombre FROM products WHERE id=1", [], |r| r.get(0))
                .unwrap();
            assert_eq!(nombre_producto, "Arroz");
            let nombre_cliente: String = conn
                .query_row("SELECT nombre FROM clientes WHERE id=1", [], |r| r.get(0))
                .unwrap();
            assert_eq!(nombre_cliente, "Cliente Previo");
            let total_venta: f64 = conn
                .query_row("SELECT total FROM sales WHERE id=1", [], |r| r.get(0))
                .unwrap();
            assert_eq!(total_venta, 100.0);
            let items: i64 = conn
                .query_row("SELECT COUNT(*) FROM sale_items", [], |r| r.get(0))
                .unwrap();
            assert_eq!(items, 1);
            let negocio: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='business_name'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(negocio, "Bodega Central");

            // Tablas vyg_ creadas.
            for tabla in [
                "vyg_migraciones",
                "vyg_clientes",
                "vyg_movimientos",
                "vyg_productos_sin_puntos",
                "vyg_premios",
                "vyg_avisos",
            ] {
                assert!(tabla_existe(&conn, tabla), "falta tabla {tabla}");
            }

            // Control propio en versión 1; schema_migrations sigue en 39.
            let version_vyg: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM vyg_migraciones",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(version_vyg, 1);
            let version_esquema: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(version_esquema, 39);
            let applied_at: String = conn
                .query_row(
                    "SELECT applied_at FROM vyg_migraciones WHERE version=1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(!applied_at.is_empty());

            // Premios iniciales de la prueba piloto.
            let premios: Vec<(String, i64, f64, i64)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT nombre, puntos, costo_maximo, activo
                         FROM vyg_premios ORDER BY puntos",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                    .unwrap();
                filas.filter_map(|r| r.ok()).collect()
            };
            assert_eq!(
                premios,
                vec![
                    ("Premio 100".to_string(), 100, 100.0, 1),
                    ("Premio 250".to_string(), 250, 250.0, 0),
                    ("Premio 500".to_string(), 500, 500.0, 0),
                ]
            );

            // Configuración por defecto en app_config.
            let config: Vec<(String, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT key, value FROM app_config
                         WHERE key LIKE 'vyg_%' ORDER BY key",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .unwrap();
                filas.filter_map(|r| r.ok()).collect()
            };
            assert_eq!(
                config,
                vec![
                    ("vyg_fecha_activacion".to_string(), String::new()),
                    ("vyg_modulo_activo".to_string(), "false".to_string()),
                    ("vyg_modulo_nombre".to_string(), "Vuelve y gana".to_string()),
                    ("vyg_porcentaje_perdida".to_string(), "25".to_string()),
                ]
            );

            // Índices únicos presentes y sobre las columnas esperadas.
            assert!(indice_existe(&conn, "idx_vyg_clientes_telefono"));
            assert_eq!(
                columnas_indice(&conn, "idx_vyg_clientes_telefono"),
                vec!["telefono".to_string()]
            );
            assert!(indice_existe(&conn, "idx_vyg_movimientos_venta_tipo"));
            assert_eq!(
                columnas_indice(&conn, "idx_vyg_movimientos_venta_tipo"),
                vec!["venta_id".to_string(), "tipo".to_string()]
            );

            // La fecha usada en la migración no altera datos previos.
            let created_producto: String = conn
                .query_row(
                    "SELECT created_at FROM products WHERE id=1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(created_producto, fecha);
        }
        drop(db2);
        limpiar(&dir);
    }

    #[test]
    fn reapertura_es_idempotente_y_no_pisa_config_ni_datos_vyg() {
        let (db, dir) = db_temporal("reapertura_idempotente");
        {
            let conn = db.conn.lock().unwrap();
            // Datos VYG creados por el uso normal.
            conn.execute(
                "INSERT INTO vyg_clientes (telefono, nombre, saldo_puntos, vencen_en, created_at, updated_at)
                 VALUES ('555-1111', 'Ana', 2, '2026-01-16 10:00:00', '2026-01-01 10:00:00', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            let cliente_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO vyg_movimientos (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                 VALUES (?1, 1, 'suma', 2, 2, 'Compra #1', 'Ana', '2026-01-01 10:00:00')",
                rusqlite::params![cliente_id],
            )
            .unwrap();
            // Configuración ya personalizada por el dueño.
            conn.execute(
                "UPDATE app_config SET value='Club VentaBox' WHERE key='vyg_modulo_nombre'",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE app_config SET value='true' WHERE key='vyg_modulo_activo'",
                [],
            )
            .unwrap();
            // Premio 250 activado y 500 eliminado manualmente.
            conn.execute(
                "UPDATE vyg_premios SET activo=1 WHERE puntos=250",
                [],
            )
            .unwrap();
            conn.execute("DELETE FROM vyg_premios WHERE puntos=500", [])
                .unwrap();
        }
        drop(db);

        // Reabrir varias veces: no se re-ejecuta la siembra ni se duplica nada.
        for _ in 0..2 {
            let db2 = Database::new(dir.clone()).unwrap();
            let conn = db2.conn.lock().unwrap();

            let versiones: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_migraciones", [], |r| r.get(0))
                .unwrap();
            assert_eq!(versiones, 1);

            let premios: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_premios", [], |r| r.get(0))
                .unwrap();
            assert_eq!(premios, 2, "no debe resembrar el premio eliminado");
            let activo_250: i64 = conn
                .query_row(
                    "SELECT activo FROM vyg_premios WHERE puntos=250",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(activo_250, 1);
            let existe_500: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_premios WHERE puntos=500",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(existe_500, 0);

            let nombre_modulo: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='vyg_modulo_nombre'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(nombre_modulo, "Club VentaBox");
            let activo: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='vyg_modulo_activo'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(activo, "true");

            let clientes: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_clientes", [], |r| r.get(0))
                .unwrap();
            assert_eq!(clientes, 1);
            let saldo: i64 = conn
                .query_row(
                    "SELECT saldo_puntos FROM vyg_clientes WHERE telefono='555-1111'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(saldo, 2);
            let movimientos: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_movimientos", [], |r| r.get(0))
                .unwrap();
            assert_eq!(movimientos, 1);
        }
        limpiar(&dir);
    }
}
