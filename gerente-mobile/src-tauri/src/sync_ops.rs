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
    let valor: Value = serde_json::from_str(datos)
        .map_err(|_| "Los datos deben ser un objeto JSON válido".to_string())?;
    if !valor.is_object() {
        return Err("Los datos deben ser un objeto JSON".to_string());
    }
    let op_id = generar_op_id();
    let created_at = ahora();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
         VALUES (?1, ?2, ?3, 'pendiente', ?4)",
        params![op_id, tipo, valor.to_string(), created_at],
    )
    .map_err(|e| e.to_string())?;
    Ok(conn.last_insert_rowid())
}

#[tauri::command]
pub fn encolar_op(db: State<Database>, tipo: String, datos: String) -> Result<i64, String> {
    encolar_op_interno(&db, &tipo, &datos)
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

/// Pendientes y fallidas (las enviadas con éxito ya no se reintentan).
#[tauri::command]
pub fn listar_ops_pendientes(db: State<Database>) -> Result<Vec<SyncOp>, String> {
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
    descartar_op_interno(&db, id)
}

/// Marca el resultado que devolvió la PC para una operación.
pub(crate) fn marcar_resultado(
    conn: &Connection,
    op_id: &str,
    ok: bool,
    error: Option<&str>,
    cuando: &str,
) -> rusqlite::Result<usize> {
    if ok {
        conn.execute(
            "UPDATE sync_ops SET estado='enviada', error=NULL, enviada_at=?2 WHERE op_id=?1",
            params![op_id, cuando],
        )
    } else {
        conn.execute(
            "UPDATE sync_ops SET estado='error', error=?2, enviada_at=?3 WHERE op_id=?1",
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
    let actualizado = ahora();
    db.with_transaction(|conn| {
        for clave in ["config", "caja", "creditos", "ventas_hoy"] {
            let valor = estado.get(clave).unwrap_or(&Value::Null);
            guardar_espejo(conn, clave, valor, &actualizado)?;
        }

        let mut clientes_nuevos = 0usize;
        if let Some(clientes) = estado.get("clientes").and_then(|c| c.as_array()) {
            for cliente in clientes {
                let nombre = cliente
                    .get("nombre")
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .trim();
                if nombre.is_empty() {
                    continue;
                }
                let telefono = cliente.get("telefono").and_then(|v| v.as_str()).unwrap_or("");
                let direccion = cliente.get("direccion").and_then(|v| v.as_str()).unwrap_or("");
                let notas = cliente.get("notas").and_then(|v| v.as_str()).unwrap_or("");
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

#[tauri::command]
pub fn aplicar_estado(db: State<Database>, json: String) -> Result<ResumenEspejo, String> {
    let valor: Value = serde_json::from_str(&json)
        .map_err(|_| "El estado recibido no es JSON válido".to_string())?;
    aplicar_estado_valor(&db, &valor)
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
    fn estado_espejo_devuelve_lo_guardado() {
        let (db, dir) = db_temp("espejo");
        aplicar_estado_valor(&db, &json!({ "ok": true, "config": { "a": 1 } })).unwrap();
        let items = estado_espejo_interno(&db).unwrap();
        assert_eq!(items.len(), 4);
        let config = items.iter().find(|i| i.clave == "config").unwrap();
        assert!(config.json.contains("\"a\":1"));
        assert!(!config.actualizado.is_empty());

        std::fs::remove_dir_all(&dir).ok();
    }
}
