//! Configuración del módulo «Vuelve y gana» dentro de la tabla existente
//! `app_config` (claves con prefijo `vyg_`).

use rusqlite::{Connection, OptionalExtension};

use super::puntos::normalizar_fecha;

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
}
