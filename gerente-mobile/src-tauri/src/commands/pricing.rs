//! Ponderación del precio de costo de productos.
//!
//! El costo promedio es **móvil** y se recalcula en cada compra con la
//! existencia real del producto:
//!
//! ```text
//! costo_promedio = (stock_previo * costo_previo + cantidad_compra * costo_compra)
//!                  / (stock_previo + cantidad_compra)
//! ```
//!
//! `stock_previo` es la existencia total antes de la compra (inventario
//! general, tienda, almacenes y puntos de venta). Las ventas no cambian el
//! costo promedio: solo reducen la existencia, de modo que la siguiente
//! compra ya parte del stock real.
//!
//! Cada compra guarda en `price_history` el costo promedio resultante y el
//! stock previo. Con la ponderación desactivada el costo vigente es el último
//! costo de compra (comportamiento anterior).

use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;
use crate::util::r2;

fn config_str(conn: &rusqlite::Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        rusqlite::params![key],
        |row| row.get(0),
    )
    .ok()
}

pub fn ponderacion_activa(conn: &rusqlite::Connection) -> bool {
    config_str(conn, "ponderar_costo")
        .map(|v| v == "true")
        .unwrap_or(false)
}

#[derive(Debug, Serialize)]
pub struct PonderacionConfig {
    pub activa: bool,
}

#[tauri::command]
pub fn get_ponderar_costo(db: State<Database>) -> Result<PonderacionConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(PonderacionConfig {
        activa: ponderacion_activa(&conn),
    })
}

#[tauri::command]
pub fn set_ponderar_costo(db: State<Database>, activa: bool) -> Result<(), String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let estado = if activa { "true" } else { "false" };
    tx.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('ponderar_costo', ?1)",
        rusqlite::params![estado],
    )
    .map_err(|e| e.to_string())?;
    // La configuración de modo anterior ya no aplica: el promedio siempre es
    // móvil y ponderado por existencia.
    tx.execute(
        "DELETE FROM app_config WHERE key = 'ponderar_costo_modo'",
        [],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(())
}

fn costo_vigente(conn: &rusqlite::Connection, product_id: i64) -> Result<f64, String> {
    conn.query_row(
        "SELECT precio_unitario FROM products WHERE id=?1",
        rusqlite::params![product_id],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

/// Último costo promedio móvil guardado. Permite mantener la cadena del
/// promedio aunque la ponderación esté desactivada, para que al activarla el
/// recálculo use el valor correcto.
fn ultimo_costo_promedio_guardado(
    conn: &rusqlite::Connection,
    product_id: i64,
) -> Result<Option<f64>, String> {
    conn.query_row(
        "SELECT costo_promedio FROM price_history
         WHERE product_id=?1 AND precio > 0 AND costo_promedio IS NOT NULL
         ORDER BY id DESC LIMIT 1",
        rusqlite::params![product_id],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

/// Existencia total del producto en todos los inventarios.
fn stock_total(conn: &rusqlite::Connection, product_id: i64) -> Result<f64, String> {
    conn.query_row(
        "SELECT COALESCE(p.cantidad_general, 0)
              + COALESCE((SELECT SUM(cantidad) FROM store_inventory WHERE product_id = p.id), 0)
              + COALESCE((SELECT SUM(cantidad) FROM warehouse_inventory WHERE product_id = p.id), 0)
              + COALESCE((SELECT SUM(cantidad) FROM negocio_inventory WHERE product_id = p.id), 0)
         FROM products p WHERE p.id = ?1",
        rusqlite::params![product_id],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

fn insertar_observacion(
    conn: &rusqlite::Connection,
    product_id: i64,
    precio: f64,
    cantidad: f64,
    costo_promedio: Option<f64>,
    stock_antes: Option<f64>,
    now: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT INTO price_history
            (product_id, precio, cantidad, costo_promedio, stock_antes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            product_id,
            r2(precio),
            r2(cantidad),
            costo_promedio.map(r2),
            stock_antes.map(r2),
            now
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Registra una observación de costo que **no** representa una entrada de
/// inventario (edición manual, sincronización o importación). El costo
/// indicado queda como costo vigente cuando la ponderación está activa; no se
/// promedia porque no hay una compra que reparta valor sobre el stock.
pub fn registrar_observacion_costo(
    conn: &rusqlite::Connection,
    product_id: i64,
    precio: f64,
    cantidad: f64,
    now: &str,
) -> Result<(), String> {
    if !precio.is_finite() || precio <= 0.0 {
        return Ok(()); // costo vacío/nulo/cero: no se observa
    }
    let cantidad = if cantidad.is_finite() && cantidad > 0.0 {
        cantidad
    } else {
        1.0
    };
    let stock = stock_total(conn, product_id).unwrap_or(0.0);
    insertar_observacion(
        conn,
        product_id,
        precio,
        cantidad,
        Some(precio),
        Some(stock),
        now,
    )
}

/// Registra una compra de inventario y actualiza el costo promedio móvil.
///
/// Debe llamarse **antes** de sumar `cantidad` al inventario del producto,
/// para que `stock_total` represente la existencia previa a la compra.
/// Devuelve el costo que queda vigente (promedio si la ponderación está
/// activa; último costo de compra si está desactivada).
pub fn registrar_compra_costo(
    conn: &rusqlite::Connection,
    product_id: i64,
    precio_compra: f64,
    cantidad: f64,
    now: &str,
) -> Result<f64, String> {
    let precio_compra = r2(precio_compra);
    if !precio_compra.is_finite() || precio_compra <= 0.0 {
        return costo_vigente(conn, product_id);
    }
    let cantidad = if cantidad.is_finite() && cantidad > 0.0 {
        cantidad
    } else {
        1.0
    };
    let stock_previo = stock_total(conn, product_id)?.max(0.0);
    let costo_previo = costo_vigente(conn, product_id)?;
    let costo_previo_promedio =
        ultimo_costo_promedio_guardado(conn, product_id)?.unwrap_or(costo_previo);

    let promedio = if stock_previo <= 0.0 {
        precio_compra
    } else {
        r2((stock_previo * costo_previo_promedio + cantidad * precio_compra)
            / (stock_previo + cantidad))
    };

    insertar_observacion(
        conn,
        product_id,
        precio_compra,
        cantidad,
        Some(promedio),
        Some(stock_previo),
        now,
    )?;

    if ponderacion_activa(conn) {
        aplicar_ponderacion(conn, product_id, now)?;
        Ok(promedio)
    } else {
        // Sin ponderación el costo vigente es el último costo de compra.
        if (precio_compra - costo_previo).abs() > f64::EPSILON {
            conn.execute(
                "UPDATE products SET precio_unitario=?1, updated_at=?2 WHERE id=?3",
                rusqlite::params![precio_compra, now, product_id],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(precio_compra)
    }
}

/// Respaldo para historiales creados antes de que se guardara
/// `costo_promedio` en cada observación. Reproduce la fórmula móvil con la
/// última compra y el stock actual; si no se puede reconstruir (por ejemplo,
/// hubo ventas después de la última compra), usa el último costo.
fn costo_promedio_legacy(
    conn: &rusqlite::Connection,
    product_id: i64,
) -> Result<Option<f64>, String> {
    let observaciones: Vec<(f64, f64)> = {
        let mut stmt = conn
            .prepare(
                "SELECT precio, cantidad FROM price_history
                 WHERE product_id=?1 AND precio > 0
                 ORDER BY id DESC LIMIT 2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(rusqlite::params![product_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let Some(&(precio_ultimo, cantidad_ultima)) = observaciones.first() else {
        return Ok(None);
    };
    let stock = stock_total(conn, product_id)?.max(0.0);
    if stock <= 0.0 || stock <= cantidad_ultima {
        return Ok(Some(r2(precio_ultimo)));
    }
    let costo_previo = observaciones
        .get(1)
        .map(|(precio, _)| *precio)
        .unwrap_or(precio_ultimo);
    let stock_previo = stock - cantidad_ultima;
    Ok(Some(r2(
        (stock_previo * costo_previo + cantidad_ultima * precio_ultimo) / stock,
    )))
}

/// Aplica el último costo promedio calculado para el producto. Si el
/// historial es antiguo y no tiene `costo_promedio`, usa el promedio
/// ponderado histórico como respaldo. Devuelve el costo final aplicado (o el
/// vigente si la ponderación está desactivada).
pub fn aplicar_ponderacion(
    conn: &rusqlite::Connection,
    product_id: i64,
    now: &str,
) -> Result<f64, String> {
    let vigente = costo_vigente(conn, product_id)?;
    if !ponderacion_activa(conn) {
        return Ok(vigente);
    }

    let promedio = match ultimo_costo_promedio_guardado(conn, product_id)? {
        Some(p) => Some(p),
        None => costo_promedio_legacy(conn, product_id)?,
    };

    match promedio {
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
                let observaciones: i64 = conn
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
                            "Ponderación de costo de '{}': costo último ${:.2} → promedio móvil ${:.2} ({} observaciones)",
                            nombre,
                            vigente,
                            promedio,
                            observaciones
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

/// Aplica el último costo promedio guardado a todos los productos activos con
/// historial de costos (útil tras activar la opción).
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
pub fn historial_costos(
    db: State<Database>,
    input: HistorialInput,
) -> Result<Vec<ObservacionCosto>, String> {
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
                cantidad_general REAL NOT NULL DEFAULT 0,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE store_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL,
                cantidad REAL NOT NULL DEFAULT 0
            );
            CREATE TABLE warehouse_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL,
                cantidad REAL NOT NULL DEFAULT 0
            );
            CREATE TABLE negocio_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL,
                cantidad REAL NOT NULL DEFAULT 0
            );
            CREATE TABLE price_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL,
                precio REAL NOT NULL,
                cantidad REAL NOT NULL DEFAULT 1,
                costo_promedio REAL,
                stock_antes REAL,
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
            "INSERT INTO products (nombre, precio_unitario, cantidad_general, created_at, updated_at)
             VALUES (?1, ?2, 0, 'x', 'x')",
            rusqlite::params![nombre, costo],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn activar(conn: &rusqlite::Connection) {
        conn.execute(
            "INSERT INTO app_config (key, value) VALUES ('ponderar_costo', 'true')",
            [],
        )
        .unwrap();
    }

    fn mover_stock(conn: &rusqlite::Connection, id: i64, delta: f64) {
        conn.execute(
            "UPDATE products SET cantidad_general = cantidad_general + ?1 WHERE id=?2",
            rusqlite::params![delta, id],
        )
        .unwrap();
    }

    fn costo_actual(conn: &rusqlite::Connection, id: i64) -> f64 {
        conn.query_row(
            "SELECT precio_unitario FROM products WHERE id=?1",
            rusqlite::params![id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn promedio_movil_considera_ventas() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 0.0);

        // Compra 25 jabones a 250.00.
        let p1 = registrar_compra_costo(&conn, id, 250.0, 25.0, "t1").unwrap();
        assert!((p1 - 250.0).abs() < 0.01, "primer promedio: {}", p1);
        mover_stock(&conn, id, 25.0);

        // Se venden 8: quedan 17 en inventario.
        mover_stock(&conn, id, -8.0);

        // Compra 50 jabones a 300.00 (entran después de calcular el costo).
        let p2 = registrar_compra_costo(&conn, id, 300.0, 50.0, "t2").unwrap();
        mover_stock(&conn, id, 50.0);
        // (17*250 + 50*300) / 67 = 287.3134...
        assert!((p2 - 287.31).abs() < 0.01, "promedio móvil: {}", p2);
        assert!((costo_actual(&conn, id) - 287.31).abs() < 0.01);

        // 67 jabones * 287.31 ≈ 19249.77 (diferencia de centavos normal).
        let stock: f64 = conn
            .query_row("SELECT cantidad_general FROM products WHERE id=?1", [id], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((stock - 67.0).abs() < 0.01);
    }

    #[test]
    fn promedio_movil_sin_ventas() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 0.0);

        registrar_compra_costo(&conn, id, 250.0, 25.0, "t1").unwrap();
        mover_stock(&conn, id, 25.0);
        let p2 = registrar_compra_costo(&conn, id, 300.0, 50.0, "t2").unwrap();

        // (25*250 + 50*300) / 75 = 283.3333...
        assert!((p2 - 283.33).abs() < 0.01, "promedio ponderado: {}", p2);
    }

    #[test]
    fn promedio_movil_usa_stock_de_todas_las_ubicaciones() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 250.0);
        mover_stock(&conn, id, 10.0);
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad) VALUES (?1, 5)",
            [id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO warehouse_inventory (product_id, cantidad) VALUES (?1, 2)",
            [id],
        )
        .unwrap();

        // Stock previo = 10 + 5 + 2 = 17; compra 50 a 300.
        let p = registrar_compra_costo(&conn, id, 300.0, 50.0, "t").unwrap();
        assert!((p - 287.31).abs() < 0.01, "promedio: {}", p);
    }

    #[test]
    fn sin_ponderacion_usa_ultimo_costo() {
        let conn = conn_mem();
        let id = crear(&conn, "Fideos", 10.0);

        registrar_compra_costo(&conn, id, 10.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);
        let p2 = registrar_compra_costo(&conn, id, 20.0, 10.0, "t2").unwrap();

        assert!((p2 - 20.0).abs() < 0.01);
        assert!((costo_actual(&conn, id) - 20.0).abs() < 0.01);
    }

    #[test]
    fn edicion_directa_no_promedia() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Aceite", 10.0);
        registrar_compra_costo(&conn, id, 10.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);

        registrar_observacion_costo(&conn, id, 30.0, 1.0, "t2").unwrap();
        let p = aplicar_ponderacion(&conn, id, "t3").unwrap();

        assert!((p - 30.0).abs() < 0.01, "costo editado: {}", p);
    }

    #[test]
    fn promedio_guardado_es_correcto_aunque_este_desactivado() {
        let conn = conn_mem();
        let id = crear(&conn, "Harina", 0.0);

        registrar_compra_costo(&conn, id, 10.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);
        registrar_compra_costo(&conn, id, 20.0, 10.0, "t2").unwrap();
        mover_stock(&conn, id, 10.0);
        let p3 = registrar_compra_costo(&conn, id, 30.0, 10.0, "t3").unwrap();

        // Sin ponderación el vigente es el último costo...
        assert!((p3 - 30.0).abs() < 0.01);
        // ...pero el promedio móvil guardado es el real: 20.
        let guardado: f64 = conn
            .query_row(
                "SELECT costo_promedio FROM price_history
                 WHERE product_id=?1 ORDER BY id DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert!((guardado - 20.0).abs() < 0.01, "promedio guardado: {}", guardado);

        activar(&conn);
        let p = aplicar_ponderacion(&conn, id, "t4").unwrap();
        assert!((p - 20.0).abs() < 0.01, "recalculado: {}", p);
    }

    #[test]
    fn historial_antiguo_usa_ultima_compra_y_stock_actual() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 300.0);
        // Historial anterior sin la columna costo_promedio.
        conn.execute(
            "INSERT INTO price_history (product_id, precio, cantidad, created_at)
             VALUES (?1, 250, 25, 't1'), (?1, 300, 50, 't2')",
            [id],
        )
        .unwrap();
        mover_stock(&conn, id, 67.0);

        let p = aplicar_ponderacion(&conn, id, "t3").unwrap();
        assert!((p - 287.31).abs() < 0.01, "promedio legado: {}", p);
    }

    #[test]
    fn recalcular_aplica_el_promedio_guardado() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 0.0);
        registrar_compra_costo(&conn, id, 250.0, 25.0, "t1").unwrap();
        mover_stock(&conn, id, 17.0);
        registrar_compra_costo(&conn, id, 300.0, 50.0, "t2").unwrap();

        conn.execute(
            "UPDATE products SET precio_unitario = 0 WHERE id=?1",
            [id],
        )
        .unwrap();
        let p = aplicar_ponderacion(&conn, id, "t3").unwrap();
        assert!((p - 287.31).abs() < 0.01, "recalculado: {}", p);
    }

    #[test]
    fn stock_cero_reinicia_al_precio_de_compra() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 250.0);
        registrar_compra_costo(&conn, id, 250.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);
        mover_stock(&conn, id, -10.0); // se vendió todo

        let p = registrar_compra_costo(&conn, id, 400.0, 5.0, "t2").unwrap();
        assert!((p - 400.0).abs() < 0.01, "reinicio: {}", p);
    }

    #[test]
    fn varias_compras_y_ventas_intermedias() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Arroz", 0.0);

        registrar_compra_costo(&conn, id, 100.0, 10.0, "t1").unwrap(); // stock 0->10, avg 100
        mover_stock(&conn, id, 10.0);
        mover_stock(&conn, id, -4.0); // quedan 6 a 100

        let p2 = registrar_compra_costo(&conn, id, 200.0, 6.0, "t2").unwrap();
        mover_stock(&conn, id, 6.0);
        // (6*100 + 6*200) / 12 = 150
        assert!((p2 - 150.0).abs() < 0.01, "p2: {}", p2);

        mover_stock(&conn, id, -2.0); // quedan 10 a 150
        let p3 = registrar_compra_costo(&conn, id, 120.0, 10.0, "t3").unwrap();
        // (10*150 + 10*120) / 20 = 135
        assert!((p3 - 135.0).abs() < 0.01, "p3: {}", p3);
    }

    #[test]
    fn compra_mismo_precio_no_cambia_promedio() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Sal", 50.0);
        registrar_compra_costo(&conn, id, 50.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);
        let p = registrar_compra_costo(&conn, id, 50.0, 5.0, "t2").unwrap();
        assert!((p - 50.0).abs() < 0.01, "promedio: {}", p);
    }

    #[test]
    fn precio_invalido_no_altera_costo() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Aceite", 123.0);
        let p = registrar_compra_costo(&conn, id, 0.0, 10.0, "t1").unwrap();
        assert!((p - 123.0).abs() < 0.01, "vigente: {}", p);
        let obs: i64 = conn
            .query_row("SELECT COUNT(*) FROM price_history WHERE product_id=?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(obs, 0);
    }

    #[test]
    fn edicion_manual_luego_compra_usa_costo_editado() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Café", 100.0);
        registrar_compra_costo(&conn, id, 100.0, 10.0, "t1").unwrap();
        mover_stock(&conn, id, 10.0);

        // Corrección manual: revalúa el inventario a 120.
        registrar_observacion_costo(&conn, id, 120.0, 1.0, "t2").unwrap();
        aplicar_ponderacion(&conn, id, "t2b").unwrap();

        let p = registrar_compra_costo(&conn, id, 200.0, 10.0, "t3").unwrap();
        // (10*120 + 10*200) / 20 = 160
        assert!((p - 160.0).abs() < 0.01, "promedio: {}", p);
    }

    #[test]
    fn legacy_con_una_observacion_usa_ese_precio() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Azúcar", 50.0);
        conn.execute(
            "INSERT INTO price_history (product_id, precio, cantidad, created_at)
             VALUES (?1, 250, 25, 't1')",
            [id],
        )
        .unwrap();
        mover_stock(&conn, id, 25.0);
        let p = aplicar_ponderacion(&conn, id, "t2").unwrap();
        assert!((p - 250.0).abs() < 0.01, "legacy: {}", p);
    }

    #[test]
    fn legacy_si_hubo_ventas_despues_usa_ultimo_precio() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 0.0);
        conn.execute(
            "INSERT INTO price_history (product_id, precio, cantidad, created_at)
             VALUES (?1, 250, 25, 't1'), (?1, 300, 50, 't2')",
            [id],
        )
        .unwrap();
        // Quedan 40 (se vendieron 35 después de la última compra)
        mover_stock(&conn, id, 40.0);
        let p = aplicar_ponderacion(&conn, id, "t3").unwrap();
        assert!((p - 300.0).abs() < 0.01, "ultimo precio: {}", p);
    }

    #[test]
    fn aplicar_ponderacion_inactiva_no_cambia_costo() {
        let conn = conn_mem();
        let id = crear(&conn, "Leche", 100.0);
        conn.execute(
            "INSERT INTO price_history (product_id, precio, cantidad, costo_promedio, stock_antes, created_at)
             VALUES (?1, 200, 10, 200, 0, 't1')",
            [id],
        )
        .unwrap();
        let p = aplicar_ponderacion(&conn, id, "t2").unwrap();
        assert!((p - 100.0).abs() < 0.01, "vigente: {}", p);
    }

    #[test]
    fn observacion_guarda_promedio_y_stock_previo() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Jabón", 250.0);
        mover_stock(&conn, id, 17.0);
        registrar_compra_costo(&conn, id, 300.0, 50.0, "t1").unwrap();

        let (precio, cantidad, promedio, stock_antes): (f64, f64, f64, f64) = conn
            .query_row(
                "SELECT precio, cantidad, costo_promedio, stock_antes
                 FROM price_history WHERE product_id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert!((precio - 300.0).abs() < 0.01);
        assert!((cantidad - 50.0).abs() < 0.01);
        assert!((stock_antes - 17.0).abs() < 0.01);
        assert!((promedio - 287.31).abs() < 0.01, "promedio: {}", promedio);
    }

    #[test]
    fn recalcular_sin_historial_no_modifica_costo() {
        let conn = conn_mem();
        activar(&conn);
        let id = crear(&conn, "Sin historial", 55.0);
        let p = aplicar_ponderacion(&conn, id, "t1").unwrap();
        assert!((p - 55.0).abs() < 0.01, "costo: {}", p);
    }
}
