//! Control de acceso por usuario.
//!
//! Cada usuario tiene su propia lista de secciones permitidas
//! (`usuario_permisos`), configurable por el gerente con una lista dual
//! (Disponibles <-> Permitidas). Los usuarios gerente (`es_gerente=1`)
//! siempre tienen acceso total. Siempre debe existir al menos un gerente
//! activo (anti-bloqueo).

use bcrypt::{hash, verify, DEFAULT_COST};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use tauri::State;

use crate::database::Database;

/// Catálogo de secciones del sistema. Debe mantenerse sincronizado con
/// `src/utils/permisos.js` del frontend.
pub const TODAS_LAS_SECCIONES: [&str; 21] = [
    "dashboard",
    "ventas",
    "ventas-credito",
    "inventario-tienda",
    "inventario-general",
    "entrantes",
    "almacenes",
    "movimientos",
    "historial",
    "almanaque",
    "reportes",
    "merma",
    "gastos",
    "menu-venta",
    "cadena",
    "negocios",
    "configuracion",
    "empleados",
    "distribuidores",
    "mi-caja",
    "medios-basicos",
];

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Rate limit de PIN en memoria: usuario → {fallos consecutivos, bloqueo_hasta}.
/// Tras `PIN_FALLOS_MAX` fallos consecutivos se bloquea por `PIN_BLOQUEO_SEGUNDOS`.
const PIN_FALLOS_MAX: u32 = 3;
const PIN_BLOQUEO_SEGUNDOS: i64 = 60;

#[derive(Clone, Default, Debug)]
struct EstadoPinRate {
    fallos: u32,
    bloqueo_hasta: Option<i64>,
}

static PIN_RATE_LIMIT: OnceLock<Mutex<HashMap<i64, EstadoPinRate>>> = OnceLock::new();

fn mapa_pin_rate_limit() -> &'static Mutex<HashMap<i64, EstadoPinRate>> {
    PIN_RATE_LIMIT.get_or_init(|| Mutex::new(HashMap::new()))
}

fn ahora_unix() -> i64 {
    chrono::Local::now().timestamp()
}

fn validar_nombre_usuario(nombre: &str) -> Result<String, String> {
    let n = nombre.trim();
    if n.len() < 2 {
        return Err("El nombre del usuario debe tener al menos 2 caracteres".to_string());
    }
    if n.len() > 40 {
        return Err("El nombre del usuario no puede superar los 40 caracteres".to_string());
    }
    Ok(n.to_string())
}

fn validar_pin(pin: &str) -> Result<String, String> {
    let p = pin.trim();
    if p.len() < 4 {
        return Err("El PIN debe tener al menos 4 caracteres".to_string());
    }
    if p.len() > 32 {
        return Err("El PIN no puede superar los 32 caracteres".to_string());
    }
    Ok(p.to_string())
}

fn validar_secciones(secciones: &[String]) -> Result<Vec<String>, String> {
    let mut limpias: Vec<String> = secciones.iter().map(|s| s.trim().to_string()).collect();
    limpias.retain(|s| !s.is_empty());
    limpias.sort();
    limpias.dedup();
    if limpias.is_empty() {
        return Err("El usuario debe tener acceso al menos a una sección".to_string());
    }
    for s in &limpias {
        if !TODAS_LAS_SECCIONES.contains(&s.as_str()) {
            return Err(format!("Sección desconocida: {}", s));
        }
    }
    Ok(limpias)
}

/// ¿El usuario es gerente activo (suma para el anti-bloqueo)?
fn usuario_es_gerente_activo(
    conn: &rusqlite::Connection,
    usuario_id: i64,
) -> Result<bool, String> {
    let n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usuarios WHERE id=?1 AND activo=1 AND es_gerente=1",
            rusqlite::params![usuario_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(n > 0)
}

/// Cuenta gerentes activos excluyendo opcionalmente a uno.
fn contar_gerentes_activos_excepto(
    conn: &rusqlite::Connection,
    excluir_usuario_id: Option<i64>,
) -> Result<i64, String> {
    let sql = match excluir_usuario_id {
        Some(_) => "SELECT COUNT(*) FROM usuarios WHERE activo=1 AND es_gerente=1 AND id<>?1",
        None => "SELECT COUNT(*) FROM usuarios WHERE activo=1 AND es_gerente=1",
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let n: i64 = match excluir_usuario_id {
        Some(id) => stmt
            .query_row(rusqlite::params![id], |row| row.get(0))
            .map_err(|e| e.to_string())?,
        None => stmt
            .query_row([], |row| row.get(0))
            .map_err(|e| e.to_string())?,
    };
    Ok(n)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UsuarioResumen {
    pub id: i64,
    pub nombre: String,
    pub es_gerente: bool,
    pub tiene_pin: bool,
    pub activo: bool,
    pub num_secciones: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UsuarioSesion {
    pub id: i64,
    pub nombre: String,
    pub es_gerente: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AccesosUsuario {
    pub usuario: UsuarioSesion,
    pub secciones: Vec<String>,
}

fn secciones_de_usuario(
    conn: &rusqlite::Connection,
    usuario_id: i64,
) -> Result<Vec<String>, String> {
    let es_gerente: i64 = conn
        .query_row(
            "SELECT es_gerente FROM usuarios WHERE id=?1",
            rusqlite::params![usuario_id],
            |row| row.get(0),
        )
        .map_err(|_| "El usuario no existe".to_string())?;
    if es_gerente == 1 {
        // Acceso total forzado para gerentes.
        return Ok(TODAS_LAS_SECCIONES.iter().map(|s| s.to_string()).collect());
    }
    let mut stmt = conn
        .prepare("SELECT seccion FROM usuario_permisos WHERE usuario_id=?1 ORDER BY seccion")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![usuario_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[tauri::command]
pub fn listar_usuarios(db: State<Database>) -> Result<Vec<UsuarioResumen>, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT u.id, u.nombre, u.es_gerente, u.pin_hash IS NOT NULL, u.activo,
                    (SELECT COUNT(*) FROM usuario_permisos p WHERE p.usuario_id=u.id)
             FROM usuarios u
             ORDER BY u.activo DESC, u.es_gerente DESC, u.nombre",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            let es_gerente: i64 = row.get(2)?;
            let tiene_pin: bool = row.get(3)?;
            let activo: i64 = row.get(4)?;
            let num_permisos: i64 = row.get(5)?;
            Ok(UsuarioResumen {
                id: row.get(0)?,
                nombre: row.get(1)?,
                es_gerente: es_gerente == 1,
                tiene_pin,
                activo: activo == 1,
                num_secciones: if es_gerente == 1 {
                    TODAS_LAS_SECCIONES.len() as i64
                } else {
                    num_permisos
                },
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[tauri::command(async)]
pub async fn crear_usuario(
    db: State<'_, Database>,
    nombre: String,
    pin: Option<String>,
    es_gerente: bool,
) -> Result<i64, String> {
    db.licencia.validar()?;
    let nombre = validar_nombre_usuario(&nombre)?;
    let pin_hash: Option<String> = match pin {
        Some(p) if !p.trim().is_empty() => Some(
            hash(validar_pin(&p)?, DEFAULT_COST).map_err(|e| e.to_string())?,
        ),
        _ => None,
    };
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usuarios WHERE LOWER(nombre)=LOWER(?1)",
            rusqlite::params![nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un usuario con ese nombre".to_string());
    }
    let ts = ahora();
    let id: i64 = conn
        .query_row(
            "INSERT INTO usuarios (nombre, pin_hash, es_gerente, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?4) RETURNING id",
            rusqlite::params![nombre, pin_hash, if es_gerente { 1 } else { 0 }, ts],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command(async)]
pub async fn editar_usuario(
    db: State<'_, Database>,
    id: i64,
    nombre: String,
    activo: bool,
    es_gerente: bool,
) -> Result<(), String> {
    db.licencia.validar()?;
    let nombre = validar_nombre_usuario(&nombre)?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usuarios WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        return Err("El usuario no existe".to_string());
    }
    // Anti-bloqueo: si el usuario es gerente activo y el cambio le quita esa
    // condición, debe quedar al menos otro gerente activo.
    let era_gerente = usuario_es_gerente_activo(&conn, id)?;
    let sera_gerente_activo = activo && es_gerente;
    if era_gerente && !sera_gerente_activo {
        let otros = contar_gerentes_activos_excepto(&conn, Some(id))?;
        if otros == 0 {
            return Err(
                "No se puede quitar el rol de gerente ni desactivar a este usuario: debe existir al menos un gerente activo".to_string(),
            );
        }
    }
    let cambios = conn
        .query_row(
            "SELECT COUNT(*) FROM usuarios WHERE LOWER(nombre)=LOWER(?1) AND id<>?2",
            rusqlite::params![nombre, id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|e| e.to_string())?;
    if cambios > 0 {
        return Err("Ya existe un usuario con ese nombre".to_string());
    }
    let actualizados = conn
        .execute(
            "UPDATE usuarios SET nombre=?1, activo=?2, es_gerente=?3, updated_at=?4 WHERE id=?5",
            rusqlite::params![nombre, if activo { 1 } else { 0 }, if es_gerente { 1 } else { 0 }, ahora(), id],
        )
        .map_err(|e| e.to_string())?;
    if actualizados == 0 {
        return Err("El usuario no existe".to_string());
    }
    Ok(())
}

#[tauri::command(async)]
pub async fn establecer_pin_usuario(
    db: State<'_, Database>,
    id: i64,
    pin: Option<String>,
) -> Result<bool, String> {
    db.licencia.validar()?;
    let pin_hash: Option<String> = match pin {
        Some(p) if !p.trim().is_empty() => Some(
            hash(validar_pin(&p)?, DEFAULT_COST).map_err(|e| e.to_string())?,
        ),
        _ => None,
    };
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let cambios = conn
        .execute(
            "UPDATE usuarios SET pin_hash=?1, updated_at=?2 WHERE id=?3",
            rusqlite::params![pin_hash, ahora(), id],
        )
        .map_err(|e| e.to_string())?;
    if cambios == 0 {
        return Err("El usuario no existe".to_string());
    }
    Ok(pin_hash.is_some())
}

#[tauri::command(async)]
pub async fn eliminar_usuario(db: State<'_, Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        if usuario_es_gerente_activo(conn, id)? {
            let otros = contar_gerentes_activos_excepto(conn, Some(id))?;
            if otros == 0 {
                return Err(
                    "No se puede eliminar a este usuario: debe existir al menos un gerente activo".to_string(),
                );
            }
        }
        // usuario_permisos tiene ON DELETE CASCADE, pero se limpia también
        // por compatibilidad con bases antiguas.
        conn.execute(
            "DELETE FROM usuario_permisos WHERE usuario_id=?1",
            rusqlite::params![id],
        )
        .map_err(|e| e.to_string())?;
        let borrados = conn
            .execute("DELETE FROM usuarios WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;
        if borrados == 0 {
            return Err("El usuario no existe".to_string());
        }
        Ok(())
    })
}

/// Lógica sincrónica de verificación de PIN. Usada por el comando Tauri y
/// por los tests (no requiere un runtime async).
///
/// - `pin_hash IS NULL` (usuario sin PIN): nunca autoriza (`Ok(false)`).
/// - Rate limit en memoria: tras 3 fallos consecutivos se bloquea 60s.
/// - Al acertar se resetean los fallos y se migra un hash legacy SHA-256 a bcrypt.
pub(crate) fn verificar_pin_inner(db: &Database, id: i64, pin: String) -> Result<bool, String> {
    let pin = pin.trim().to_string();

    // Rate limit: mientras el usuario esté bloqueado se rechaza sin consultar
    // el hash. Al expirar el bloqueo se reinicia el contador.
    {
        let mut mapa = mapa_pin_rate_limit().lock().map_err(|e| e.to_string())?;
        let estado = mapa.entry(id).or_default();
        if let Some(hasta) = estado.bloqueo_hasta {
            if ahora_unix() < hasta {
                return Err(
                    "Demasiados intentos fallidos. Usuario bloqueado temporalmente; inténtelo de nuevo en un minuto."
                        .to_string(),
                );
            }
            estado.fallos = 0;
            estado.bloqueo_hasta = None;
        }
    }

    let (resultado, usuario_existe) = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let guardado: Option<Option<String>> = conn
            .query_row(
                "SELECT pin_hash FROM usuarios WHERE id=?1 AND activo=1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .ok();
        let usuario_existe = guardado.is_some();
        let resultado = match guardado {
            None => Ok(false),
            Some(None) => Ok(false), // usuario sin PIN: no autorizar
            Some(Some(stored)) => {
                if stored.starts_with("$2") {
                    verify(&pin, &stored).map_err(|e| e.to_string())
                } else {
                    // Hash legacy (SHA-256 sin salt): migrar a bcrypt al acertar.
                    use sha2::{Digest, Sha256};
                    let mut hasher = Sha256::new();
                    hasher.update(pin.as_bytes());
                    let input_hash = format!("{:x}", hasher.finalize());
                    let ok = input_hash == stored;
                    if ok {
                        if let Ok(new_hash) = hash(&pin, DEFAULT_COST) {
                            let _ = conn.execute(
                                "UPDATE usuarios SET pin_hash=?1, updated_at=?2 WHERE id=?3",
                                rusqlite::params![new_hash, ahora(), id],
                            );
                        }
                    }
                    Ok(ok)
                }
            }
        };
        (resultado, usuario_existe)
    }; // conn se suelta antes de tocar el rate-limit

    match &resultado {
        Ok(true) => {
            // Acierto: resetear fallos y bloqueo.
            let mut mapa = mapa_pin_rate_limit().lock().map_err(|e| e.to_string())?;
            mapa.remove(&id);
        }
        Ok(false) if usuario_existe => {
            // Fallo: contar y bloquear tras 3 consecutivos.
            let mut mapa = mapa_pin_rate_limit().lock().map_err(|e| e.to_string())?;
            let estado = mapa.entry(id).or_default();
            estado.fallos += 1;
            if estado.fallos >= PIN_FALLOS_MAX {
                estado.bloqueo_hasta = Some(ahora_unix() + PIN_BLOQUEO_SEGUNDOS);
            }
        }
        _ => {}
    }
    resultado
}

#[tauri::command(async)]
pub async fn verificar_pin_usuario(
    db: State<'_, Database>,
    id: i64,
    pin: String,
) -> Result<bool, String> {
    verificar_pin_inner(&db, id, pin)
}

#[tauri::command]
pub fn obtener_permisos_usuario(
    db: State<'_, Database>,
    usuario_id: i64,
) -> Result<Vec<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    secciones_de_usuario(&conn, usuario_id)
}

#[tauri::command(async)]
pub async fn guardar_permisos_usuario(
    db: State<'_, Database>,
    usuario_id: i64,
    secciones: Vec<String>,
) -> Result<Vec<String>, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let es_gerente: i64 = conn
            .query_row(
                "SELECT es_gerente FROM usuarios WHERE id=?1",
                rusqlite::params![usuario_id],
                |row| row.get(0),
            )
            .map_err(|_| "El usuario no existe".to_string())?;
        // Los gerentes siempre conservan acceso total.
        let limpias = if es_gerente == 1 {
            TODAS_LAS_SECCIONES.iter().map(|s| s.to_string()).collect()
        } else {
            validar_secciones(&secciones)?
        };
        conn.execute(
            "DELETE FROM usuario_permisos WHERE usuario_id=?1",
            rusqlite::params![usuario_id],
        )
        .map_err(|e| e.to_string())?;
        for s in &limpias {
            conn.execute(
                "INSERT INTO usuario_permisos (usuario_id, seccion) VALUES (?1, ?2)",
                rusqlite::params![usuario_id, s],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(limpias)
    })
}

#[tauri::command]
pub fn obtener_accesos_usuario(
    db: State<'_, Database>,
    id: i64,
) -> Result<AccesosUsuario, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let (nombre, es_gerente): (String, i64) = conn
        .query_row(
            "SELECT nombre, es_gerente FROM usuarios WHERE id=?1 AND activo=1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| "El usuario no existe o está desactivado".to_string())?;
    let secciones = secciones_de_usuario(&conn, id)?;
    Ok(AccesosUsuario {
        usuario: UsuarioSesion {
            id,
            nombre,
            es_gerente: es_gerente == 1,
        },
        secciones,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_acc_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    #[test]
    fn migracion_v33_materializa_permisos_y_elimina_roles() {
        // Database::new corre todas las migraciones (v30 seed + v33).
        let (db, dir) = db_temp("v33");
        let conn = db.conn.lock().unwrap();
        // Las tablas de roles ya no existen; existe usuario_permisos.
        let roles: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('roles','role_permisos')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(roles, 0);
        let up: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='usuario_permisos'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(up, 1);
        // El usuario Gerente quedó marcado gerente con acceso total.
        let es_gerente: i64 = conn
            .query_row(
                "SELECT es_gerente FROM usuarios WHERE nombre='Gerente'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(es_gerente, 1);
        let n_permisos: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usuario_permisos p JOIN usuarios u ON u.id=p.usuario_id WHERE u.nombre='Gerente'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n_permisos, TODAS_LAS_SECCIONES.len() as i64);
        // La columna role_id desapareció.
        let tiene_role_id: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('usuarios') WHERE name='role_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tiene_role_id, 0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn validar_secciones_rechaza_vacias_y_desconocidas() {
        assert!(validar_secciones(&[]).is_err());
        assert!(validar_secciones(&["no-existe".to_string()]).is_err());
        let ok = validar_secciones(&["ventas".to_string(), "ventas".to_string()]).unwrap();
        assert_eq!(ok, vec!["ventas".to_string()]);
    }

    fn insertar_usuario(db: &Database, id: i64, nombre: &str, pin_hash: Option<&str>) -> i64 {
        let conn = db.conn.lock().unwrap();
        conn.query_row(
            "INSERT INTO usuarios (id, nombre, pin_hash, es_gerente, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, 0, 1, ?4, ?4) RETURNING id",
            rusqlite::params![id, nombre, pin_hash, ahora()],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn verificar_pin_rechaza_usuario_sin_pin() {
        let (db, _dir) = db_temp("sin_pin");
        let id = insertar_usuario(&db, 101, "SinPin", None);
        assert_eq!(
            verificar_pin_inner(&db, id, "cualquiera".to_string()),
            Ok(false)
        );
    }

    #[test]
    fn verificar_pin_acierto_y_fallo_bcrypt() {
        let (db, _dir) = db_temp("bcrypt");
        let id = insertar_usuario(
            &db,
            102,
            "BcryptUser",
            Some(&hash("1234", DEFAULT_COST).unwrap()),
        );
        assert_eq!(
            verificar_pin_inner(&db, id, "1234".to_string()),
            Ok(true)
        );
        let stored: String = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT pin_hash FROM usuarios WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert!(stored.starts_with("$2"));
        assert_eq!(
            verificar_pin_inner(&db, id, "0000".to_string()),
            Ok(false)
        );
    }

    #[test]
    fn verificar_pin_bloquea_tras_tres_fallos() {
        let (db, _dir) = db_temp("bloqueo");
        let id = insertar_usuario(
            &db,
            103,
            "BloqueoUser",
            Some(&hash("1234", DEFAULT_COST).unwrap()),
        );
        for _ in 0..3 {
            assert_eq!(
                verificar_pin_inner(&db, id, "wrong".to_string()),
                Ok(false)
            );
        }
        // El cuarto intento, incluso con el PIN correcto, queda bloqueado.
        let res = verificar_pin_inner(&db, id, "1234".to_string());
        assert!(res.is_err());
    }

    #[test]
    fn verificar_pin_resetea_fallos_al_acertar() {
        let (db, _dir) = db_temp("reset");
        let id = insertar_usuario(
            &db,
            104,
            "ResetUser",
            Some(&hash("1234", DEFAULT_COST).unwrap()),
        );
        assert_eq!(
            verificar_pin_inner(&db, id, "a".to_string()),
            Ok(false)
        );
        assert_eq!(
            verificar_pin_inner(&db, id, "b".to_string()),
            Ok(false)
        );
        assert_eq!(
            verificar_pin_inner(&db, id, "1234".to_string()),
            Ok(true)
        );
        for _ in 0..3 {
            assert_eq!(
                verificar_pin_inner(&db, id, "x".to_string()),
                Ok(false)
            );
        }
        let res = verificar_pin_inner(&db, id, "1234".to_string());
        assert!(res.is_err());
    }

    #[test]
    fn verificar_pin_migra_legacy_sha256_a_bcrypt() {
        use sha2::{Digest, Sha256};
        let (db, _dir) = db_temp("legacy");
        let id = insertar_usuario(&db, 105, "LegacyUser", None);
        let mut hasher = Sha256::new();
        hasher.update(b"legacy");
        let legacy = format!("{:x}", hasher.finalize());
        assert!(!legacy.starts_with("$2"));
        // Sobrescribe el pin_hash NULL por el hash legacy para probar la migración.
        db.conn.lock().unwrap().execute(
            "UPDATE usuarios SET pin_hash=?1 WHERE id=?2",
            rusqlite::params![&legacy, id],
        )
        .unwrap();
        // Acierto con el PIN legacy: autoriza y migra a bcrypt.
        assert_eq!(
            verificar_pin_inner(&db, id, "legacy".to_string()),
            Ok(true)
        );
        let stored: String = db
            .conn
            .lock()
            .unwrap()
            .query_row("SELECT pin_hash FROM usuarios WHERE id=?1", rusqlite::params![id], |r| r.get(0))
            .unwrap();
        assert!(stored.starts_with("$2"), "el hash legacy debió migrarse a bcrypt");
        assert_eq!(
            verificar_pin_inner(&db, id, "legacy".to_string()),
            Ok(true)
        );
        assert_eq!(
            verificar_pin_inner(&db, id, "otro".to_string()),
            Ok(false)
        );
    }
}
