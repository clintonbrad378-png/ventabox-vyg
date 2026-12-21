//! Catálogo configurable de unidades de medida.
//!
//! Es configuración local del equipo: no viaja a Supabase ni a la LAN.
//! `products.unidad_medida` y `store_inventory.unidad_medida` siguen siendo
//! texto libre; el catálogo solo alimenta los selectores del frontend.

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct UnidadMedida {
    pub id: i64,
    pub nombre: String,
}

pub(crate) fn listar_unidades_conn(
    conn: &rusqlite::Connection,
) -> Result<Vec<UnidadMedida>, String> {
    let mut stmt = conn
        .prepare("SELECT id, nombre FROM unidades_medida ORDER BY nombre COLLATE NOCASE")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            Ok(UnidadMedida {
                id: row.get(0)?,
                nombre: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for fila in filas {
        out.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Crea una unidad nueva. Si ya existe (sin distinguir mayúsculas) devuelve un
/// error claro en vez de la fila existente: así el frontend no confunde
/// "ya existía" con "se creó".
pub(crate) fn crear_unidad_conn(
    conn: &rusqlite::Connection,
    nombre: &str,
) -> Result<UnidadMedida, String> {
    let nombre = nombre.trim();
    if nombre.is_empty() {
        return Err("El nombre de la unidad de medida es obligatorio".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO unidades_medida (nombre, created_at) VALUES (?1, ?2)",
        rusqlite::params![nombre, now],
    )
    .map_err(|e| {
        let msg = e.to_string();
        if msg.contains("UNIQUE") {
            format!("Ya existe la unidad de medida '{}'", nombre)
        } else {
            msg
        }
    })?;
    Ok(UnidadMedida {
        id: conn.last_insert_rowid(),
        nombre: nombre.to_string(),
    })
}

#[tauri::command]
pub fn listar_unidades_medida(db: State<Database>) -> Result<Vec<UnidadMedida>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    listar_unidades_conn(&conn)
}

#[tauri::command]
pub fn crear_unidad_medida(db: State<Database>, nombre: String) -> Result<UnidadMedida, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| crear_unidad_conn(conn, &nombre))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_unidades_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    #[test]
    fn catalogo_lista_la_siembra_y_rechaza_duplicados_case_insensitive() {
        let (db, dir) = db_temp("crud");
        let conn = db.conn.lock().unwrap();

        let lista = listar_unidades_conn(&conn).unwrap();
        for esperada in ["Unidades", "KG", "Libras", "G", "Litros"] {
            assert!(
                lista.iter().any(|u| u.nombre == esperada),
                "falta la unidad sembrada {esperada}"
            );
        }

        let nueva = crear_unidad_conn(&conn, "  Onzas  ").unwrap();
        assert_eq!(nueva.nombre, "Onzas");

        // El índice UNIQUE es COLLATE NOCASE: 'onzas' choca con 'Onzas'.
        let duplicada = crear_unidad_conn(&conn, "onzas").unwrap_err();
        assert!(
            duplicada.contains("Ya existe"),
            "error inesperado: {duplicada}"
        );

        let vacia = crear_unidad_conn(&conn, "   ").unwrap_err();
        assert!(
            vacia.contains("obligatorio"),
            "error inesperado: {vacia}"
        );

        let lista = listar_unidades_conn(&conn).unwrap();
        assert_eq!(
            lista
                .iter()
                .filter(|u| u.nombre.eq_ignore_ascii_case("onzas"))
                .count(),
            1
        );
        // Listado ordenado por nombre sin distinguir mayúsculas.
        let nombres: Vec<&str> = lista.iter().map(|u| u.nombre.as_str()).collect();
        assert_eq!(nombres, vec!["G", "KG", "Libras", "Litros", "Onzas", "Unidades"]);

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
