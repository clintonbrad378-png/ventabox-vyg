//! Sesión del dueño para el módulo «Vuelve y gana».
//!
//! Dueño = usuario activo con `usuarios.es_gerente = 1` y PIN configurado.
//! El PIN se verifica en Rust (bcrypt, con soporte para el hash legacy SHA-256
//! y migración automática a bcrypt al acertar). La sesión vive en memoria en
//! el estado Tauri `SesionDuenoVyg`; las operaciones sensibles siempre llaman
//! a `requerir_dueno` contra la base para comprobar que el usuario sigue
//! activo, es gerente y conserva PIN.

use std::sync::Mutex;

use bcrypt::{hash, verify, DEFAULT_COST};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct DuenoSesion {
    pub usuario_id: i64,
    pub nombre: String,
}

/// Estado Tauri de la sesión del dueño para «Vuelve y gana».
#[derive(Default)]
pub(crate) struct SesionDuenoVyg {
    sesion: Mutex<Option<DuenoSesion>>,
}

impl SesionDuenoVyg {
    pub(crate) fn leer(&self) -> Result<Option<DuenoSesion>, String> {
        self.sesion
            .lock()
            .map(|guard| guard.clone())
            .map_err(|e| e.to_string())
    }

    pub(crate) fn guardar(&self, sesion: DuenoSesion) -> Result<(), String> {
        let mut guard = self.sesion.lock().map_err(|e| e.to_string())?;
        *guard = Some(sesion);
        Ok(())
    }

    pub(crate) fn cerrar(&self) -> Result<(), String> {
        let mut guard = self.sesion.lock().map_err(|e| e.to_string())?;
        *guard = None;
        Ok(())
    }
}

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Verifica un PIN contra el hash guardado. Soporta bcrypt (`$2...`) y el
/// hash legacy SHA-256 sin salt; si el legacy coincide, migra a bcrypt.
fn verificar_pin(
    conn: &Connection,
    usuario_id: i64,
    pin: &str,
    almacenado: &str,
) -> Result<bool, String> {
    if almacenado.starts_with("$2") {
        return verify(pin, almacenado).map_err(|_| "No se pudo verificar el PIN".to_string());
    }
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(pin.as_bytes());
    let input_hash = format!("{:x}", hasher.finalize());
    if input_hash != almacenado {
        return Ok(false);
    }
    let nuevo_hash = hash(pin, DEFAULT_COST).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE usuarios SET pin_hash = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![nuevo_hash, ahora(), usuario_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Autentica al dueño por `usuario_id` + PIN. Exige que el usuario exista,
/// esté activo, sea gerente y tenga PIN configurado (no vacío).
pub(crate) fn autenticar_dueno(
    conn: &Connection,
    usuario_id: i64,
    pin: &str,
) -> Result<DuenoSesion, String> {
    let fila: Option<(String, Option<String>, i64, i64)> = conn
        .query_row(
            "SELECT nombre, pin_hash, es_gerente, activo
             FROM usuarios WHERE id = ?1",
            rusqlite::params![usuario_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((nombre, pin_hash, es_gerente, activo)) = fila else {
        return Err("El usuario no existe".to_string());
    };
    if activo != 1 {
        return Err("El usuario está desactivado".to_string());
    }
    if es_gerente != 1 {
        return Err("Solo el dueño (usuario gerente) puede entrar a Vuelve y gana".to_string());
    }
    let almacenado = match pin_hash {
        Some(h) if !h.trim().is_empty() => h,
        _ => {
            return Err(
                "El dueño no tiene PIN configurado. Crea un PIN antes de entrar a Vuelve y gana"
                    .to_string(),
            )
        }
    };
    // El PIN se guarda recortado (ver `validar_pin` en `commands/access.rs`);
    // al verificarlo se recorta igual para aceptar espacios alrededor.
    let pin = pin.trim();
    if !verificar_pin(conn, usuario_id, pin, &almacenado)? {
        return Err("PIN incorrecto".to_string());
    }
    Ok(DuenoSesion { usuario_id, nombre })
}

/// Comprueba una sesión de dueño contra la base y devuelve el nombre actual.
/// Rechaza si no hay sesión, el usuario ya no existe, fue desactivado, perdió
/// `es_gerente` o se quedó sin PIN.
pub(crate) fn requerir_dueno(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
) -> Result<DuenoSesion, String> {
    let Some(sesion) = sesion else {
        return Err("Se requiere la sesión del dueño para esta operación".to_string());
    };
    let fila: Option<(String, Option<String>, i64, i64)> = conn
        .query_row(
            "SELECT nombre, pin_hash, es_gerente, activo
             FROM usuarios WHERE id = ?1",
            rusqlite::params![sesion.usuario_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((nombre, pin_hash, es_gerente, activo)) = fila else {
        return Err("La sesión del dueño no es válida: el usuario no existe".to_string());
    };
    if activo != 1 || es_gerente != 1 {
        return Err(
            "La sesión del dueño no es válida: el usuario ya no es un gerente activo".to_string(),
        );
    }
    if !matches!(pin_hash, Some(ref h) if !h.trim().is_empty()) {
        return Err(
            "La sesión del dueño no es válida: el usuario ya no tiene PIN configurado".to_string(),
        );
    }
    Ok(DuenoSesion {
        usuario_id: sesion.usuario_id,
        nombre,
    })
}

#[cfg(test)]
pub(crate) mod pruebas {
    use super::*;
    use crate::database::Database;
    use std::fs;
    use std::path::{Path, PathBuf};

    pub(crate) fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_f4_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    pub(crate) fn limpiar(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    /// Inserta un usuario de prueba. Usa un costo bcrypt bajo para no hacer
    /// lentos los tests; la verificación funciona igual.
    pub(crate) fn insertar_usuario(
        conn: &Connection,
        nombre: &str,
        pin: Option<&str>,
        es_gerente: bool,
        activo: bool,
    ) -> i64 {
        let pin_hash: Option<String> = match pin {
            Some(p) if !p.trim().is_empty() => Some(
                bcrypt::hash(p, 4).expect("hash de PIN de prueba"),
            ),
            _ => None,
        };
        conn.execute(
            "INSERT INTO usuarios
                (nombre, pin_hash, es_gerente, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, '2026-01-01 09:00:00', '2026-01-01 09:00:00')",
            rusqlite::params![
                nombre,
                pin_hash,
                if es_gerente { 1 } else { 0 },
                if activo { 1 } else { 0 }
            ],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    pub(crate) fn crear_gerente_con_sesion(conn: &Connection, nombre: &str) -> DuenoSesion {
        let id = insertar_usuario(conn, nombre, Some("1234"), true, true);
        autenticar_dueno(conn, id, "1234").unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::pruebas::{crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar};
    use super::*;

    #[test]
    fn login_correcto_crea_sesion() {
        let (db, dir) = db_temporal("sesion_login");
        {
            let conn = db.conn.lock().unwrap();
            let id = insertar_usuario(&conn, "Doña Ana", Some("1234"), true, true);
            let sesion = autenticar_dueno(&conn, id, "1234").unwrap();
            assert_eq!(
                sesion,
                DuenoSesion {
                    usuario_id: id,
                    nombre: "Doña Ana".to_string(),
                }
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn login_acepta_pin_con_espacios_alrededor() {
        let (db, dir) = db_temporal("sesion_pin_espacios");
        {
            let conn = db.conn.lock().unwrap();
            let id = insertar_usuario(&conn, "Doña PIN", Some("1234"), true, true);
            let sesion = autenticar_dueno(&conn, id, "  1234  ").unwrap();
            assert_eq!(sesion.usuario_id, id);
            assert_eq!(sesion.nombre, "Doña PIN");
            // Un PIN distinto sigue rechazándose aunque tenga espacios.
            assert!(autenticar_dueno(&conn, id, " 0000 ").is_err());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn login_migra_hash_legacy_sha256_a_bcrypt() {
        let (db, dir) = db_temporal("sesion_legacy");
        {
            let conn = db.conn.lock().unwrap();
            use sha2::{Digest, Sha256};
            let id = insertar_usuario(&conn, "Dueño Legacy", None, true, true);
            let mut hasher = Sha256::new();
            hasher.update(b"9876");
            let legacy = format!("{:x}", hasher.finalize());
            conn.execute(
                "UPDATE usuarios SET pin_hash = ?1 WHERE id = ?2",
                rusqlite::params![legacy, id],
            )
            .unwrap();

            assert!(autenticar_dueno(&conn, id, "0000").is_err());
            let sesion = autenticar_dueno(&conn, id, "9876").unwrap();
            assert_eq!(sesion.usuario_id, id);
            assert_eq!(sesion.nombre, "Dueño Legacy");

            let guardado: String = conn
                .query_row(
                    "SELECT pin_hash FROM usuarios WHERE id = ?1",
                    rusqlite::params![id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(guardado.starts_with("$2"), "PIN legacy debe migrar a bcrypt");
            // Vuelve a autenticar con el hash ya migrado.
            assert!(autenticar_dueno(&conn, id, "9876").is_ok());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn login_rechaza_no_gerente_inactivo_sin_pin_y_pin_incorrecto() {
        let (db, dir) = db_temporal("sesion_rechazos");
        {
            let conn = db.conn.lock().unwrap();

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            assert!(autenticar_dueno(&conn, cajero, "1234").is_err());

            let inactivo = insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            assert!(autenticar_dueno(&conn, inactivo, "1234").is_err());

            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let error = autenticar_dueno(&conn, sin_pin, "1234").unwrap_err();
            assert!(
                error.contains("PIN configurado"),
                "debe pedir crear un PIN: {error}"
            );

            let pin_vacio = insertar_usuario(&conn, "Gerente Pin Vacio", None, true, true);
            conn.execute(
                "UPDATE usuarios SET pin_hash = '' WHERE id = ?1",
                rusqlite::params![pin_vacio],
            )
            .unwrap();
            assert!(autenticar_dueno(&conn, pin_vacio, "1234").is_err());

            let dueno = crear_gerente_con_sesion(&conn, "Dueño");
            let error = autenticar_dueno(&conn, dueno.usuario_id, "0000").unwrap_err();
            assert_eq!(error, "PIN incorrecto");

            assert!(autenticar_dueno(&conn, 99999, "1234").is_err());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn requerir_dueno_valida_sesion_y_cambios_en_bd() {
        let (db, dir) = db_temporal("sesion_requerir");
        {
            let conn = db.conn.lock().unwrap();
            assert!(requerir_dueno(&conn, None).is_err());

            let dueno = crear_gerente_con_sesion(&conn, "Dueña Original");
            let renovada = requerir_dueno(&conn, Some(&dueno)).unwrap();
            assert_eq!(renovada.nombre, "Dueña Original");

            // El nombre se toma de la base si cambió.
            conn.execute(
                "UPDATE usuarios SET nombre = 'Dueña Renombrada' WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert_eq!(
                requerir_dueno(&conn, Some(&dueno)).unwrap().nombre,
                "Dueña Renombrada"
            );

            // Sesión fabricada de un no gerente.
            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            assert!(requerir_dueno(&conn, Some(&sesion_cajero)).is_err());

            // Sesión fabricada de un gerente sin PIN.
            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };
            assert!(requerir_dueno(&conn, Some(&sesion_sin_pin)).is_err());

            // Desactivado después de iniciar sesión.
            conn.execute(
                "UPDATE usuarios SET activo = 0 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert!(requerir_dueno(&conn, Some(&dueno)).is_err());

            // Pierde es_gerente después de iniciar sesión.
            conn.execute(
                "UPDATE usuarios SET activo = 1, es_gerente = 0 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert!(requerir_dueno(&conn, Some(&dueno)).is_err());

            // Recupera gerente pero se queda sin PIN.
            conn.execute(
                "UPDATE usuarios SET es_gerente = 1, pin_hash = NULL WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert!(requerir_dueno(&conn, Some(&dueno)).is_err());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn estado_sesion_guarda_lee_y_cierra() {
        let estado = SesionDuenoVyg::default();
        assert_eq!(estado.leer().unwrap(), None);
        estado
            .guardar(DuenoSesion {
                usuario_id: 7,
                nombre: "Ana".to_string(),
            })
            .unwrap();
        assert_eq!(
            estado.leer().unwrap(),
            Some(DuenoSesion {
                usuario_id: 7,
                nombre: "Ana".to_string(),
            })
        );
        estado.cerrar().unwrap();
        assert_eq!(estado.leer().unwrap(), None);
    }
}
