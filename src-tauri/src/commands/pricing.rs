//! Ponderación del precio de costo de productos.
//!
//! Cada vez que el costo de un producto cambia (editar el producto, entrada
//! de mercancía con costo nuevo, compra a distribuidor) se guarda una
//! "observación" en `price_history` con el costo visto y la cantidad asociada.
//!
//! Si la ponderación está activada (opcional, configurable desde
//! Configuración), el costo vigente del producto no es el último visto sino
//! el promedio de todo su historial:
//! - modo "simple": promedio aritmético de todos los costos observados.
//! - modo "ponderado": promedio pesado por la cantidad de cada observación
//!   (Σ costo·cantidad / Σ cantidad), el clásico "costo promedio ponderado".
//!
//! Con la ponderación desactivada se conserva el comportamiento anterior
//! (el costo vigente es el último registrado).

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;
use crate::util::r2;

pub const MODO_SIMPLE: &str = "simple";
pub const MODO_PONDERADO: &str = "ponderado";

fn config_str(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        rusqlite::params![key],
        |row| row.get(0),
    )
    .ok()
}

fn get_modo(conn: &rusqlite::Connection) -> String {
    let val = config_str(conn, "ponderar_costo_modo");
    match val.as_deref() {
        Some(MODO_PONDERADO) => MODO_PONDERADO.to_string(),
        _ => MODO_SIMPLE.to_string(),
    }
}

pub fn ponderacion_activa(conn: &rusqlite::Connection) -> bool {
    config_str(conn, "ponderar_costo")
        .map(|v| v == "true")
        .unwrap_or(false)
}

#[derive(Debug, Serialize)]
pub struct PonderacionConfig {
    pub activa: bool,
    pub modo: String,
}

#[tauri::command]
pub fn get_ponderar_costo(db: State<Database>) -> Result<PonderacionConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(PonderacionConfig {
        activa: ponderacion_activa(&conn),
        modo: get_modo(&conn),
    })
}

#[tauri::command]
pub fn set_ponderar_costo(db: State<Database>, activa: bool, modo: String) -> Result<(), String> {
    db.licencia.validar()?;
    let modo = modo.trim();
    if modo != MODO_SIMPLE && modo != MODO_PONDERADO {
        return Err(
            "Modo inválido. Debe ser 'simple' o 'ponderado'".to_string(),
        );
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let estado = if activa { "true" } else { "false" };
    tx.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('ponderar_costo', ?1)",
        rusqlite::params![estado],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('ponderar_costo_modo', ?1)",
        rusqlite::params![modo],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

/// Registra una observación de costo (compra/entrada/edición) en el
/// historial del producto. Se llama SIEMPRE (la ponderación opcional solo
/// decide cuál costo queda vigente), así que al activar la opción el
/// promedio se calcula con datos ya existentes.
pub fn registrar_observacion_costo(
    conn: &rusqlite::Connection,
    product_id: i64,
    precio: f64,
    cantidad: f64,
    now: &str,
) -> Result<(), String> {
    if !(precio.is_finite()) || precio <= 0.0 {
        return Ok(()); // costo vacío/nulo/cero: no se observa
    }
    let cantidad = if cantidad.is_finite() && cantidad > 0.0 { cantidad } else { 1.0 };
    conn.execute(
        "INSERT INTO price_history (product_id, precio, cantidad, created_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![product_id, r2(precio), r2(cantidad), now],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Calcula el costo ponderado según el modo configurado.
/// Devuelve `None` si no hay observaciones para el producto.
pub fn costo_promedio(conn: &rusqlite::Connection, product_id: i64) -> Result<Option<f64>, String> {
    let modo = get_modo(conn);
    if modo == MODO_PONDERADO {
        let (suma, total_cant): (f64, f64) = conn.query_row(
            "SELECT COALESCE(SUM(precio*cantidad), 0), COALESCE(SUM(cantidad), 0)
             FROM price_history WHERE product_id=?1 AND precio > 0",
            rusqlite::params![product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
        if total_cant <= 0.0 {
            return Ok(None);
        }
        Ok(Some(r2(suma / total_cant)))
    } else {
        let (promedio, observaciones): (f64, i64) = conn.query_row(
            "SELECT COALESCE(AVG(precio), 0), COUNT(*) FROM price_history WHERE product_id=?1 AND precio > 0",
            rusqlite::params![product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|e| e.to_string())?;
        if observaciones == 0 {
            return Ok(None);
        }
        Ok(Some(r2(promedio)))
    }
}

/// Si la ponderación está activada recalcula el costo del producto a partir
/// de su historial y actualiza `products.precio_unitario`. Devuelve el costo
/// final aplicado (o el vigente si la opción está desactivada).
pub fn aplicar_ponderacion(
    conn: &rusqlite::Connection,
    product_id: i64,
    now: &str,
) -> Result<f64, String> {
    let vigente: f64 = conn
        .query_row(
            "SELECT precio_unitario FROM products WHERE id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if !ponderacion_activa(conn) {
        return Ok(vigente);
    }
    match costo_promedio(conn, product_id)? {
        Some(promedio) => {
            if (promedio - vigente).abs() > f64::EPSILON {
                conn.execute(
                    "UPDATE products SET precio_unitario=?1, updated_at=?2 WHERE id=?3",
                    rusqlite::params![promedio, now, product_id],
                )
                .map_err(|e| e.to_string())?;
                let nombre: String = conn
                    .query_row(
                        "SELECT nombre FROM products WHERE id=?1",
                        rusqlite::params![product_id],
                        |row| row.get(0),
                    )
                    .unwrap_or_else(|_| format!("producto #{}", product_id));
                let observations: i64 = conn
                    .query_row(
                        "SELECT COUNT(*) FROM price_history WHERE product_id=?1",
                        rusqlite::params![product_id],
                        |row| row.get(0),
                    )
                    .unwrap_or(0);
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, created_at)
                     VALUES ('costo_ponderado', ?1, ?2, ?3)",
                    rusqlite::params![
                        format!(
                            "Ponderación de costo de '{}': costo último ${:.2} → promedio ${:.2} ({} observaciones)",
                            nombre,
                            vigente,
                            promedio,
                            observations
                        ),
                        product_id,
                        now
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(promedio)
        }
        None => Ok(vigente),
    }
}

#[derive(Debug, Serialize)]
pub struct RecalcularResultado {
    pub productos_actualizados: i64,
    pub sin_historial: i64,
}

/// Aplica la ponderación a todos los productos activos con historial de
/// costos (útil tras activar la opción o cambiar de modo).
#[tauri::command]
pub fn recalcular_costos_ponderados(db: State<Database>) -> Result<RecalcularResultado, String> {
    db.licencia.validar()?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        if !ponderacion_activa(conn) {
            return Err(
                "La ponderación está desactivada. Actívala antes de recalcular los costos."
                    .to_string(),
            );
        }
        let ids: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT DISTINCT h.product_id FROM price_history h
                     JOIN products p ON p.id = h.product_id AND p.activo = 1
                     WHERE h.precio > 0",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt.query_map([], |row| row.get(0)).map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };
        let activos: i64 = conn
            .query_row("SELECT COUNT(*) FROM products WHERE activo=1", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        let sin_historial = activos - ids.len() as i64;
        let mut actualizados = 0i64;
        for id in ids {
            let antes: f64 = conn
                .query_row(
                    "SELECT precio_unitario FROM products WHERE id=?1",
                    rusqlite::params![id],
                    |row| row.get(0),
                )
                .unwrap_or(0.0);
            let despues = aplicar_ponderacion(conn, id, &now)?;
            if (despues - antes).abs() > f64::EPSILON {
                actualizados += 1;
            }
        }
        Ok(RecalcularResultado {
            productos_actualizados: actualizados,
            sin_historial,
        })
    })
}

#[derive(Debug, Serialize)]
pub struct ObservacionCosto {
    pub precio: f64,
    pub cantidad: f64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct HistorialInput {
    pub product_id: i64,
}

/// Historial de costos de un producto (últimos 50 registros).
#[tauri::command]
pub fn historial_costos(db: State<Database>, input: HistorialInput) -> Result<Vec<ObservacionCosto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT precio, cantidad, created_at FROM price_history
             WHERE product_id=?1 AND precio > 0 ORDER BY id DESC LIMIT 50",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(rusqlite::params![input.product_id], |row| {
            Ok(ObservacionCosto {
                precio: row.get(0)?,
                cantidad: row.get(1)?,
                created_at: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn_mem() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE products (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                precio_unitario REAL NOT NULL,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE price_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL,
                precio REAL NOT NULL,
                cantidad REAL NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );
            CREATE TABLE movements (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tipo TEXT NOT NULL,
                descripcion TEXT NOT NULL,
                product_id INTEGER,
                created_at TEXT NOT NULL
            );
            CREATE TABLE app_config (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        conn
    }

    fn crear(conn: &rusqlite::Connection, nombre: &str, costo: f64) -> i64 {
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, created_at, updated_at) VALUES (?1, ?2, 'x', 'x')",
            rusqlite::params![nombre, costo],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn simple_promedia_todos_los_costos() {
        let conn = conn_mem();
        let id = crear(&conn, "Arroz", 10.0);
        registrar_observacion_costo(&conn, id, 10.0, 1.0, "t").unwrap();
        registrar_observacion_costo(&conn, id, 14.0, 1.0, "t").unwrap();
        registrar_observacion_costo(&conn, id, 15.0, 1.0, "t").unwrap();
        let promedio = costo_promedio(&conn, id).unwrap().unwrap();
        assert!((promedio - 13.0).abs() < 0.01);
    }

    #[test]
    fn ponderado_pesa_por_cantidad() {
        let conn = conn_mem();
        conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('ponderar_costo', 'true'), ('ponderar_costo_modo', 'ponderado')",
            [],
        ).unwrap();
        let id = crear(&conn, "Jabón", 10.0);
        registrar_observacion_costo(&conn, id, 10.0, 100.0, "t").unwrap();
        registrar_observacion_costo(&conn, id, 20.0, 10.0, "t").unwrap();
        let promedio = costo_promedio(&conn, id).unwrap().unwrap();
        assert!((promedio - 10.9090909).abs() < 0.01, "promedio: {}", promedio);
    }

    #[test]
    fn aplicar_actualiza_costo_y_registra_movimiento() {
        let conn = conn_mem();
        conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('ponderar_costo', 'true'), ('ponderar_costo_modo', 'simple')",
            [],
        ).unwrap();
        let id = crear(&conn, "Aceite", 10.0);
        registrar_observacion_costo(&conn, id, 10.0, 1.0, "t").unwrap();
        registrar_observacion_costo(&conn, id, 20.0, 1.0, "t").unwrap();
        let costo_final = aplicar_ponderacion(&conn, id, "t").unwrap();
        assert!((costo_final - 15.0).abs() < 0.01);
        let nuevo: f64 = conn
            .query_row("SELECT precio_unitario FROM products WHERE id=?1", [id], |r| r.get(0))
            .unwrap();
        assert!((nuevo - 15.0).abs() < 0.01);
        let movs: i64 = conn
            .query_row("SELECT COUNT(*) FROM movements", [], |r| r.get(0))
            .unwrap();
        assert_eq!(movs, 1);
    }

    #[test]
    fn sin_ponderacion_deja_el_costo_vigente() {
        let conn = conn_mem();
        let id = crear(&conn, "Fideos", 10.0);
        registrar_observacion_costo(&conn, id, 10.0, 1.0, "t").unwrap();
        registrar_observacion_costo(&conn, id, 20.0, 1.0, "t").unwrap();
        let costo_final = aplicar_ponderacion(&conn, id, "t").unwrap();
        assert!((costo_final - 10.0).abs() < 0.01);
        let vigente: f64 = conn
            .query_row("SELECT precio_unitario FROM products WHERE id=?1", [id], |r| r.get(0))
            .unwrap();
        assert!((vigente - 10.0).abs() < 0.01);
    }
}
