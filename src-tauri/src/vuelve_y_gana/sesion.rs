//! Sesión de Vuelve y gana.
//!
//! La sesión la puede iniciar cualquier usuario activo con permiso de página
//! `vuelve-y-gana` en `usuario_permisos`, o cualquier gerente
//! (`usuarios.es_gerente = 1`). El módulo no pide PIN: la sesión se crea en
//! Rust comprobando contra la base que el usuario existe, está activo y tiene
//! acceso. La sesión vive en memoria en el estado Tauri `SesionDuenoVyg`.
//! Las operaciones sensibles se validan siempre contra la base con
//! `permisos::requerir_miniseccion`, que además comprueba la minisección
//! requerida (`clientes`, `por_vencer` o `panel`); los gerentes siempre tienen
//! las tres. Los nombres `DuenoSesion`, `SesionDuenoVyg` y los comandos
//! `*_dueno` se conservan por compatibilidad.

use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;

use super::permisos::autenticar_sesion_vuelve_y_gana;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct DuenoSesion {
    pub usuario_id: i64,
    pub nombre: String,
}

/// Estado Tauri de la sesión de «Vuelve y gana».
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

/// Autentica una sesión de Vuelve y gana por `usuario_id`. Exige que el
/// usuario exista, esté activo y sea gerente o tenga permiso de página
/// `vuelve-y-gana`; no requiere PIN ni minisecciones guardadas.
pub(crate) fn autenticar_dueno(
    conn: &Connection,
    usuario_id: i64,
) -> Result<DuenoSesion, String> {
    autenticar_sesion_vuelve_y_gana(conn, usuario_id)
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

    pub(crate) fn otorgar_seccion(conn: &Connection, usuario_id: i64, seccion: &str) {
        conn.execute(
            "INSERT OR IGNORE INTO usuario_permisos (usuario_id, seccion) VALUES (?1, ?2)",
            rusqlite::params![usuario_id, seccion],
        )
        .unwrap();
    }

    pub(crate) fn quitar_seccion(conn: &Connection, usuario_id: i64, seccion: &str) {
        conn.execute(
            "DELETE FROM usuario_permisos WHERE usuario_id = ?1 AND seccion = ?2",
            rusqlite::params![usuario_id, seccion],
        )
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::pruebas::{
        crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar, otorgar_seccion,
        quitar_seccion,
    };
    use super::*;
    use crate::vuelve_y_gana::permisos::{
        guardar_minisecciones, obtener_minisecciones_efectivas, requerir_miniseccion,
    };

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
    fn login_acepta_no_gerente_activo_con_pagina_y_sin_filas() {
        let (db, dir) = db_temporal("sesion_login_no_gerente");
        {
            let conn = db.conn.lock().unwrap();
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion = autenticar_dueno(&conn, dep).unwrap();
            assert_eq!(
                sesion,
                DuenoSesion {
                    usuario_id: dep,
                    nombre: "Dependiente".to_string(),
                }
            );
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, dep).unwrap(),
                vec!["clientes".to_string()]
            );

            // Con minisecciones guardadas también inicia sin PIN.
            guardar_minisecciones(&conn, dep, &["panel".to_string()]).unwrap();
            assert_eq!(autenticar_dueno(&conn, dep).unwrap().usuario_id, dep);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn login_rechaza_sin_pagina_inactivo_e_inexistente() {
        let (db, dir) = db_temporal("sesion_rechazos");
        {
            let conn = db.conn.lock().unwrap();

            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let error = autenticar_dueno(&conn, cajero).unwrap_err();
            assert!(error.contains("permiso"), "error: {error}");
            assert!(!error.contains("sesión del dueño"), "error: {error}");

            let inactivo = insertar_usuario(&conn, "Gerente Inactivo", Some("1234"), true, false);
            let error = autenticar_dueno(&conn, inactivo).unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");

            let inactivo_con_pagina =
                insertar_usuario(&conn, "Dependiente Inactivo", Some("1234"), false, false);
            otorgar_seccion(&conn, inactivo_con_pagina, "vuelve-y-gana");
            let error = autenticar_dueno(&conn, inactivo_con_pagina).unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");

            let error = autenticar_dueno(&conn, 99999).unwrap_err();
            assert!(error.contains("no existe"), "error: {error}");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn requerir_miniseccion_valida_sesion_pagina_y_cambios_en_bd() {
        let (db, dir) = db_temporal("sesion_requerir");
        {
            let conn = db.conn.lock().unwrap();
            let error = requerir_miniseccion(&conn, None, "clientes").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(!error.contains("sesión del dueño"), "error: {error}");

            // Gerente activo sin PIN ni filas: tiene las tres minisecciones.
            let dueno = crear_gerente_con_sesion(&conn, "Dueña Original");
            let renovada = requerir_miniseccion(&conn, Some(&dueno), "panel").unwrap();
            assert_eq!(renovada.nombre, "Dueña Original");

            // El nombre se toma de la base si cambió.
            conn.execute(
                "UPDATE usuarios SET nombre = 'Dueña Renombrada' WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            for miniseccion in ["clientes", "por_vencer", "panel"] {
                assert_eq!(
                    requerir_miniseccion(&conn, Some(&dueno), miniseccion)
                        .unwrap()
                        .nombre,
                    "Dueña Renombrada"
                );
            }

            // Sesión fabricada de un no gerente sin página.
            let cajero = insertar_usuario(&conn, "Cajero", Some("1234"), false, true);
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            let error =
                requerir_miniseccion(&conn, Some(&sesion_cajero), "clientes").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(error.contains("permiso"), "error: {error}");

            // No gerente con página y sin filas: por compatibilidad solo clientes.
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion_dep = DuenoSesion {
                usuario_id: dep,
                nombre: "Dependiente".to_string(),
            };
            assert_eq!(
                requerir_miniseccion(&conn, Some(&sesion_dep), "clientes")
                    .unwrap()
                    .usuario_id,
                dep
            );
            for miniseccion in ["por_vencer", "panel"] {
                let error = requerir_miniseccion(&conn, Some(&sesion_dep), miniseccion)
                    .unwrap_err();
                assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            }

            guardar_minisecciones(
                &conn,
                dep,
                &["panel".to_string(), "por_vencer".to_string()],
            )
            .unwrap();
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "por_vencer").is_ok());
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "panel").is_ok());
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "clientes").is_err());

            // Revocar la página tras iniciar sesión deniega aunque conserve filas.
            quitar_seccion(&conn, dep, "vuelve-y-gana");
            let error =
                requerir_miniseccion(&conn, Some(&sesion_dep), "panel").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(error.contains("permiso"), "error: {error}");

            // Un gerente activo sin PIN es aceptado.
            let sin_pin = insertar_usuario(&conn, "Gerente Sin Pin", None, true, true);
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };
            let renovada = requerir_miniseccion(&conn, Some(&sesion_sin_pin), "panel").unwrap();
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
            assert!(requerir_miniseccion(&conn, Some(&dueno), "panel").is_err());

            // Pierde es_gerente y no tiene página después de iniciar sesión.
            conn.execute(
                "UPDATE usuarios SET activo = 1, es_gerente = 0 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            let error = requerir_miniseccion(&conn, Some(&dueno), "panel").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(error.contains("permiso"), "error: {error}");

            // Recupera gerente sin PIN: sigue siendo válido.
            conn.execute(
                "UPDATE usuarios SET es_gerente = 1, pin_hash = NULL WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            assert_eq!(
                requerir_miniseccion(&conn, Some(&dueno), "panel")
                    .unwrap()
                    .usuario_id,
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
