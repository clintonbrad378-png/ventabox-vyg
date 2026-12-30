//! Configuración del módulo «Vuelve y gana» dentro de la tabla existente
//! `app_config` (claves con prefijo `vyg_`).

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

use super::permisos::requerir_miniseccion;
use super::puntos::normalizar_fecha;
use super::sesion::DuenoSesion;

const CLAVE_MODULO_ACTIVO: &str = "vyg_modulo_activo";
const CLAVE_NOMBRE: &str = "vyg_modulo_nombre";
const CLAVE_FECHA_ACTIVACION: &str = "vyg_fecha_activacion";
const CLAVE_PORCENTAJE_PERDIDA: &str = "vyg_porcentaje_perdida";

const NOMBRE_POR_DEFECTO: &str = "Vuelve y gana";
const PORCENTAJE_PERDIDA_POR_DEFECTO: f64 = 25.0;

fn leer_clave(conn: &Connection, clave: &str) -> Result<Option<String>, String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key = ?1",
        rusqlite::params![clave],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn escribir_clave(conn: &Connection, clave: &str, valor: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
        rusqlite::params![clave, valor],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// El módulo arranca desactivado por defecto.
pub(crate) fn modulo_activo(conn: &Connection) -> Result<bool, String> {
    Ok(matches!(
        leer_clave(conn, CLAVE_MODULO_ACTIVO)?.as_deref(),
        Some("true") | Some("1")
    ))
}

pub(crate) fn nombre_modulo(conn: &Connection) -> Result<String, String> {
    match leer_clave(conn, CLAVE_NOMBRE)? {
        Some(valor) if !valor.trim().is_empty() => Ok(valor),
        _ => Ok(NOMBRE_POR_DEFECTO.to_string()),
    }
}

/// Porcentaje de pérdida estimada sobre el saldo de transferencia. Si falta
/// o es inválido se usa el valor por defecto (25 %).
pub(crate) fn porcentaje_perdida(conn: &Connection) -> Result<f64, String> {
    let parseado = leer_clave(conn, CLAVE_PORCENTAJE_PERDIDA)?
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|p| p.is_finite() && *p >= 0.0);
    Ok(parseado.unwrap_or(PORCENTAJE_PERDIDA_POR_DEFECTO))
}

/// Fecha/hora (`YYYY-MM-DD HH:MM:SS`) en que se activó el módulo; vacía si
/// nunca se activó.
pub(crate) fn fecha_activacion(conn: &Connection) -> Result<String, String> {
    Ok(leer_clave(conn, CLAVE_FECHA_ACTIVACION)?.unwrap_or_default())
}

pub(crate) fn set_modulo_activo(conn: &Connection, activo: bool) -> Result<(), String> {
    escribir_clave(conn, CLAVE_MODULO_ACTIVO, if activo { "true" } else { "false" })
}

pub(crate) fn set_nombre_modulo(conn: &Connection, nombre: &str) -> Result<(), String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err("El nombre del módulo no puede estar vacío".to_string());
    }
    escribir_clave(conn, CLAVE_NOMBRE, nombre)
}

/// Guarda la fecha de activación. Vacío borra la fecha; un valor no vacío se
/// valida y normaliza a `YYYY-MM-DD HH:MM:SS` con el mismo criterio que el
/// resto del módulo.
pub(crate) fn set_fecha_activacion(conn: &Connection, fecha: &str) -> Result<(), String> {
    let fecha = fecha.trim();
    if fecha.is_empty() {
        return escribir_clave(conn, CLAVE_FECHA_ACTIVACION, "");
    }
    let fecha = normalizar_fecha(fecha)?;
    escribir_clave(conn, CLAVE_FECHA_ACTIVACION, &fecha)
}

pub(crate) fn set_porcentaje_perdida(conn: &Connection, porcentaje: f64) -> Result<(), String> {
    if !porcentaje.is_finite() || porcentaje < 0.0 {
        return Err("El porcentaje de pérdida debe ser un número mayor o igual a 0".to_string());
    }
    escribir_clave(conn, CLAVE_PORCENTAJE_PERDIDA, &porcentaje.to_string())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct ConfigModulo {
    pub activo: bool,
    pub nombre: String,
    pub porcentaje_perdida: f64,
    pub fecha_activacion: String,
}

pub(crate) fn obtener_config_modulo(conn: &Connection) -> Result<ConfigModulo, String> {
    Ok(ConfigModulo {
        activo: modulo_activo(conn)?,
        nombre: nombre_modulo(conn)?,
        porcentaje_perdida: porcentaje_perdida(conn)?,
        fecha_activacion: fecha_activacion(conn)?,
    })
}

/// Configura el módulo (requiere sesión de Vuelve y gana con minisección
/// `panel`). Valida todos los campos antes de escribir para no dejar cambios
/// parciales. Al activar fija `fecha_activacion` a `fecha` si el módulo no
/// estaba activo o si la fecha actual está vacía; si ya estaba activo con
/// fecha no la pisa y al desactivar la conserva.
pub(crate) fn configurar_modulo(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
    activo: Option<bool>,
    nombre: Option<&str>,
    porcentaje_perdida: Option<f64>,
    fecha: &str,
) -> Result<ConfigModulo, String> {
    requerir_miniseccion(conn, sesion, "panel")?;
    let fecha = normalizar_fecha(fecha)?;
    let nombre_validado = match nombre {
        Some(n) => {
            let n = n.trim();
            if n.is_empty() {
                return Err("El nombre del módulo no puede estar vacío".to_string());
            }
            Some(n.to_string())
        }
        None => None,
    };
    if let Some(p) = porcentaje_perdida {
        if !p.is_finite() || p < 0.0 {
            return Err(
                "El porcentaje de pérdida debe ser un número mayor o igual a 0".to_string(),
            );
        }
    }

    let estaba_activo = modulo_activo(conn)?;
    if let Some(nuevo_activo) = activo {
        set_modulo_activo(conn, nuevo_activo)?;
        if nuevo_activo {
            let fecha_actual = fecha_activacion(conn)?;
            if !estaba_activo || fecha_actual.trim().is_empty() {
                set_fecha_activacion(conn, &fecha)?;
            }
        }
    }
    if let Some(nombre) = nombre_validado {
        set_nombre_modulo(conn, &nombre)?;
    }
    if let Some(porcentaje) = porcentaje_perdida {
        set_porcentaje_perdida(conn, porcentaje)?;
    }
    obtener_config_modulo(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_cfg_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    fn limpiar(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn modulo_desactivado_por_defecto_y_defaults_de_config() {
        let (db, dir) = db_temporal("defaults");
        {
            let conn = db.conn.lock().unwrap();
            assert!(!modulo_activo(&conn).unwrap());
            assert_eq!(nombre_modulo(&conn).unwrap(), "Vuelve y gana");
            assert_eq!(porcentaje_perdida(&conn).unwrap(), 25.0);
            assert_eq!(fecha_activacion(&conn).unwrap(), "");

            // Valores inválidos o ausentes vuelven al default seguro.
            conn.execute(
                "UPDATE app_config SET value='abc' WHERE key='vyg_porcentaje_perdida'",
                [],
            )
            .unwrap();
            assert_eq!(porcentaje_perdida(&conn).unwrap(), 25.0);
            conn.execute("DELETE FROM app_config WHERE key='vyg_modulo_nombre'", [])
                .unwrap();
            assert_eq!(nombre_modulo(&conn).unwrap(), "Vuelve y gana");
            conn.execute("DELETE FROM app_config WHERE key='vyg_modulo_activo'", [])
                .unwrap();
            assert!(!modulo_activo(&conn).unwrap());
            conn.execute("DELETE FROM app_config WHERE key='vyg_fecha_activacion'", [])
                .unwrap();
            assert_eq!(fecha_activacion(&conn).unwrap(), "");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn setters_guardan_y_los_getters_leen() {
        let (db, dir) = db_temporal("setters");
        {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            set_nombre_modulo(&conn, "  Mi programa  ").unwrap();
            set_fecha_activacion(&conn, "2026-01-01 10:00:00").unwrap();
            set_porcentaje_perdida(&conn, 30.0).unwrap();

            assert!(modulo_activo(&conn).unwrap());
            assert_eq!(nombre_modulo(&conn).unwrap(), "Mi programa");
            assert_eq!(fecha_activacion(&conn).unwrap(), "2026-01-01 10:00:00");
            assert_eq!(porcentaje_perdida(&conn).unwrap(), 30.0);

            assert!(set_nombre_modulo(&conn, "   ").is_err());
            assert!(set_porcentaje_perdida(&conn, -1.0).is_err());
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn set_fecha_activacion_valida_formato_y_permite_vaciarla() {
        let (db, dir) = db_temporal("fecha_activacion");
        {
            let conn = db.conn.lock().unwrap();
            set_fecha_activacion(&conn, " 2026-01-01 10:00:00 ").unwrap();
            assert_eq!(fecha_activacion(&conn).unwrap(), "2026-01-01 10:00:00");

            let error = set_fecha_activacion(&conn, "2026-01-01").unwrap_err();
            assert_eq!(error, "Fecha inválida (use YYYY-MM-DD HH:MM:SS)");
            assert_eq!(
                fecha_activacion(&conn).unwrap(),
                "2026-01-01 10:00:00",
                "una fecha inválida no debe sobrescribir la anterior"
            );

            set_fecha_activacion(&conn, "   ").unwrap();
            assert_eq!(fecha_activacion(&conn).unwrap(), "");
        }
        drop(db);
        limpiar(&dir);
    }

    fn sesion_dueno(conn: &Connection) -> DuenoSesion {
        crate::vuelve_y_gana::sesion::pruebas::crear_gerente_con_sesion(conn, "Dueño Config")
    }

    #[test]
    fn configurar_modulo_exige_sesion_y_miniseccion_panel() {
        let (db, dir) = db_temporal("config_permisos");
        {
            let conn = db.conn.lock().unwrap();
            let fecha = "2026-01-05 10:00:00";

            let error = configurar_modulo(&conn, None, Some(true), None, None, fecha).unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            let cajero = crate::vuelve_y_gana::sesion::pruebas::insertar_usuario(
                &conn,
                "Cajero",
                Some("1234"),
                false,
                true,
            );
            let sesion_cajero = DuenoSesion {
                usuario_id: cajero,
                nombre: "Cajero".to_string(),
            };
            assert!(
                configurar_modulo(&conn, Some(&sesion_cajero), Some(true), None, None, fecha)
                    .is_err()
            );

            let inactivo = crate::vuelve_y_gana::sesion::pruebas::insertar_usuario(
                &conn,
                "Gerente Inactivo",
                Some("1234"),
                true,
                false,
            );
            let sesion_inactivo = DuenoSesion {
                usuario_id: inactivo,
                nombre: "Gerente Inactivo".to_string(),
            };
            assert!(
                configurar_modulo(&conn, Some(&sesion_inactivo), Some(true), None, None, fecha)
                    .is_err()
            );

            let config = obtener_config_modulo(&conn).unwrap();
            assert!(!config.activo);
            assert_eq!(config.fecha_activacion, "");

            // Un gerente activo sin PIN es aceptado.
            let sin_pin = crate::vuelve_y_gana::sesion::pruebas::insertar_usuario(
                &conn,
                "Gerente Sin Pin",
                None,
                true,
                true,
            );
            let sesion_sin_pin = DuenoSesion {
                usuario_id: sin_pin,
                nombre: "Gerente Sin Pin".to_string(),
            };
            let config = configurar_modulo(
                &conn,
                Some(&sesion_sin_pin),
                Some(true),
                None,
                None,
                fecha,
            )
            .unwrap();
            assert!(config.activo);

            // No gerente con página pero sin panel (default clientes) no puede.
            let dep = crate::vuelve_y_gana::sesion::pruebas::insertar_usuario(
                &conn,
                "Dependiente",
                Some("1234"),
                false,
                true,
            );
            crate::vuelve_y_gana::sesion::pruebas::otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let sesion_dep = DuenoSesion {
                usuario_id: dep,
                nombre: "Dependiente".to_string(),
            };
            let error = configurar_modulo(
                &conn,
                Some(&sesion_dep),
                None,
                Some("Sin permiso"),
                None,
                fecha,
            )
            .unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert_eq!(obtener_config_modulo(&conn).unwrap().nombre, "Vuelve y gana");

            // No gerente con página y minisección panel puede configurar.
            crate::vuelve_y_gana::permisos::guardar_minisecciones(
                &conn,
                dep,
                &["panel".to_string()],
            )
            .unwrap();
            let config = configurar_modulo(
                &conn,
                Some(&sesion_dep),
                None,
                Some("Club Dependiente"),
                Some(15.0),
                fecha,
            )
            .unwrap();
            assert_eq!(config.nombre, "Club Dependiente");
            assert_eq!(config.porcentaje_perdida, 15.0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn activar_fija_fecha_activacion_y_no_la_pisa_si_ya_esta_activo() {
        let (db, dir) = db_temporal("config_activacion");
        {
            let conn = db.conn.lock().unwrap();
            let dueno = sesion_dueno(&conn);

            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                None,
                None,
                "2026-01-05 10:00:00",
            )
            .unwrap();
            assert!(config.activo);
            assert_eq!(config.fecha_activacion, "2026-01-05 10:00:00");

            // Ya activo: una nueva configuración no pisa la fecha.
            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("Club VentaBox"),
                None,
                "2026-01-06 10:00:00",
            )
            .unwrap();
            assert_eq!(config.nombre, "Club VentaBox");
            assert_eq!(config.fecha_activacion, "2026-01-05 10:00:00");

            // Desactivar conserva la fecha de activación.
            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(false),
                None,
                None,
                "2026-01-07 10:00:00",
            )
            .unwrap();
            assert!(!config.activo);
            assert_eq!(config.fecha_activacion, "2026-01-05 10:00:00");

            // Reactivar fija la nueva fecha.
            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                None,
                None,
                "2026-01-08 11:30:00",
            )
            .unwrap();
            assert!(config.activo);
            assert_eq!(config.fecha_activacion, "2026-01-08 11:30:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn modulo_ya_activo_con_fecha_vacia_fija_fecha_al_configurar() {
        let (db, dir) = db_temporal("config_activo_fecha_vacia");
        {
            let conn = db.conn.lock().unwrap();
            let dueno = sesion_dueno(&conn);

            // Estado legado/forzado: activo pero sin fecha de activación.
            set_modulo_activo(&conn, true).unwrap();
            set_fecha_activacion(&conn, "").unwrap();
            assert_eq!(fecha_activacion(&conn).unwrap(), "");

            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                None,
                None,
                "2026-01-09 12:00:00",
            )
            .unwrap();
            assert!(config.activo);
            assert_eq!(config.fecha_activacion, "2026-01-09 12:00:00");

            // Ya con fecha, una nueva configuración no la pisa.
            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("Club"),
                None,
                "2026-01-10 12:00:00",
            )
            .unwrap();
            assert_eq!(config.fecha_activacion, "2026-01-09 12:00:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn configurar_modulo_edita_nombre_y_porcentaje_y_valida_sin_cambios_parciales() {
        let (db, dir) = db_temporal("config_validaciones");
        {
            let conn = db.conn.lock().unwrap();
            let dueno = sesion_dueno(&conn);
            let fecha = "2026-01-05 10:00:00";

            let config = configurar_modulo(
                &conn,
                Some(&dueno),
                None,
                Some("  Mi Club  "),
                Some(30.5),
                fecha,
            )
            .unwrap();
            assert_eq!(config.nombre, "Mi Club");
            assert_eq!(config.porcentaje_perdida, 30.5);
            assert!(!config.activo);
            assert_eq!(config.fecha_activacion, "");

            // Validaciones fallidas no deben aplicar otros cambios ni activar.
            assert!(configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("   "),
                Some(10.0),
                fecha
            )
            .is_err());
            let tras_error = obtener_config_modulo(&conn).unwrap();
            assert!(!tras_error.activo);
            assert_eq!(tras_error.nombre, "Mi Club");
            assert_eq!(tras_error.porcentaje_perdida, 30.5);
            assert_eq!(tras_error.fecha_activacion, "");

            assert!(configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("Otro"),
                Some(-1.0),
                fecha
            )
            .is_err());
            assert!(configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("Otro"),
                Some(f64::NAN),
                fecha
            )
            .is_err());
            assert!(configurar_modulo(
                &conn,
                Some(&dueno),
                Some(true),
                Some("Otro"),
                Some(f64::INFINITY),
                fecha
            )
            .is_err());
            let tras_errores = obtener_config_modulo(&conn).unwrap();
            assert_eq!(tras_errores, tras_error);
        }
        drop(db);
        limpiar(&dir);
    }
}
