//! Sesión del dueño para el módulo «Vuelve y gana».
//!
//! Dueño = usuario activo con `usuarios.es_gerente = 1`. El módulo no pide PIN:
//! la sesión se crea en Rust comprobando contra la base que el usuario existe,
//! está activo y es gerente. La sesión vive en memoria en el estado Tauri
//! `SesionDuenoVyg`; las operaciones sensibles siempre llaman a
//! `requerir_dueno` contra la base para comprobar que el usuario sigue activo
//! y es gerente.

use std::sync::Mutex;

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

/// Autentica al dueño por `usuario_id`. Exige que el usuario exista, esté
/// activo y sea gerente; no requiere PIN.
pub(crate) fn autenticar_dueno(
    conn: &Connection,
    usuario_id: i64,
) -> Result<DuenoSesion, String> {
    let fila: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT nombre, es_gerente, activo
             FROM usuarios WHERE id = ?1",
            rusqlite::params![usuario_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((nombre, es_gerente, activo)) = fila else {
        return Err("El usuario no existe".to_string());
    };
    if activo != 1 {
        return Err("El usuario está desactivado".to_string());
    }
    if es_gerente != 1 {
        return Err("Solo el dueño (usuario gerente) puede entrar a Vuelve y gana".to_string());
    }
    Ok(DuenoSesion { usuario_id, nombre })
}

/// Comprueba una sesión de dueño contra la base y devuelve el nombre actual.
/// Rechaza si no hay sesión, el usuario ya no existe, fue desactivado o perdió
/// `es_gerente`.
pub(crate) fn requerir_dueno(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
) -> Result<DuenoSesion, String> {
    let Some(sesion) = sesion else {
        return Err("Se requiere la sesión del dueño para esta operación".to_string());
    };
    let fila: Option<(String, i64, i64)> = conn
        .query_row(
            "SELECT nombre, es_gerente, activo
             FROM usuarios WHERE id = ?1",
            rusqlite::params![sesion.usuario_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((nombre, es_gerente, activo)) = fila else {
        return Err("La sesión del dueño no es válida: el usuario no existe".to_string());
    };
    if activo != 1 || es_gerente != 1 {
        return Err(
            "La sesión del dueño no es válida: el usuario ya no es un gerente activo".to_string(),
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

    /// Inserta un usuario de prueba. El PIN es opcional y ya no se valida en
    /// el módulo; se conserva el parámetro para reutilizar el helper. Usa un
    /// costo bcrypt bajo para no hacer lentos los tests.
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
        autenticar_dueno(conn, id).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::pruebas::{crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar};
    use super::*;

    #[test]
    fn login_correcto_gerente_activo_con_y_sin_pin() {
        let (db, dir) = db_temporal("sesion_login");
        {
            let conn = db.conn.lock().unwrap();
            let con_pin = insertar_usuario(&conn, "Doña Ana", Some("1234"), true, true);
            let sesion = autenticar_dueno(&conn, con_pin).unwrap();
            assert_eq!(
                sesion,
                DuenoSesion {
                    usuario_id: con_pin,
                    nombre: "Doña Ana".to_string(),
                }
            );

            let sin_pin = insertar_usuario(&conn, "Doña Sin Pin", None, true, true);
            let sesion = autenticar_dueno(&conn, sin_pin).unwrap();
            assert_eq!(
                sesion,
                DuenoSesion {
                    usuario_id: sin_pin,
                    nombre: "Doña Sin Pin".to_string(),
                }
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn login_rechaza_no_gerente_inactivo_e_inexistente() {
        let (db, dir) = db_temporal("sesion_rechazos");
        {
            let conn = db.conn.lock().unwrap();

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let error = autenticar_dueno(&conn, cajero).unwrap_err();
            assert!(error.contains("Solo el dueño"), "error: {error}");

            let inactivo = insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            let error = autenticar_dueno(&conn, inactivo).unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");

            let error = autenticar_dueno(&conn, 99999).unwrap_err();
            assert!(error.contains("no existe"), "error: {error}");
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

            // Un gerente activo sin PIN es aceptado.
            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };
            let renovada = requerir_dueno(&conn, Some(&sesion_sin_pin)).unwrap();
            assert_eq!(
                renovada,
                DuenoSesion {
                    usuario_id: sin_pin,
                    nombre: "Gerente Sin Pin".to_string(),
                }
            );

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

            // Recupera gerente sin PIN: sigue siendo válido.
            conn.execute(
                "UPDATE usuarios SET es_gerente = 1, pin_hash = NULL WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert_eq!(
                requerir_dueno(&conn, Some(&dueno)).unwrap().usuario_id,
                dueno.usuario_id
            );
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
