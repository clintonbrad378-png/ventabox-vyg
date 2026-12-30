//! Minisecciones configurables del módulo «Vuelve y gana».
//!
//! Claves canónicas: `clientes`, `por_vencer` y `panel`. Se guardan por
//! usuario en la tabla propia `vyg_permisos_usuario` (migración v3), sin
//! claves foráneas hacia tablas existentes.
//!
//! Reglas:
//! - Un usuario gerente (`usuarios.es_gerente = 1`) tiene siempre las tres.
//! - Un usuario no gerente con filas guardadas válidas tiene esas.
//! - Un usuario no gerente con permiso de página `vuelve-y-gana` y sin filas
//!   guardadas obtiene `clientes` por compatibilidad.
//! - Un usuario no gerente sin permiso de página y sin filas obtiene `[]`.
//!
//! Las funciones de datos reciben `&rusqlite::Connection` y NO abren
//! transacciones propias: el comando que guarda las envuelve en
//! `Database::with_transaction`.

use rusqlite::{Connection, OptionalExtension};

use super::sesion::DuenoSesion;

/// Catálogo de minisecciones en orden canónico estable para las respuestas.
pub(crate) const MINISECCIONES_VYG: [&str; 3] = ["clientes", "por_vencer", "panel"];
const SECCION_VUELVE_Y_GANA: &str = "vuelve-y-gana";

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn todas_las_minisecciones() -> Vec<String> {
    MINISECCIONES_VYG.iter().map(|m| m.to_string()).collect()
}

struct UsuarioVyg {
    nombre: String,
    es_gerente: bool,
    activo: bool,
}

fn leer_usuario(conn: &Connection, usuario_id: i64) -> Result<Option<UsuarioVyg>, String> {
    conn.query_row(
        "SELECT nombre, es_gerente, activo FROM usuarios WHERE id = ?1",
        rusqlite::params![usuario_id],
        |row| {
            Ok(UsuarioVyg {
                nombre: row.get(0)?,
                es_gerente: row.get::<_, i64>(1)? == 1,
                activo: row.get::<_, i64>(2)? == 1,
            })
        },
    )
    .optional()
    .map_err(|e| e.to_string())
}

fn tiene_pagina_vuelve_y_gana(
    conn: &Connection,
    usuario_id: i64,
    es_gerente: bool,
) -> Result<bool, String> {
    if es_gerente {
        return Ok(true);
    }
    let filas: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM usuario_permisos
             WHERE usuario_id = ?1 AND seccion = ?2",
            rusqlite::params![usuario_id, SECCION_VUELVE_Y_GANA],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(filas > 0)
}

/// Devuelve `true` si el usuario es gerente o tiene la página
/// `vuelve-y-gana` en `usuario_permisos`. El estado activo del usuario se
/// valida aparte. Un usuario inexistente devuelve `false`.
pub(crate) fn usuario_tiene_seccion_vuelve_y_gana(
    conn: &Connection,
    usuario_id: i64,
) -> Result<bool, String> {
    let Some(usuario) = leer_usuario(conn, usuario_id)? else {
        return Ok(false);
    };
    tiene_pagina_vuelve_y_gana(conn, usuario_id, usuario.es_gerente)
}

fn normalizar_guardadas(entrada: &[String]) -> Vec<String> {
    let mut presentes = [false; MINISECCIONES_VYG.len()];
    for bruto in entrada {
        let clave = bruto.trim();
        if let Some(indice) = MINISECCIONES_VYG.iter().position(|m| *m == clave) {
            presentes[indice] = true;
        }
    }
    MINISECCIONES_VYG
        .iter()
        .enumerate()
        .filter(|(indice, _)| presentes[*indice])
        .map(|(_, miniseccion)| (*miniseccion).to_string())
        .collect()
}

/// Valida las claves contra el catálogo, ignora vacíos, deduplica y ordena
/// canónicamente. Rechaza cualquier clave desconocida.
fn validar_y_ordenar(entrada: &[String]) -> Result<Vec<String>, String> {
    let mut presentes = [false; MINISECCIONES_VYG.len()];
    for bruto in entrada {
        let clave = bruto.trim();
        if clave.is_empty() {
            continue;
        }
        let Some(indice) = MINISECCIONES_VYG.iter().position(|m| *m == clave) else {
            return Err(format!("Minisección desconocida: {}", clave));
        };
        presentes[indice] = true;
    }
    Ok(MINISECCIONES_VYG
        .iter()
        .enumerate()
        .filter(|(indice, _)| presentes[*indice])
        .map(|(_, miniseccion)| (*miniseccion).to_string())
        .collect())
}

fn leer_guardadas(conn: &Connection, usuario_id: i64) -> Result<Vec<String>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT miniseccion FROM vyg_permisos_usuario
             WHERE usuario_id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![usuario_id], |row| row.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut claves = Vec::new();
    for fila in filas {
        claves.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(normalizar_guardadas(&claves))
}

/// Minisecciones efectivas de un usuario según las reglas del módulo.
pub(crate) fn obtener_minisecciones_efectivas(
    conn: &Connection,
    usuario_id: i64,
) -> Result<Vec<String>, String> {
    let usuario = leer_usuario(conn, usuario_id)?
        .ok_or_else(|| "El usuario no existe".to_string())?;
    if usuario.es_gerente {
        return Ok(todas_las_minisecciones());
    }
    let guardadas = leer_guardadas(conn, usuario_id)?;
    if !guardadas.is_empty() {
        return Ok(guardadas);
    }
    if tiene_pagina_vuelve_y_gana(conn, usuario_id, usuario.es_gerente)? {
        return Ok(vec!["clientes".to_string()]);
    }
    Ok(Vec::new())
}

/// Reemplaza las minisecciones guardadas de un usuario.
///
/// - Gerente: devuelve siempre las tres sin exigir ni escribir filas.
/// - No gerente: valida claves, deduplica y ordena canónicamente. Si tiene la
///   página `vuelve-y-gana` y la lista queda vacía devuelve error sin tocar las
///   filas. Si no tiene la página y la lista queda vacía borra sus filas y
///   devuelve `[]`.
pub(crate) fn guardar_minisecciones(
    conn: &Connection,
    usuario_id: i64,
    minisecciones: &[String],
) -> Result<Vec<String>, String> {
    let usuario = leer_usuario(conn, usuario_id)?
        .ok_or_else(|| "El usuario no existe".to_string())?;
    if usuario.es_gerente {
        return Ok(todas_las_minisecciones());
    }

    let claves = validar_y_ordenar(minisecciones)?;
    let tiene_pagina = tiene_pagina_vuelve_y_gana(conn, usuario_id, usuario.es_gerente)?;
    if claves.is_empty() {
        if tiene_pagina {
            return Err(
                "El usuario tiene acceso a Vuelve y gana y debe conservar al menos una minisección"
                    .to_string(),
            );
        }
        conn.execute(
            "DELETE FROM vyg_permisos_usuario WHERE usuario_id = ?1",
            rusqlite::params![usuario_id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(Vec::new());
    }

    conn.execute(
        "DELETE FROM vyg_permisos_usuario WHERE usuario_id = ?1",
        rusqlite::params![usuario_id],
    )
    .map_err(|e| e.to_string())?;
    let fecha = ahora();
    for miniseccion in &claves {
        conn.execute(
            "INSERT INTO vyg_permisos_usuario (usuario_id, miniseccion, created_at)
             VALUES (?1, ?2, ?3)",
            rusqlite::params![usuario_id, miniseccion, &fecha],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(claves)
}

/// Valida que el usuario pueda iniciar la sesión de Vuelve y gana: existe,
/// está activo y es gerente o tiene la página `vuelve-y-gana`. No requiere
/// minisecciones guardadas.
pub(crate) fn autenticar_sesion_vuelve_y_gana(
    conn: &Connection,
    usuario_id: i64,
) -> Result<DuenoSesion, String> {
    let Some(usuario) = leer_usuario(conn, usuario_id)? else {
        return Err("El usuario no existe".to_string());
    };
    if !usuario.activo {
        return Err("El usuario está desactivado".to_string());
    }
    if !tiene_pagina_vuelve_y_gana(conn, usuario_id, usuario.es_gerente)? {
        return Err("El usuario no tiene permiso para entrar a Vuelve y gana".to_string());
    }
    Ok(DuenoSesion {
        usuario_id,
        nombre: usuario.nombre,
    })
}

fn validar_sesion(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
) -> Result<(DuenoSesion, UsuarioVyg), String> {
    let Some(sesion) = sesion else {
        return Err("Se requiere la sesión de Vuelve y gana para esta operación".to_string());
    };
    let Some(usuario) = leer_usuario(conn, sesion.usuario_id)? else {
        return Err("La sesión de Vuelve y gana no es válida: el usuario no existe".to_string());
    };
    if !usuario.activo {
        return Err(
            "La sesión de Vuelve y gana no es válida: el usuario está desactivado".to_string(),
        );
    }
    if !tiene_pagina_vuelve_y_gana(conn, sesion.usuario_id, usuario.es_gerente)? {
        return Err(
            "La sesión de Vuelve y gana no es válida: el usuario no tiene permiso para la sección Vuelve y gana"
                .to_string(),
        );
    }
    let dueno = DuenoSesion {
        usuario_id: sesion.usuario_id,
        nombre: usuario.nombre.clone(),
    };
    Ok((dueno, usuario))
}

/// Revalida la sesión contra la base: usuario existente, activo y gerente o
/// con permiso de página `vuelve-y-gana`. No exige minisecciones concretas.
pub(crate) fn requerir_acceso_vuelve_y_gana(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
) -> Result<DuenoSesion, String> {
    validar_sesion(conn, sesion).map(|(dueno, _)| dueno)
}

/// Revalida la sesión contra la base y exige la minisección indicada. Los
/// gerentes siempre tienen las tres. Devuelve `DuenoSesion` con el nombre
/// actual del usuario en la base para auditoría.
pub(crate) fn requerir_miniseccion(
    conn: &Connection,
    sesion: Option<&DuenoSesion>,
    miniseccion: &str,
) -> Result<DuenoSesion, String> {
    let (dueno, usuario) = validar_sesion(conn, sesion)?;
    if !MINISECCIONES_VYG.contains(&miniseccion) {
        return Err(format!("Minisección desconocida: {}", miniseccion));
    }
    if usuario.es_gerente {
        return Ok(dueno);
    }
    let efectivas = obtener_minisecciones_efectivas(conn, dueno.usuario_id)?;
    if !efectivas.iter().any(|m| m == miniseccion) {
        return Err(format!(
            "La sesión de Vuelve y gana no tiene permiso para la minisección «{}»",
            miniseccion
        ));
    }
    Ok(dueno)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vuelve_y_gana::sesion::pruebas::{
        db_temporal, insertar_usuario, limpiar, otorgar_seccion, quitar_seccion,
    };

    fn claves(valores: &[&str]) -> Vec<String> {
        valores.iter().map(|v| v.to_string()).collect()
    }

    fn contar_filas_guardadas(conn: &Connection, usuario_id: i64) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_permisos_usuario WHERE usuario_id = ?1",
            rusqlite::params![usuario_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn catalogo_canonico_en_orden_estable() {
        assert_eq!(MINISECCIONES_VYG, ["clientes", "por_vencer", "panel"]);
    }

    #[test]
    fn efectivas_gerente_tiene_todas_y_no_gerente_clientes_o_vacio() {
        let (db, dir) = db_temporal("permisos_efectivas");
        {
            let conn = db.conn.lock().unwrap();
            let gerente = insertar_usuario(&conn, "Gerente Efectivas", None, true, true);
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, gerente).unwrap(),
                claves(&["clientes", "por_vencer", "panel"])
            );
            assert!(usuario_tiene_seccion_vuelve_y_gana(&conn, gerente).unwrap());

            let con_pagina = insertar_usuario(&conn, "Con Página", Some("1234"), false, true);
            otorgar_seccion(&conn, con_pagina, "vuelve-y-gana");
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, con_pagina).unwrap(),
                claves(&["clientes"])
            );
            assert!(usuario_tiene_seccion_vuelve_y_gana(&conn, con_pagina).unwrap());

            let sin_pagina = insertar_usuario(&conn, "Sin Página", Some("1234"), false, true);
            assert!(obtener_minisecciones_efectivas(&conn, sin_pagina)
                .unwrap()
                .is_empty());
            assert!(!usuario_tiene_seccion_vuelve_y_gana(&conn, sin_pagina).unwrap());

            assert!(!usuario_tiene_seccion_vuelve_y_gana(&conn, 99999).unwrap());
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, 99999).unwrap_err(),
                "El usuario no existe"
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn guardar_valida_ordena_deduplica_y_reemplaza_filas() {
        let (db, dir) = db_temporal("permisos_guardar");
        {
            let conn = db.conn.lock().unwrap();
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");

            let guardadas = guardar_minisecciones(
                &conn,
                dep,
                &claves(&["panel", " clientes ", "panel"]),
            )
            .unwrap();
            assert_eq!(guardadas, claves(&["clientes", "panel"]));
            assert_eq!(contar_filas_guardadas(&conn, dep), 2);
            let creado: String = conn
                .query_row(
                    "SELECT created_at FROM vyg_permisos_usuario
                     WHERE usuario_id = ?1 AND miniseccion = 'clientes'",
                    rusqlite::params![dep],
                    |row| row.get(0),
                )
                .unwrap();
            assert!(!creado.is_empty());
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, dep).unwrap(),
                claves(&["clientes", "panel"])
            );

            // Reemplazo completo de filas.
            let guardadas = guardar_minisecciones(&conn, dep, &claves(&["por_vencer"])).unwrap();
            assert_eq!(guardadas, claves(&["por_vencer"]));
            assert_eq!(contar_filas_guardadas(&conn, dep), 1);
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, dep).unwrap(),
                claves(&["por_vencer"])
            );

            // Los gerentes siempre devuelven todas sin exigir ni escribir filas.
            let gerente = insertar_usuario(&conn, "Gerente Guardar", None, true, true);
            assert_eq!(
                guardar_minisecciones(&conn, gerente, &[]).unwrap(),
                claves(&["clientes", "por_vencer", "panel"])
            );
            assert_eq!(
                guardar_minisecciones(&conn, gerente, &claves(&["inventada"])).unwrap(),
                claves(&["clientes", "por_vencer", "panel"])
            );
            assert_eq!(contar_filas_guardadas(&conn, gerente), 0);

            // Usuario inexistente.
            assert_eq!(
                guardar_minisecciones(&conn, 99999, &claves(&["clientes"])).unwrap_err(),
                "El usuario no existe"
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn guardar_rechaza_claves_desconocidas_sin_tocar_filas() {
        let (db, dir) = db_temporal("permisos_desconocidas");
        {
            let conn = db.conn.lock().unwrap();
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            guardar_minisecciones(&conn, dep, &claves(&["panel"])).unwrap();

            for entrada in [
                claves(&["panel", "inventada"]),
                claves(&["Clientes"]),
                claves(&["por-vencer"]),
            ] {
                let error = guardar_minisecciones(&conn, dep, &entrada).unwrap_err();
                assert!(
                    error.contains("Minisección desconocida"),
                    "error: {error}"
                );
            }
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, dep).unwrap(),
                claves(&["panel"])
            );
            assert_eq!(contar_filas_guardadas(&conn, dep), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn guardar_lista_vacia_falla_con_pagina_y_limpia_sin_pagina() {
        let (db, dir) = db_temporal("permisos_vacia");
        {
            let conn = db.conn.lock().unwrap();
            let con_pagina = insertar_usuario(&conn, "Con Página", Some("1234"), false, true);
            otorgar_seccion(&conn, con_pagina, "vuelve-y-gana");
            guardar_minisecciones(&conn, con_pagina, &claves(&["clientes", "panel"])).unwrap();

            let error = guardar_minisecciones(&conn, con_pagina, &[]).unwrap_err();
            assert!(
                error.contains("al menos una minisección"),
                "error: {error}"
            );
            assert_eq!(contar_filas_guardadas(&conn, con_pagina), 2);
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, con_pagina).unwrap(),
                claves(&["clientes", "panel"])
            );

            // Sin página pero con filas guardadas: las efectivas son esas filas
            // hasta que se limpie explícitamente.
            let sin_pagina = insertar_usuario(&conn, "Sin Página", Some("1234"), false, true);
            conn.execute(
                "INSERT INTO vyg_permisos_usuario (usuario_id, miniseccion, created_at)
                 VALUES (?1, 'panel', '2026-01-01 09:00:00')",
                rusqlite::params![sin_pagina],
            )
            .unwrap();
            assert_eq!(
                obtener_minisecciones_efectivas(&conn, sin_pagina).unwrap(),
                claves(&["panel"])
            );
            let resultado = guardar_minisecciones(&conn, sin_pagina, &[]).unwrap();
            assert!(resultado.is_empty());
            assert_eq!(contar_filas_guardadas(&conn, sin_pagina), 0);
            assert!(obtener_minisecciones_efectivas(&conn, sin_pagina)
                .unwrap()
                .is_empty());

            // No tener página con lista no vacía valida y guarda las claves.
            let guardadas =
                guardar_minisecciones(&conn, sin_pagina, &claves(&["por_vencer"])).unwrap();
            assert_eq!(guardadas, claves(&["por_vencer"]));
            assert_eq!(contar_filas_guardadas(&conn, sin_pagina), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn requerir_miniseccion_aplica_reglas_a_gerente_y_no_gerente() {
        let (db, dir) = db_temporal("permisos_requerir");
        {
            let conn = db.conn.lock().unwrap();
            let error = requerir_miniseccion(&conn, None, "clientes").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
            assert!(!error.contains("sesión del dueño"), "error: {error}");

            // Gerente activo sin filas: todas las minisecciones permitidas y
            // nombre actual de la BD para auditoría.
            let gerente = insertar_usuario(&conn, "Gerente Original", None, true, true);
            conn.execute(
                "UPDATE usuarios SET nombre = 'Gerente Renombrado' WHERE id = ?1",
                rusqlite::params![gerente],
            )
            .unwrap();
            let sesion_gerente = DuenoSesion {
                usuario_id: gerente,
                nombre: "Nombre Falso".to_string(),
            };
            for miniseccion in MINISECCIONES_VYG {
                let dueno =
                    requerir_miniseccion(&conn, Some(&sesion_gerente), miniseccion).unwrap();
                assert_eq!(dueno.usuario_id, gerente);
                assert_eq!(dueno.nombre, "Gerente Renombrado");
            }

            // No gerente con página y sin filas: default clientes.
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
                assert!(
                    error.contains("sesión de Vuelve y gana"),
                    "error: {error}"
                );
                assert!(error.contains("permiso"), "error: {error}");
            }

            // Con minisecciones guardadas se aplican esas.
            guardar_minisecciones(&conn, dep, &claves(&["panel", "por_vencer"])).unwrap();
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "panel").is_ok());
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "por_vencer").is_ok());
            assert!(requerir_miniseccion(&conn, Some(&sesion_dep), "clientes").is_err());

            // Revocar la página deniega aunque conserve minisecciones.
            quitar_seccion(&conn, dep, "vuelve-y-gana");
            let error =
                requerir_miniseccion(&conn, Some(&sesion_dep), "panel").unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            // No gerente sin página fabricado como sesión.
            let sin_pagina = insertar_usuario(&conn, "Sin Página", Some("1234"), false, true);
            let sesion_sin_pagina = DuenoSesion {
                usuario_id: sin_pagina,
                nombre: "Sin Página".to_string(),
            };
            let error = requerir_miniseccion(&conn, Some(&sesion_sin_pagina), "clientes")
                .unwrap_err();
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            // Desactivado tras iniciar sesión.
            otorgar_seccion(&conn, sin_pagina, "vuelve-y-gana");
            conn.execute(
                "UPDATE usuarios SET activo = 0 WHERE id = ?1",
                rusqlite::params![sin_pagina],
            )
            .unwrap();
            let error = requerir_miniseccion(&conn, Some(&sesion_sin_pagina), "clientes")
                .unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");
            assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

            // Usuario eliminado.
            conn.execute(
                "DELETE FROM usuarios WHERE id = ?1",
                rusqlite::params![sin_pagina],
            )
            .unwrap();
            let error = requerir_miniseccion(&conn, Some(&sesion_sin_pagina), "clientes")
                .unwrap_err();
            assert!(error.contains("no existe"), "error: {error}");

            // Minisección desconocida.
            let error = requerir_miniseccion(&conn, Some(&sesion_gerente), "otra").unwrap_err();
            assert!(error.contains("Minisección desconocida"), "error: {error}");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn autenticar_acepta_activo_con_pagina_y_rechaza_sin_pagina_inactivo_o_inexistente() {
        let (db, dir) = db_temporal("permisos_autenticar");
        {
            let conn = db.conn.lock().unwrap();
            let gerente = insertar_usuario(&conn, "Gerente Login", None, true, true);
            assert_eq!(
                autenticar_sesion_vuelve_y_gana(&conn, gerente).unwrap(),
                DuenoSesion {
                    usuario_id: gerente,
                    nombre: "Gerente Login".to_string(),
                }
            );

            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            assert_eq!(
                autenticar_sesion_vuelve_y_gana(&conn, dep).unwrap(),
                DuenoSesion {
                    usuario_id: dep,
                    nombre: "Dependiente".to_string(),
                }
            );

            let sin_pagina = insertar_usuario(&conn, "Sin Página", Some("1234"), false, true);
            let error = autenticar_sesion_vuelve_y_gana(&conn, sin_pagina).unwrap_err();
            assert!(error.contains("permiso"), "error: {error}");

            let inactivo = insertar_usuario(&conn, "Inactivo", Some("1234"), false, false);
            otorgar_seccion(&conn, inactivo, "vuelve-y-gana");
            let error = autenticar_sesion_vuelve_y_gana(&conn, inactivo).unwrap_err();
            assert!(error.contains("desactivado"), "error: {error}");

            let error = autenticar_sesion_vuelve_y_gana(&conn, 99999).unwrap_err();
            assert!(error.contains("no existe"), "error: {error}");
        }
        drop(db);
        limpiar(&dir);
    }
}
