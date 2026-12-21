//! Medios básicos del local.
//!
//! Insumos, muebles y herramientas necesarias para operar (mesas, vitrinas,
//! nevera, estantes...), con su costo estimado y cantidad. Al marcar un medio
//! como comprado se registra su gasto en `business_expenses` en la MISMA
//! transacción; NO se genera movimiento de caja/efectivo: el dinero sale por
//! Gastos del negocio.
//!
//! Es configuración local del equipo, como `unidades_medida` y
//! `business_expenses`: no se sincroniza a Supabase ni a la LAN.

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;
use crate::util::r2;

/// Categoría con la que la compra aparece en Gastos (máx. 60 caracteres).
const CATEGORIA_GASTO: &str = "Medios básicos";

const SELECT_MEDIO: &str = "SELECT id, nombre, costo, cantidad, comprado, fecha_compra, gasto_id, created_at
     FROM medios_basicos";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct MedioBasico {
    pub id: i64,
    pub nombre: String,
    pub costo: f64,
    pub cantidad: i64,
    pub comprado: bool,
    pub fecha_compra: Option<String>,
    /// Gasto de `business_expenses` asociado a la compra (None si aún no se
    /// compró). Evita duplicar el gasto al desmarcar y volver a marcar.
    pub gasto_id: Option<i64>,
    pub created_at: String,
}

fn ahora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn leer_medio(row: &rusqlite::Row) -> rusqlite::Result<MedioBasico> {
    Ok(MedioBasico {
        id: row.get(0)?,
        nombre: row.get(1)?,
        costo: row.get(2)?,
        cantidad: row.get(3)?,
        comprado: row.get::<_, i64>(4)? != 0,
        fecha_compra: row.get(5)?,
        gasto_id: row.get(6)?,
        created_at: row.get(7)?,
    })
}

/// Valida y normaliza nombre/costo/cantidad de un medio.
///
/// Cotas: `costo` en [0, 1_000_000_000] (1e9) y `cantidad` en [1, 1_000_000].
/// Evitan totales absurdos o desbordes en `costo * cantidad` y en los reportes
/// de gastos donde se registra la compra.
fn validar_medio(nombre: &str, costo: f64, cantidad: i64) -> Result<(String, f64), String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err("El nombre del medio básico es obligatorio".to_string());
    }
    if nombre.chars().count() > 80 {
        return Err("El nombre del medio básico no puede superar los 80 caracteres".to_string());
    }
    let costo = r2(costo);
    if !costo.is_finite() {
        return Err("El costo no es válido".to_string());
    }
    if costo < 0.0 {
        return Err("El costo no puede ser negativo".to_string());
    }
    if costo > 1e9 {
        return Err("El costo no puede superar 1000000000".to_string());
    }
    if cantidad < 1 {
        return Err("La cantidad debe ser al menos 1".to_string());
    }
    if cantidad > 1_000_000 {
        return Err("La cantidad no puede superar 1000000".to_string());
    }
    Ok((nombre.to_string(), costo))
}

fn error_nombre_duplicado(e: rusqlite::Error, nombre: &str) -> String {
    let msg = e.to_string();
    if msg.contains("UNIQUE") {
        format!("Ya existe un medio básico con el nombre '{}'", nombre)
    } else {
        msg
    }
}

pub(crate) fn obtener_medio_conn(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<MedioBasico, String> {
    conn.query_row(
        &format!("{} WHERE id = ?1", SELECT_MEDIO),
        rusqlite::params![id],
        leer_medio,
    )
    .map_err(|_| "El medio básico no existe".to_string())
}

pub(crate) fn listar_medios_conn(
    conn: &rusqlite::Connection,
) -> Result<Vec<MedioBasico>, String> {
    // Pendientes primero (lo que falta por comprar) y, dentro de cada grupo,
    // por nombre sin distinguir mayúsculas.
    let mut stmt = conn
        .prepare(&format!(
            "{} ORDER BY comprado ASC, nombre COLLATE NOCASE",
            SELECT_MEDIO
        ))
        .map_err(|e| e.to_string())?;
    let filas = stmt.query_map([], leer_medio).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for fila in filas {
        out.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

pub(crate) fn crear_medio_conn(
    conn: &rusqlite::Connection,
    nombre: &str,
    costo: f64,
    cantidad: i64,
) -> Result<MedioBasico, String> {
    let (nombre, costo) = validar_medio(nombre, costo, cantidad)?;
    let now = ahora();
    conn.execute(
        "INSERT INTO medios_basicos (nombre, costo, cantidad, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![nombre, costo, cantidad, now],
    )
    .map_err(|e| error_nombre_duplicado(e, &nombre))?;
    obtener_medio_conn(conn, conn.last_insert_rowid())
}

/// Edita nombre/costo/cantidad. Si el medio ya estaba comprado, el gasto
/// histórico de `business_expenses` NO se recalcula: es un hecho pasado.
pub(crate) fn editar_medio_conn(
    conn: &rusqlite::Connection,
    id: i64,
    nombre: &str,
    costo: f64,
    cantidad: i64,
) -> Result<MedioBasico, String> {
    let (nombre, costo) = validar_medio(nombre, costo, cantidad)?;
    let cambiadas = conn
        .execute(
            "UPDATE medios_basicos SET nombre=?1, costo=?2, cantidad=?3 WHERE id=?4",
            rusqlite::params![nombre, costo, cantidad, id],
        )
        .map_err(|e| error_nombre_duplicado(e, &nombre))?;
    if cambiadas == 0 {
        return Err("El medio básico no existe".to_string());
    }
    obtener_medio_conn(conn, id)
}

/// Elimina el medio. El gasto histórico de `business_expenses` se conserva:
/// es dinero realmente gastado y borrarlo descuadraría los reportes.
pub(crate) fn eliminar_medio_conn(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<(), String> {
    let borrados = conn
        .execute(
            "DELETE FROM medios_basicos WHERE id=?1",
            rusqlite::params![id],
        )
        .map_err(|e| e.to_string())?;
    if borrados == 0 {
        return Err("El medio básico no existe".to_string());
    }
    Ok(())
}

/// Marca el medio como comprado y registra el gasto en `business_expenses`.
///
/// Debe ejecutarse dentro de una transacción (el comando usa
/// `with_transaction`) para que el flag y el gasto sean atómicos.
///
/// - `monto`: importe real pagado; si es None se usa `costo * cantidad`.
/// - Si ya estaba comprado devuelve error y NO duplica el gasto.
/// - Si se había desmarcado y su gasto sigue existiendo y activo (ya existe
///   `gasto_id`) solo se restaura el flag: el gasto no se duplica ni se modifica.
/// - Si el gasto vinculado ya no existe o fue eliminado (soft delete,
///   `activo = 0`), se descarta ese `gasto_id` y se registra un gasto nuevo.
pub(crate) fn marcar_medio_comprado_conn(
    conn: &rusqlite::Connection,
    id: i64,
    monto: Option<f64>,
) -> Result<MedioBasico, String> {
    let medio = obtener_medio_conn(conn, id)?;
    if medio.comprado {
        return Err(format!(
            "El medio básico '{}' ya está marcado como comprado",
            medio.nombre
        ));
    }

    if let Some(gasto_id) = medio.gasto_id {
        // Solo se reutiliza el gasto si sigue existiendo y activo. Uno huérfano
        // (borrado) o inactivo (soft delete de `eliminar_gasto`) no debe
        // impedir registrar la compra nueva.
        let gasto_vigente: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM business_expenses WHERE id=?1 AND activo=1)",
                rusqlite::params![gasto_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if gasto_vigente {
            // Ya hubo una compra registrada para este medio y luego se desmarcó:
            // se restaura el flag sin crear un segundo gasto.
            conn.execute(
                "UPDATE medios_basicos SET comprado=1 WHERE id=?1",
                rusqlite::params![id],
            )
            .map_err(|e| e.to_string())?;
            return obtener_medio_conn(conn, id);
        }
        // `gasto_id` quedará reemplazado por el del gasto nuevo en el UPDATE final.
    }

    let monto = r2(monto.unwrap_or(medio.costo * medio.cantidad as f64));
    if !monto.is_finite() {
        return Err("El monto del gasto no es válido".to_string());
    }
    if monto <= 0.0 {
        return Err("El monto del gasto debe ser mayor a 0".to_string());
    }

    let now = ahora();
    let fecha = Local::now().format("%Y-%m-%d").to_string();
    let descripcion = format!(
        "Compra de medio básico: {} (x{})",
        medio.nombre, medio.cantidad
    );
    // Solo gasto del negocio: sin movimiento de caja/efectivo (decisión del
    // usuario: el arqueo de caja no debe verse afectado por esta compra).
    conn.execute(
        "INSERT INTO business_expenses
            (tipo, categoria, descripcion, monto, fecha, fecha_fin, frecuencia,
             activo, incluir_en_calculo, created_at, updated_at)
         VALUES ('one_time', ?1, ?2, ?3, ?4, NULL, NULL, 1, 1, ?5, ?5)",
        rusqlite::params![CATEGORIA_GASTO, descripcion, monto, fecha, now],
    )
    .map_err(|e| e.to_string())?;
    let gasto_id = conn.last_insert_rowid();

    conn.execute(
        "UPDATE medios_basicos SET comprado=1, fecha_compra=?1, gasto_id=?2 WHERE id=?3",
        rusqlite::params![now, gasto_id, id],
    )
    .map_err(|e| e.to_string())?;

    obtener_medio_conn(conn, id)
}

/// Revierte solo el flag `comprado`. NO borra el gasto histórico de
/// `business_expenses` ni la fecha de compra: el dinero ya se gastó y los
/// reportes deben seguir cuadrando. `gasto_id` se conserva para que volver a
/// marcar no duplique el gasto (salvo que ese gasto ya no esté activo).
///
/// Si el medio no estaba comprado devuelve error: no hay nada que revertir.
pub(crate) fn desmarcar_medio_comprado_conn(
    conn: &rusqlite::Connection,
    id: i64,
) -> Result<MedioBasico, String> {
    let medio = obtener_medio_conn(conn, id)?;
    if !medio.comprado {
        return Err(format!(
            "El medio básico '{}' no está marcado como comprado",
            medio.nombre
        ));
    }
    conn.execute(
        "UPDATE medios_basicos SET comprado=0 WHERE id=?1",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;
    obtener_medio_conn(conn, id)
}

/// Valor del inventario básico: suma `costo * cantidad` de TODOS los medios,
/// comprados o no (un medio comprado sigue estando en el local). El frontend
/// puede restar los comprados si quiere la inversión pendiente.
pub(crate) fn total_medios_conn(conn: &rusqlite::Connection) -> Result<f64, String> {
    let total: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(costo * cantidad), 0) FROM medios_basicos",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(r2(total))
}

#[tauri::command]
pub fn listar_medios(db: State<Database>) -> Result<Vec<MedioBasico>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    listar_medios_conn(&conn)
}

#[tauri::command]
pub fn crear_medio(
    db: State<Database>,
    nombre: String,
    costo: f64,
    cantidad: i64,
) -> Result<MedioBasico, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| crear_medio_conn(conn, &nombre, costo, cantidad))
}

#[tauri::command]
pub fn editar_medio(
    db: State<Database>,
    id: i64,
    nombre: String,
    costo: f64,
    cantidad: i64,
) -> Result<MedioBasico, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| editar_medio_conn(conn, id, &nombre, costo, cantidad))
}

#[tauri::command]
pub fn eliminar_medio(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| eliminar_medio_conn(conn, id))
}

#[tauri::command]
pub fn marcar_medio_comprado(
    db: State<Database>,
    id: i64,
    monto: Option<f64>,
) -> Result<MedioBasico, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| marcar_medio_comprado_conn(conn, id, monto))
}

#[tauri::command]
pub fn desmarcar_medio_comprado(
    db: State<Database>,
    id: i64,
) -> Result<MedioBasico, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| desmarcar_medio_comprado_conn(conn, id))
}

#[tauri::command]
pub fn total_medios(db: State<Database>) -> Result<f64, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    total_medios_conn(&conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Base en memoria con el esquema mínimo que tocan los medios.
    fn conn_prueba() -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE medios_basicos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE COLLATE NOCASE,
                costo REAL NOT NULL DEFAULT 0,
                cantidad INTEGER NOT NULL DEFAULT 1,
                comprado INTEGER NOT NULL DEFAULT 0,
                fecha_compra TEXT,
                gasto_id INTEGER,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            );
            CREATE TABLE business_expenses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tipo TEXT NOT NULL,
                categoria TEXT NOT NULL,
                descripcion TEXT DEFAULT '',
                monto REAL NOT NULL,
                fecha TEXT NOT NULL,
                fecha_fin TEXT,
                frecuencia TEXT,
                activo INTEGER NOT NULL DEFAULT 1,
                incluir_en_calculo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );",
        )
        .unwrap();
        conn
    }

    fn contar_gastos(conn: &rusqlite::Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM business_expenses", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn crud_de_medios() {
        let conn = conn_prueba();
        let vitrina = crear_medio_conn(&conn, "  Vitrina  ", 100.0, 2).unwrap();
        assert_eq!(vitrina.nombre, "Vitrina");
        assert_eq!(vitrina.costo, 100.0);
        assert_eq!(vitrina.cantidad, 2);
        assert!(!vitrina.comprado);
        assert!(vitrina.fecha_compra.is_none());
        assert!(vitrina.gasto_id.is_none());

        let mesa = crear_medio_conn(&conn, "Mesa", 50.0, 1).unwrap();

        // Duplicado sin distinguir mayúsculas (índice UNIQUE COLLATE NOCASE).
        let dup = crear_medio_conn(&conn, "vitrina", 1.0, 1).unwrap_err();
        assert!(dup.contains("Ya existe"), "error inesperado: {dup}");

        // Validaciones.
        assert!(crear_medio_conn(&conn, "  ", 1.0, 1)
            .unwrap_err()
            .contains("obligatorio"));
        assert!(crear_medio_conn(&conn, "Silla", -1.0, 1)
            .unwrap_err()
            .contains("negativo"));
        assert!(crear_medio_conn(&conn, "Silla", f64::NAN, 1)
            .unwrap_err()
            .contains("no es válido"));
        assert!(crear_medio_conn(&conn, "Silla", f64::INFINITY, 1)
            .unwrap_err()
            .contains("no es válido"));
        assert!(crear_medio_conn(&conn, "Silla", 1e9 + 1.0, 1)
            .unwrap_err()
            .contains("superar"));
        assert!(crear_medio_conn(&conn, "Silla", 1.0, 0)
            .unwrap_err()
            .contains("al menos 1"));
        assert!(crear_medio_conn(&conn, "Silla", 1.0, 1_000_001)
            .unwrap_err()
            .contains("superar"));

        // Editar.
        let editado = editar_medio_conn(&conn, vitrina.id, "Vitrina grande", 120.0, 3).unwrap();
        assert_eq!(editado.nombre, "Vitrina grande");
        assert_eq!(editado.costo, 120.0);
        assert_eq!(editado.cantidad, 3);
        assert!(editar_medio_conn(&conn, 9999, "X", 1.0, 1).is_err());

        // Listado: pendientes ordenados por nombre.
        let nombres: Vec<String> = listar_medios_conn(&conn)
            .unwrap()
            .into_iter()
            .map(|m| m.nombre)
            .collect();
        assert_eq!(nombres, vec!["Mesa", "Vitrina grande"]);

        // Eliminar.
        eliminar_medio_conn(&conn, mesa.id).unwrap();
        assert_eq!(listar_medios_conn(&conn).unwrap().len(), 1);
        assert!(eliminar_medio_conn(&conn, mesa.id).is_err());
    }

    #[test]
    fn marcar_comprado_registra_el_gasto_una_sola_vez() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Nevera", 200.0, 2).unwrap();

        let marcado = marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        assert!(marcado.comprado);
        assert!(marcado.fecha_compra.is_some());
        let gasto_id = marcado.gasto_id.expect("debe quedar el gasto vinculado");

        let (monto, categoria, descripcion, fecha, activo): (f64, String, String, String, i64) =
            conn.query_row(
                "SELECT monto, categoria, descripcion, fecha, activo
                 FROM business_expenses WHERE id=?1",
                rusqlite::params![gasto_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(monto, 400.0); // costo * cantidad
        assert_eq!(categoria, CATEGORIA_GASTO);
        assert!(descripcion.contains("Nevera"));
        assert_eq!(fecha, Local::now().format("%Y-%m-%d").to_string());
        assert_eq!(activo, 1);
        assert_eq!(contar_gastos(&conn), 1);

        // Idempotencia: ya comprado -> error y sin gasto nuevo.
        let err = marcar_medio_comprado_conn(&conn, medio.id, Some(999.0)).unwrap_err();
        assert!(err.contains("ya está marcado"), "error inesperado: {err}");
        assert_eq!(contar_gastos(&conn), 1);

        // Desmarcar revierte solo el flag: gasto y fecha histórica se conservan.
        let desmarcado = desmarcar_medio_comprado_conn(&conn, medio.id).unwrap();
        assert!(!desmarcado.comprado);
        assert_eq!(desmarcado.fecha_compra, marcado.fecha_compra);
        assert_eq!(desmarcado.gasto_id, Some(gasto_id));
        assert_eq!(contar_gastos(&conn), 1);

        // Volver a marcar no duplica el gasto.
        let remarcado = marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        assert!(remarcado.comprado);
        assert_eq!(remarcado.gasto_id, Some(gasto_id));
        assert_eq!(contar_gastos(&conn), 1);
    }

    #[test]
    fn marcar_con_monto_explicito_y_costo_cero() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Caja", 0.0, 1).unwrap();
        // Sin costo ni monto no hay gasto válido que registrar.
        assert!(marcar_medio_comprado_conn(&conn, medio.id, None)
            .unwrap_err()
            .contains("mayor a 0"));
        assert_eq!(contar_gastos(&conn), 0);

        let marcado = marcar_medio_comprado_conn(&conn, medio.id, Some(75.5)).unwrap();
        assert!(marcado.comprado);
        let monto: f64 = conn
            .query_row(
                "SELECT monto FROM business_expenses WHERE id=?1",
                rusqlite::params![marcado.gasto_id.unwrap()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(monto, 75.5);
    }

    #[test]
    fn eliminar_medio_conserva_el_gasto_historico() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Estante", 80.0, 1).unwrap();
        marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        eliminar_medio_conn(&conn, medio.id).unwrap();
        assert_eq!(
            contar_gastos(&conn),
            1,
            "el gasto ya registrado no debe borrarse"
        );
    }

    #[test]
    fn re_marcar_no_altera_el_gasto_activo() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Mesa", 10.0, 1).unwrap();
        let primero = marcar_medio_comprado_conn(&conn, medio.id, Some(10.0)).unwrap();
        let gasto_id = primero.gasto_id.unwrap();

        desmarcar_medio_comprado_conn(&conn, medio.id).unwrap();
        // Un monto distinto no debe recalcular el gasto histórico.
        let remarcado = marcar_medio_comprado_conn(&conn, medio.id, Some(999.0)).unwrap();
        assert_eq!(remarcado.gasto_id, Some(gasto_id));
        let monto: f64 = conn
            .query_row(
                "SELECT monto FROM business_expenses WHERE id=?1",
                rusqlite::params![gasto_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(monto, 10.0);
        assert_eq!(contar_gastos(&conn), 1);
    }

    #[test]
    fn re_marcar_con_gasto_eliminado_crea_uno_nuevo() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Nevera", 200.0, 1).unwrap();
        let primero = marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        let gasto_viejo = primero.gasto_id.unwrap();

        // Soft delete del gasto, como hace eliminar_gasto en expenses.rs.
        conn.execute(
            "UPDATE business_expenses SET activo=0 WHERE id=?1",
            rusqlite::params![gasto_viejo],
        )
        .unwrap();

        let desmarcado = desmarcar_medio_comprado_conn(&conn, medio.id).unwrap();
        assert!(!desmarcado.comprado);
        assert_eq!(
            desmarcado.gasto_id,
            Some(gasto_viejo),
            "desmarcar conserva el vínculo histórico"
        );

        let remarcado = marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        assert!(remarcado.comprado);
        let gasto_nuevo = remarcado.gasto_id.expect("debe apuntar al gasto nuevo");
        assert_ne!(gasto_nuevo, gasto_viejo);
        assert_eq!(contar_gastos(&conn), 2);

        let (activo_viejo, activo_nuevo): (i64, i64) = conn
            .query_row(
                "SELECT (SELECT activo FROM business_expenses WHERE id=?1),
                        (SELECT activo FROM business_expenses WHERE id=?2)",
                rusqlite::params![gasto_viejo, gasto_nuevo],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(activo_viejo, 0);
        assert_eq!(activo_nuevo, 1);

        // Si el gasto fue borrado físicamente también se registra uno nuevo.
        conn.execute(
            "DELETE FROM business_expenses WHERE id=?1",
            rusqlite::params![gasto_nuevo],
        )
        .unwrap();
        desmarcar_medio_comprado_conn(&conn, medio.id).unwrap();
        let tercero = marcar_medio_comprado_conn(&conn, medio.id, None).unwrap();
        assert_ne!(tercero.gasto_id, Some(gasto_nuevo));
    }

    #[test]
    fn desmarcar_sin_compra_es_error() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Vitrina", 5.0, 1).unwrap();
        let err = desmarcar_medio_comprado_conn(&conn, medio.id).unwrap_err();
        assert!(
            err.contains("no está marcado como comprado"),
            "error inesperado: {err}"
        );
        assert!(desmarcar_medio_comprado_conn(&conn, 9999).is_err());
    }

    #[test]
    fn marcar_es_atomico_si_falla_el_insert_del_gasto() {
        let conn = conn_prueba();
        let medio = crear_medio_conn(&conn, "Silla", 10.0, 1).unwrap();
        conn.execute_batch(
            "CREATE TRIGGER falla_gasto BEFORE INSERT ON business_expenses
             BEGIN SELECT RAISE(ABORT, 'fallo simulado'); END;",
        )
        .unwrap();

        // Igual que el comando: marcar dentro de una transacción.
        let tx = conn.unchecked_transaction().unwrap();
        let err = marcar_medio_comprado_conn(&tx, medio.id, None).unwrap_err();
        assert!(err.contains("fallo simulado"), "error inesperado: {err}");
        tx.rollback().unwrap();

        let medio = obtener_medio_conn(&conn, medio.id).unwrap();
        assert!(!medio.comprado);
        assert!(medio.fecha_compra.is_none());
        assert!(medio.gasto_id.is_none());
        assert_eq!(contar_gastos(&conn), 0);
    }

    #[test]
    fn listado_pendientes_primero_y_por_nombre_nocase() {
        let conn = conn_prueba();
        let zeta = crear_medio_conn(&conn, "Zeta", 1.0, 1).unwrap();
        crear_medio_conn(&conn, "Alfa", 1.0, 1).unwrap();
        crear_medio_conn(&conn, "beta", 1.0, 1).unwrap();
        marcar_medio_comprado_conn(&conn, zeta.id, Some(1.0)).unwrap();

        let nombres: Vec<String> = listar_medios_conn(&conn)
            .unwrap()
            .into_iter()
            .map(|m| m.nombre)
            .collect();
        assert_eq!(nombres, vec!["Alfa", "beta", "Zeta"]);
    }

    #[test]
    fn total_medios_suma_todos_comprados_o_no() {
        let conn = conn_prueba();
        assert_eq!(total_medios_conn(&conn).unwrap(), 0.0);
        let a = crear_medio_conn(&conn, "A", 10.0, 2).unwrap();
        crear_medio_conn(&conn, "B", 5.5, 3).unwrap();
        assert_eq!(total_medios_conn(&conn).unwrap(), 36.5);
        marcar_medio_comprado_conn(&conn, a.id, None).unwrap();
        // Un medio comprado sigue en el local: el total no cambia.
        assert_eq!(total_medios_conn(&conn).unwrap(), 36.5);
    }
}
