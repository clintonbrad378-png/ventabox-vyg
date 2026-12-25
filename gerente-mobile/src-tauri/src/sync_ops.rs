//! Cola de operaciones salientes y espejo del estado de la PC (Fase 3).
//!
//! Módulo propio del mini app: sus tablas (`sync_ops`, `espejo_estado`) se
//! crean desde `asegurar_tablas` y NO viven en `database.rs`, para que la
//! copia de `database.rs` siga siendo verbatim respecto a la app grande
//! (control de paridad en `scripts/verificar-paridad.sh`).
//!
//! - `sync_ops`: operaciones del teléfono que la PC aplicará al recibirlas
//!   (`/api/ops`). `datos` guarda el JSON exacto que se envía.
//! - `espejo_estado`: última foto recibida de la PC (`/api/estado`) para que
//!   la UI muestre configuración, caja, créditos y ventas del día sin red.

use rand::Rng;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::database::Database;
use crate::util::r2;

/// Tipos de operación aceptados por la cola (contrato de `/api/ops`).
pub const TIPOS_OP: [&str; 5] = [
    "abono",
    "caja_movimiento",
    "cliente",
    "caja_apertura",
    "caja_cierre",
];

/// Límite del JSON `datos` de una operación encolada.
pub(crate) const MAX_DATOS_OP_BYTES: usize = 64 * 1024;
/// Máximo de operaciones incluidas en un solo envío a la PC.
pub(crate) const MAX_OPS_POR_ENVIO: usize = 500;
/// Límite del JSON completo de `/api/estado` y de la foto del espejo.
const MAX_ESTADO_BYTES: usize = 4 * 1024 * 1024;
/// Máximo de clientes procesados en una foto de estado.
const MAX_CLIENTES_ESTADO: usize = 5000;
const MAX_NOMBRE_CLIENTE: usize = 200;
const MAX_TELEFONO_CLIENTE: usize = 60;
const MAX_DIRECCION_CLIENTE: usize = 500;
const MAX_NOTAS_CLIENTE: usize = 4000;

fn recortar_campo(valor: &str, max_chars: usize) -> &str {
    match valor.char_indices().nth(max_chars) {
        Some((idx, _)) => &valor[..idx],
        None => valor,
    }
}

/// Crea las tablas locales si faltan. Idempotente: se llama en cada arranque.
pub fn asegurar_tablas(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sync_ops (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            op_id TEXT NOT NULL UNIQUE,
            tipo TEXT NOT NULL,
            datos TEXT NOT NULL,
            estado TEXT NOT NULL DEFAULT 'pendiente',
            error TEXT,
            created_at TEXT NOT NULL,
            enviada_at TEXT
        );
        CREATE TABLE IF NOT EXISTS espejo_estado (
            clave TEXT PRIMARY KEY,
            json TEXT NOT NULL,
            actualizado TEXT NOT NULL
        );",
    )
}

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Identificador único de operación (uuid v4 con `rand`, sin crate nueva).
pub(crate) fn generar_op_id() -> String {
    let mut rng = rand::thread_rng();
    let a: u32 = rng.gen();
    let b: u16 = rng.gen();
    let c: u16 = (rng.gen::<u16>() & 0x0fff) | 0x4000;
    let d: u16 = (rng.gen::<u16>() & 0x3fff) | 0x8000;
    let e: u64 = rng.gen::<u64>() & 0xffff_ffff_ffff;
    format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", a, b, c, d, e)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOp {
    pub id: i64,
    pub op_id: String,
    pub tipo: String,
    pub datos: String,
    pub estado: String,
    pub error: Option<String>,
    pub created_at: String,
    pub enviada_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EspejoItem {
    pub clave: String,
    pub json: String,
    pub actualizado: String,
}

/// Resumen de lo aplicado al recibir `/api/estado`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ResumenEspejo {
    /// Clientes de la PC que no existían en el teléfono (los locales no se pisan).
    pub clientes_nuevos: usize,
    /// Ventas a crédito recibidas en la foto.
    pub creditos: usize,
    /// `true` si la PC informa una sesión de caja abierta.
    pub caja_abierta: bool,
}

/// Inserta una operación en la cola. Valida el tipo y que `datos` sea un
/// objeto JSON; devuelve el id local.
pub(crate) fn encolar_op_interno(db: &Database, tipo: &str, datos: &str) -> Result<i64, String> {
    if !TIPOS_OP.contains(&tipo) {
        return Err(format!("Tipo de operación no válido: {}", tipo));
    }
    if datos.len() > MAX_DATOS_OP_BYTES {
        return Err(format!(
            "Los datos de la operación exceden el tamaño máximo permitido ({} bytes)",
            MAX_DATOS_OP_BYTES
        ));
    }
    let valor: Value = serde_json::from_str(datos)
        .map_err(|_| "Los datos deben ser un objeto JSON válido".to_string())?;
    if !valor.is_object() {
        return Err("Los datos deben ser un objeto JSON".to_string());
    }
    let normalizado = valor.to_string();
    if normalizado.len() > MAX_DATOS_OP_BYTES {
        return Err(format!(
            "Los datos de la operación exceden el tamaño máximo permitido ({} bytes)",
            MAX_DATOS_OP_BYTES
        ));
    }
    let op_id = generar_op_id();
    let created_at = ahora();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
         VALUES (?1, ?2, ?3, 'pendiente', ?4)",
        params![op_id, tipo, normalizado, created_at],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn encolar_op(db: State<Database>, tipo: String, datos: String) -> Result<i64, String> {
    db.licencia.validar()?;
    encolar_op_interno(&db, &tipo, &datos)
}

pub(crate) fn listar_ops_conn_limite(
    conn: &Connection,
    limite: usize,
) -> Result<Vec<SyncOp>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, op_id, tipo, datos, estado, error, created_at, enviada_at
             FROM sync_ops WHERE estado IN ('pendiente','error') ORDER BY id LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(params![limite as i64], |row| {
            Ok(SyncOp {
                id: row.get(0)?,
                op_id: row.get(1)?,
                tipo: row.get(2)?,
                datos: row.get(3)?,
                estado: row.get(4)?,
                error: row.get(5)?,
                created_at: row.get(6)?,
                enviada_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    for fila in filas {
        ops.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(ops)
}

pub(crate) fn listar_ops_conn(conn: &Connection) -> Result<Vec<SyncOp>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, op_id, tipo, datos, estado, error, created_at, enviada_at
             FROM sync_ops WHERE estado IN ('pendiente','error') ORDER BY id",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            Ok(SyncOp {
                id: row.get(0)?,
                op_id: row.get(1)?,
                tipo: row.get(2)?,
                datos: row.get(3)?,
                estado: row.get(4)?,
                error: row.get(5)?,
                created_at: row.get(6)?,
                enviada_at: row.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut ops = Vec::new();
    for fila in filas {
        ops.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(ops)
}

pub(crate) fn listar_ops_interno(db: &Database) -> Result<Vec<SyncOp>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    listar_ops_conn(&conn)
}

/// Lista como máximo `limite` operaciones pendientes/fallidas para un envío.
pub(crate) fn listar_ops_para_envio(db: &Database, limite: usize) -> Result<Vec<SyncOp>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    listar_ops_conn_limite(&conn, limite)
}

/// Pendientes y fallidas (las enviadas con éxito ya no se reintentan).
#[tauri::command]
pub fn listar_ops_pendientes(db: State<Database>) -> Result<Vec<SyncOp>, String> {
    db.licencia.validar()?;
    listar_ops_interno(&db)
}

pub(crate) fn descartar_op_interno(db: &Database, id: i64) -> Result<(), String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let filas = conn
        .execute(
            "DELETE FROM sync_ops WHERE id=?1 AND estado IN ('pendiente','error')",
            params![id],
        )
        .map_err(|e| e.to_string())?;
    if filas == 0 {
        return Err("La operación no existe o ya fue enviada".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn descartar_op(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    descartar_op_interno(&db, id)
}

/// Marca el resultado que devolvió la PC para una operación. Solo transiciona
/// filas en estado pendiente/error (una enviada no se toca) y devuelve las
/// filas realmente actualizadas para que los llamadores no cuenten de más.
pub(crate) fn marcar_resultado(
    conn: &Connection,
    op_id: &str,
    ok: bool,
    error: Option<&str>,
    cuando: &str,
) -> rusqlite::Result<usize> {
    if ok {
        conn.execute(
            "UPDATE sync_ops SET estado='enviada', error=NULL, enviada_at=?2
             WHERE op_id=?1 AND estado IN ('pendiente','error')",
            params![op_id, cuando],
        )
    } else {
        conn.execute(
            "UPDATE sync_ops SET estado='error', error=?2, enviada_at=?3
             WHERE op_id=?1 AND estado IN ('pendiente','error')",
            params![op_id, error, cuando],
        )
    }
}

pub(crate) fn contar_pendientes(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM sync_ops WHERE estado IN ('pendiente','error')",
        [],
        |row| row.get(0),
    )
}

fn guardar_espejo(
    conn: &Connection,
    clave: &str,
    valor: &Value,
    actualizado: &str,
) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO espejo_estado (clave, json, actualizado) VALUES (?1, ?2, ?3)",
        params![clave, valor.to_string(), actualizado],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Aplica una respuesta de `/api/estado`: guarda la foto en `espejo_estado` y
/// agrega a `clientes` los nombres que aún no existan localmente (comparación
/// sin distinguir mayúsculas, igual que el índice NOCASE de la tabla).
pub(crate) fn aplicar_estado_valor(
    db: &Database,
    estado: &Value,
) -> Result<ResumenEspejo, String> {
    // Una respuesta "null", "[]" o un texto no es una foto válida: nunca debe
    // sobrescribir el espejo con Null.
    if !estado.is_object() {
        return Err("El estado recibido debe ser un objeto JSON".to_string());
    }
    if estado.to_string().len() > MAX_ESTADO_BYTES {
        return Err(format!(
            "El estado recibido excede el tamaño máximo permitido ({} bytes)",
            MAX_ESTADO_BYTES
        ));
    }
    if estado.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        let codigo = estado.get("codigo").and_then(|c| c.as_str());
        let error = estado
            .get("error")
            .and_then(|e| e.as_str())
            .unwrap_or("error desconocido");
        return Err(match codigo {
            Some(c) => format!("El servidor respondió [{}]: {}", c, error),
            None => format!("El servidor respondió: {}", error),
        });
    }
    if let Some(clientes) = estado.get("clientes").and_then(|c| c.as_array()) {
        if clientes.len() > MAX_CLIENTES_ESTADO {
            return Err(format!(
                "El estado recibido trae demasiados clientes (máximo {})",
                MAX_CLIENTES_ESTADO
            ));
        }
    }
    let actualizado = ahora();
    db.with_transaction(|conn| {
        // Solo se actualizan las claves presentes: una foto parcial conserva
        // la última versión buena de las demás.
        for clave in ["config", "caja", "creditos", "ventas_hoy"] {
            if let Some(valor) = estado.get(clave) {
                guardar_espejo(conn, clave, valor, &actualizado)?;
            }
        }

        let mut clientes_nuevos = 0usize;
        if let Some(clientes) = estado.get("clientes").and_then(|c| c.as_array()) {
            for cliente in clientes {
                let nombre = recortar_campo(
                    cliente
                        .get("nombre")
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .trim(),
                    MAX_NOMBRE_CLIENTE,
                )
                .trim();
                if nombre.is_empty() {
                    continue;
                }
                let telefono = recortar_campo(
                    cliente.get("telefono").and_then(|v| v.as_str()).unwrap_or(""),
                    MAX_TELEFONO_CLIENTE,
                );
                let direccion = recortar_campo(
                    cliente
                        .get("direccion")
                        .and_then(|v| v.as_str())
                        .unwrap_or(""),
                    MAX_DIRECCION_CLIENTE,
                );
                let notas = recortar_campo(
                    cliente.get("notas").and_then(|v| v.as_str()).unwrap_or(""),
                    MAX_NOTAS_CLIENTE,
                );
                let limite = r2(
                    cliente
                        .get("limite_credito")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0)
                        .max(0.0),
                );
                clientes_nuevos += conn
                    .execute(
                        "INSERT INTO clientes
                            (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
                         SELECT ?1, ?2, ?3, ?4, ?5, 1, ?6, ?6
                         WHERE NOT EXISTS (
                            SELECT 1 FROM clientes WHERE lower(nombre) = lower(?1)
                         )",
                        params![nombre, telefono, direccion, notas, limite, actualizado],
                    )
                    .map_err(|e| e.to_string())?;
            }
        }

        let creditos = estado
            .get("creditos")
            .and_then(|c| c.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        let caja_abierta = estado
            .get("caja")
            .and_then(|c| c.get("sesion"))
            .map(|s| !s.is_null())
            .unwrap_or(false);

        Ok(ResumenEspejo {
            clientes_nuevos,
            creditos,
            caja_abierta,
        })
    })
}

/// Valida el tamaño del JSON textual antes de parsearlo y aplica la foto.
pub(crate) fn aplicar_estado_json(db: &Database, json: &str) -> Result<ResumenEspejo, String> {
    if json.len() > MAX_ESTADO_BYTES {
        return Err(format!(
            "El estado recibido excede el tamaño máximo permitido ({} bytes)",
            MAX_ESTADO_BYTES
        ));
    }
    let valor: Value = serde_json::from_str(json)
        .map_err(|_| "El estado recibido no es JSON válido".to_string())?;
    aplicar_estado_valor(db, &valor)
}

#[tauri::command]
pub fn aplicar_estado(db: State<Database>, json: String) -> Result<ResumenEspejo, String> {
    db.licencia.validar()?;
    aplicar_estado_json(&db, &json)
}

pub(crate) fn estado_espejo_interno(db: &Database) -> Result<Vec<EspejoItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT clave, json, actualizado FROM espejo_estado ORDER BY clave")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            Ok(EspejoItem {
                clave: row.get(0)?,
                json: row.get(1)?,
                actualizado: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for fila in filas {
        items.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(items)
}

#[tauri::command]
pub fn estado_espejo(db: State<Database>) -> Result<Vec<EspejoItem>, String> {
    db.licencia.validar()?;
    estado_espejo_interno(&db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashSet;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vb_gerente_sync_ops_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            asegurar_tablas(&conn).unwrap();
        }
        (db, dir)
    }

    #[test]
    fn asegurar_tablas_es_idempotente() {
        let conn = Connection::open_in_memory().unwrap();
        asegurar_tablas(&conn).unwrap();
        asegurar_tablas(&conn).unwrap();
        let n: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type='table' AND name IN ('sync_ops','espejo_estado')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn encolar_valida_tipo_y_json() {
        let (db, dir) = db_temp("validar");
        assert!(encolar_op_interno(&db, "otro", "{}").is_err());
        assert!(encolar_op_interno(&db, "abono", "no-json").is_err());
        assert!(encolar_op_interno(&db, "abono", "[1,2]").is_err());

        let id = encolar_op_interno(&db, "abono", r#"{ "sale_id": 1, "monto": 5 }"#).unwrap();
        assert!(id > 0);
        {
            let conn = db.conn.lock().unwrap();
            let (op_id, estado, datos): (String, String, String) = conn
                .query_row(
                    "SELECT op_id, estado, datos FROM sync_ops WHERE id=?1",
                    params![id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert!(!op_id.trim().is_empty());
            assert_eq!(estado, "pendiente");
            // Se normaliza el JSON exacto que se enviará al servidor.
            assert_eq!(datos, r#"{"monto":5,"sale_id":1}"#);
        }

        // op_id único entre operaciones seguidas.
        let ids: HashSet<String> = (0..64).map(|_| generar_op_id()).collect();
        assert_eq!(ids.len(), 64);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn listar_incluye_error_y_excluye_enviadas() {
        let (db, dir) = db_temp("listar");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sync_ops (op_id, tipo, datos, estado, error, created_at)
                 VALUES ('op-1','abono','{}','pendiente',NULL,'t'),
                        ('op-2','cliente','{}','error','falló','t'),
                        ('op-3','caja_movimiento','{}','enviada',NULL,'t')",
                [],
            )
            .unwrap();
        }
        let ops = listar_ops_interno(&db).unwrap();
        assert_eq!(
            ops.iter().map(|o| o.op_id.as_str()).collect::<Vec<_>>(),
            vec!["op-1", "op-2"]
        );
        assert_eq!(ops[1].error.as_deref(), Some("falló"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn descartar_respeta_estado() {
        let (db, dir) = db_temp("descartar");
        let (pendiente, enviada, con_error) = {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
                 VALUES ('op-p','abono','{}','pendiente','t'),
                        ('op-e','abono','{}','enviada','t'),
                        ('op-x','abono','{}','error','t')",
                [],
            )
            .unwrap();
            (conn.last_insert_rowid() - 2, conn.last_insert_rowid() - 1, conn.last_insert_rowid())
        };
        assert!(descartar_op_interno(&db, enviada).is_err(), "una enviada no se descarta");
        descartar_op_interno(&db, pendiente).unwrap();
        descartar_op_interno(&db, con_error).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let restantes: i64 = conn
                .query_row("SELECT COUNT(*) FROM sync_ops", [], |r| r.get(0))
                .unwrap();
            assert_eq!(restantes, 1);
        }

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aplicar_estado_guarda_espejo_y_no_pisa_clientes() {
        let (db, dir) = db_temp("estado");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO clientes (nombre, telefono, direccion, notas, limite_credito, activo, created_at, updated_at)
                 VALUES ('Ana', '111', '', '', 0, 1, 't', 't')",
                [],
            )
            .unwrap();
        }
        let estado = json!({
            "ok": true,
            "config": { "business_name": "Mi Negocio", "transferencia_limite": 0 },
            "caja": { "sesion": { "id": 1, "estado": "abierta" }, "sesiones": [] },
            "clientes": [
                { "nombre": "Ana", "telefono": "999" },
                { "nombre": "Beto", "telefono": "222", "limite_credito": 50 }
            ],
            "creditos": [ { "sale_id": 1 }, { "sale_id": 2 } ],
            "ventas_hoy": [ { "id": 1 } ]
        });
        let res = aplicar_estado_valor(&db, &estado).unwrap();
        assert_eq!(res.clientes_nuevos, 1, "solo Beto es nuevo");
        assert_eq!(res.creditos, 2);
        assert!(res.caja_abierta);

        {
            let conn = db.conn.lock().unwrap();
            let telefono_ana: String = conn
                .query_row("SELECT telefono FROM clientes WHERE nombre='Ana'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(telefono_ana, "111", "el cliente local no se pisa");
            let (telefono_beto, limite_beto): (String, f64) = conn
                .query_row(
                    "SELECT telefono, limite_credito FROM clientes WHERE nombre='Beto'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(telefono_beto, "222");
            assert!((limite_beto - 50.0).abs() < 0.01);

            let claves: Vec<String> = {
                let mut stmt = conn
                    .prepare("SELECT clave FROM espejo_estado ORDER BY clave")
                    .unwrap();
                stmt.query_map([], |r| r.get(0))
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect()
            };
            assert_eq!(claves, vec!["caja", "config", "creditos", "ventas_hoy"]);
        }

        // Sin sesión de caja: abierta = false; sin créditos: 0.
        let res2 = aplicar_estado_valor(&db, &json!({ "ok": true, "caja": { "sesion": null } })).unwrap();
        assert!(!res2.caja_abierta);
        assert_eq!(res2.creditos, 0);

        // Un ok:false del servidor se reporta como error.
        let error = aplicar_estado_valor(&db, &json!({ "ok": false, "error": "PIN incorrecto" }))
            .unwrap_err();
        assert!(error.contains("PIN incorrecto"));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aplicar_estado_exige_objeto_y_conserva_claves_ausentes() {
        let (db, dir) = db_temp("estado_parcial");
        assert!(
            aplicar_estado_valor(&db, &json!(null)).is_err(),
            "null no es una foto válida"
        );
        assert!(
            aplicar_estado_valor(&db, &json!([])).is_err(),
            "un array no es una foto válida"
        );

        aplicar_estado_valor(
            &db,
            &json!({ "ok": true, "config": { "a": 1 }, "caja": { "sesion": null } }),
        )
        .unwrap();
        // Foto parcial: creditos sí viene (aunque vacío), config/caja no.
        let res = aplicar_estado_valor(&db, &json!({ "ok": true, "creditos": [] })).unwrap();
        assert_eq!(res.creditos, 0);
        {
            let conn = db.conn.lock().unwrap();
            let claves: Vec<String> = {
                let mut stmt = conn
                    .prepare("SELECT clave FROM espejo_estado ORDER BY clave")
                    .unwrap();
                stmt.query_map([], |r| r.get(0))
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect()
            };
            assert_eq!(claves, vec!["caja", "config", "creditos"]);
            let config: String = conn
                .query_row("SELECT json FROM espejo_estado WHERE clave='config'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert!(
                config.contains("\"a\":1"),
                "config conserva la última foto buena: {}",
                config
            );
        }

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn estado_espejo_devuelve_lo_guardado() {
        let (db, dir) = db_temp("espejo");
        aplicar_estado_valor(
            &db,
            &json!({
                "ok": true,
                "config": { "a": 1 },
                "caja": { "sesion": null },
                "creditos": [],
                "ventas_hoy": []
            }),
        )
        .unwrap();
        let items = estado_espejo_interno(&db).unwrap();
        assert_eq!(items.len(), 4);
        let config = items.iter().find(|i| i.clave == "config").unwrap();
        assert!(config.json.contains("\"a\":1"));
        assert!(!config.actualizado.is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn marcar_resultado_solo_toca_pendientes_o_error_y_reporta_filas() {
        let conn = Connection::open_in_memory().unwrap();
        asegurar_tablas(&conn).unwrap();
        conn.execute(
            "INSERT INTO sync_ops (op_id, tipo, datos, estado, error, created_at, enviada_at)
             VALUES ('op-p','abono','{}','pendiente',NULL,'t',NULL),
                    ('op-e','abono','{}','error','viejo','t',NULL),
                    ('op-s','abono','{}','enviada',NULL,'t','antes')",
            [],
        )
        .unwrap();

        assert_eq!(
            marcar_resultado(&conn, "op-p", true, None, "ahora").unwrap(),
            1
        );
        let (estado, enviada_at): (String, String) = conn
            .query_row(
                "SELECT estado, enviada_at FROM sync_ops WHERE op_id='op-p'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((estado.as_str(), enviada_at.as_str()), ("enviada", "ahora"));

        assert_eq!(
            marcar_resultado(&conn, "op-e", true, None, "ahora2").unwrap(),
            1
        );
        assert_eq!(
            marcar_resultado(&conn, "op-s", true, None, "otra").unwrap(),
            0,
            "una enviada no se actualiza"
        );
        let (estado_s, enviada_s): (String, String) = conn
            .query_row(
                "SELECT estado, enviada_at FROM sync_ops WHERE op_id='op-s'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((estado_s.as_str(), enviada_s.as_str()), ("enviada", "antes"));
        assert_eq!(
            marcar_resultado(&conn, "no-existe", true, None, "x").unwrap(),
            0
        );
        assert_eq!(
            marcar_resultado(&conn, "op-p", false, Some("falló"), "tarde").unwrap(),
            0,
            "una ya enviada tampoco pasa a error"
        );

        conn.execute(
            "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
             VALUES ('op-f','cliente','{}','pendiente','t')",
            [],
        )
        .unwrap();
        assert_eq!(
            marcar_resultado(&conn, "op-f", false, Some("boom"), "cuando").unwrap(),
            1
        );
        let (estado_f, error_f): (String, String) = conn
            .query_row(
                "SELECT estado, error FROM sync_ops WHERE op_id='op-f'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((estado_f.as_str(), error_f.as_str()), ("error", "boom"));
    }

    #[test]
    fn encolar_limita_tamano_de_datos() {
        let (db, dir) = db_temp("limite_datos");
        let gigante = format!(
            r#"{{"texto":"{}"}}"#,
            "a".repeat(MAX_DATOS_OP_BYTES + 1)
        );
        let error = encolar_op_interno(&db, "abono", &gigante).unwrap_err();
        assert!(error.contains("tamaño"), "error: {}", error);
        assert_eq!(listar_ops_interno(&db).unwrap().len(), 0);

        let permitido = format!(
            r#"{{"texto":"{}"}}"#,
            "a".repeat(MAX_DATOS_OP_BYTES - 32)
        );
        assert!(encolar_op_interno(&db, "abono", &permitido).is_ok());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn listar_ops_para_envio_limita_el_lote() {
        let (db, dir) = db_temp("limite_lote");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..5 {
                conn.execute(
                    "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
                     VALUES (?1,'abono','{}','pendiente','t')",
                    params![format!("op-{}", i)],
                )
                .unwrap();
            }
        }
        let lote = listar_ops_para_envio(&db, 2).unwrap();
        assert_eq!(lote.len(), 2);
        assert_eq!(lote[0].op_id, "op-0");
        assert_eq!(lote[1].op_id, "op-1");
        assert_eq!(listar_ops_interno(&db).unwrap().len(), 5);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aplicar_estado_limita_tamano_json_clientes_y_campos() {
        let (db, dir) = db_temp("limites_estado");

        let grande = format!(
            r#"{{"ok":true,"config":{{"blob":"{}"}}}}"#,
            "a".repeat(MAX_ESTADO_BYTES + 1)
        );
        let error = aplicar_estado_json(&db, &grande).unwrap_err();
        assert!(error.contains("tamaño"), "error: {}", error);

        let estado_grande = json!({
            "ok": true,
            "config": { "blob": "a".repeat(MAX_ESTADO_BYTES + 1) }
        });
        assert!(aplicar_estado_valor(&db, &estado_grande).is_err());

        let muchos: Vec<Value> = (0..=MAX_CLIENTES_ESTADO)
            .map(|i| json!({ "nombre": format!("Cliente {}", i) }))
            .collect();
        let error = aplicar_estado_valor(&db, &json!({ "ok": true, "clientes": muchos }))
            .unwrap_err();
        assert!(error.contains("clientes"), "error: {}", error);

        // Campos excesivamente largos se recortan sin romper el guardado.
        let nombre_largo = "N".repeat(MAX_NOMBRE_CLIENTE + 50);
        let telefono_largo = "1".repeat(MAX_TELEFONO_CLIENTE + 50);
        aplicar_estado_valor(
            &db,
            &json!({
                "ok": true,
                "clientes": [{
                    "nombre": nombre_largo,
                    "telefono": telefono_largo,
                    "direccion": "D".repeat(MAX_DIRECCION_CLIENTE + 10),
                    "notas": "X".repeat(MAX_NOTAS_CLIENTE + 10)
                }]
            }),
        )
        .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let (nombre, telefono, direccion, notas): (String, String, String, String) = conn
                .query_row(
                    "SELECT nombre, telefono, direccion, notas FROM clientes LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(nombre.chars().count(), MAX_NOMBRE_CLIENTE);
            assert_eq!(telefono.chars().count(), MAX_TELEFONO_CLIENTE);
            assert_eq!(direccion.chars().count(), MAX_DIRECCION_CLIENTE);
            assert_eq!(notas.chars().count(), MAX_NOTAS_CLIENTE);
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
