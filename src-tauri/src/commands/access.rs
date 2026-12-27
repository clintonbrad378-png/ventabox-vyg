//! Control de acceso por usuario.
//!
//! Cada usuario tiene su propia lista de secciones permitidas
//! (`usuario_permisos`), configurable por el gerente con una lista dual
//! (Disponibles <-> Permitidas). Los usuarios gerente (`es_gerente=1`)
//! siempre tienen acceso total. Siempre debe existir al menos un gerente
//! activo (anti-bloqueo).

use bcrypt::{hash, verify, DEFAULT_COST};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;

/// Catálogo de secciones del sistema. Debe mantenerse sincronizado con
/// `src/utils/permisos.js` del frontend.
pub const TODAS_LAS_SECCIONES: [&str; 22] = [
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
    "vuelve-y-gana",
];

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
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

#[tauri::command]
pub fn crear_usuario(
    db: State<Database>,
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

#[tauri::command]
pub fn editar_usuario(
    db: State<Database>,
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

#[tauri::command]
pub fn establecer_pin_usuario(
    db: State<Database>,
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

#[tauri::command]
pub fn eliminar_usuario(db: State<Database>, id: i64) -> Result<(), String> {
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

#[tauri::command]
pub fn verificar_pin_usuario(
    db: State<Database>,
    id: i64,
    pin: String,
) -> Result<bool, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let guardado: Option<Option<String>> = conn
        .query_row(
            "SELECT pin_hash FROM usuarios WHERE id=?1 AND activo=1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .ok();
    match guardado {
        None => Ok(false),
        Some(None) => Ok(true),
        Some(Some(stored)) => {
            if stored.starts_with("$2") {
                verify(&pin, &stored).map_err(|e| e.to_string())
            } else {
                // Hash legacy migrado (SHA-256 sin salt): se compara directo.
                // Al coincidir se migra a bcrypt automáticamente.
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
    }
}

#[tauri::command]
pub fn obtener_permisos_usuario(
    db: State<Database>,
    usuario_id: i64,
) -> Result<Vec<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    secciones_de_usuario(&conn, usuario_id)
}

#[tauri::command]
pub fn guardar_permisos_usuario(
    db: State<Database>,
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
    db: State<Database>,
    id: i64,
) -> Result<AccesosUsuario, String> {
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

    #[test]
    fn vuelve_y_gana_esta_en_catalogo_y_es_valida() {
        assert!(TODAS_LAS_SECCIONES.contains(&"vuelve-y-gana"));
        let ok = validar_secciones(&["vuelve-y-gana".to_string()]).unwrap();
        assert_eq!(ok, vec!["vuelve-y-gana".to_string()]);
    }
}
