//! Fotos de producto guardadas SOLO en el dispositivo.
//!
//! Por diseño las fotos nunca se sincronizan por WiFi ni forman parte del
//! catálogo: viven en `app_data_dir/fotos_productos/<product_id>.<ext>` y en
//! la base de datos solo queda la referencia (`product_fotos`). La tabla se
//! crea desde este módulo y no desde `database.rs` para que la copia de
//! `database.rs` siga siendo verbatim respecto a la app grande (control de
//! paridad en `scripts/verificar-paridad.sh`).

use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::database::Database;

/// Carpeta (dentro de app_data_dir) donde viven las imágenes.
const CARPETA_FOTOS: &str = "fotos_productos";

/// Crea la tabla de referencias si falta. Idempotente: se llama en cada
/// arranque desde `lib.rs`.
pub fn asegurar_tabla(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS product_fotos (
            product_id INTEGER PRIMARY KEY REFERENCES products(id) ON DELETE CASCADE,
            archivo TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );",
    )
}

/// Detecta la extensión de la imagen por su firma mágica. La imagen llega ya
/// comprimida desde el frontend (JPEG ~512 px), así que no se decodifica.
pub fn extension_por_firma(datos: &[u8]) -> Option<&'static str> {
    if datos.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if datos.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if datos.starts_with(b"GIF87a") || datos.starts_with(b"GIF89a") {
        Some("gif")
    } else if datos.len() >= 12 && &datos[0..4] == b"RIFF" && &datos[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// Un solo archivo por producto: la versión nueva reemplaza a la anterior.
pub fn nombre_archivo(product_id: i64, ext: &str) -> String {
    format!("{}.{}", product_id, ext)
}

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Ruta de la carpeta de fotos sin crearla (para lecturas).
fn ruta_fotos(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos: {}", e))?;
    Ok(app_dir.join(CARPETA_FOTOS))
}

/// Ruta de la carpeta de fotos, creándola si falta (para escrituras).
fn dir_fotos(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = ruta_fotos(app)?;
    fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear el directorio de fotos: {}", e))?;
    Ok(dir)
}

/// Borra cualquier archivo previo del producto (puede tener otra extensión).
fn borrar_archivos_producto(dir: &PathBuf, product_id: i64) -> Result<(), String> {
    let stem = product_id.to_string();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()), // carpeta inexistente: nada que borrar
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_stem().and_then(|s| s.to_str()) == Some(stem.as_str()) {
            fs::remove_file(&path)
                .map_err(|e| format!("No se pudo borrar la foto anterior: {}", e))?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FotoProducto {
    pub product_id: i64,
    pub archivo: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResumenFotos {
    pub cantidad: i64,
    pub bytes: u64,
}

/// Guarda (o reemplaza) la foto de un producto. `data_base64` puede venir con
/// el encabezado `data:image/...;base64,` de un FileReader.
#[tauri::command]
pub fn guardar_foto_producto(
    app: AppHandle,
    db: State<Database>,
    product_id: i64,
    data_base64: String,
) -> Result<String, String> {
    db.licencia.validar()?;

    let payload = match data_base64.find(',') {
        Some(pos) => &data_base64[pos + 1..],
        None => data_base64.as_str(),
    };
    let datos = base64::engine::general_purpose::STANDARD
        .decode(payload.trim())
        .map_err(|_| "La foto debe codificarse en base64".to_string())?;
    let ext = extension_por_firma(&datos)
        .ok_or_else(|| "La foto debe ser una imagen PNG, JPG, GIF o WEBP".to_string())?;

    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let existe = conn
            .query_row(
                "SELECT 1 FROM products WHERE id=?1",
                rusqlite::params![product_id],
                |_| Ok(()),
            )
            .optional()
            .map_err(|e| e.to_string())?
            .is_some();
        if !existe {
            return Err("El producto no existe".to_string());
        }
    }

    let dir = dir_fotos(&app)?;
    borrar_archivos_producto(&dir, product_id)?;

    let archivo = nombre_archivo(product_id, ext);
    let destino = dir.join(&archivo);
    fs::write(&destino, &datos).map_err(|e| format!("No se pudo guardar la foto: {}", e))?;

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    if let Err(e) = conn.execute(
        "INSERT OR REPLACE INTO product_fotos (product_id, archivo, updated_at) VALUES (?1, ?2, ?3)",
        rusqlite::params![product_id, &archivo, ahora()],
    ) {
        // No dejar un archivo huérfano si falla la referencia en BD.
        let _ = fs::remove_file(&destino);
        return Err(e.to_string());
    }

    Ok(destino.to_string_lossy().to_string())
}

#[tauri::command]
pub fn listar_fotos_productos(db: State<Database>) -> Result<Vec<FotoProducto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare("SELECT product_id, archivo, updated_at FROM product_fotos ORDER BY product_id")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            Ok(FotoProducto {
                product_id: row.get(0)?,
                archivo: row.get(1)?,
                updated_at: row.get(2)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut fotos = Vec::new();
    for fila in filas {
        fotos.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(fotos)
}

#[tauri::command]
pub fn eliminar_foto_producto(
    app: AppHandle,
    db: State<Database>,
    product_id: i64,
) -> Result<(), String> {
    db.licencia.validar()?;

    let dir = ruta_fotos(&app)?;
    borrar_archivos_producto(&dir, product_id)?;

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM product_fotos WHERE product_id=?1",
        rusqlite::params![product_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Totales de la carpeta para la pantalla de Ajustes.
#[tauri::command]
pub fn resumen_fotos(app: AppHandle, _db: State<Database>) -> Result<ResumenFotos, String> {
    let dir = ruta_fotos(&app)?;
    let mut cantidad = 0i64;
    let mut bytes = 0u64;
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    cantidad += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    Ok(ResumenFotos { cantidad, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_extension_por_firma() {
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert_eq!(extension_por_firma(&png), Some("png"));
        assert_eq!(extension_por_firma(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(
            extension_por_firma(b"RIFF\x24\x00\x00\x00WEBPVP8 "),
            Some("webp")
        );
        assert_eq!(extension_por_firma(b"GIF87a......"), Some("gif"));
        assert_eq!(extension_por_firma(b"GIF89a......"), Some("gif"));
        // RIFF que no es WEBP (por ejemplo WAV) no es imagen.
        assert_eq!(extension_por_firma(b"RIFF\x24\x00\x00\x00WAVEfmt "), None);
        assert_eq!(extension_por_firma(b"no es una imagen"), None);
        assert_eq!(extension_por_firma(&[]), None);
    }

    #[test]
    fn nombre_de_archivo_usa_el_product_id() {
        assert_eq!(nombre_archivo(7, "jpg"), "7.jpg");
        assert_eq!(nombre_archivo(123, "png"), "123.png");
        assert_eq!(nombre_archivo(9, "webp"), "9.webp");
    }

    #[test]
    fn asegurar_tabla_es_idempotente() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        // La BD real arranca con PRAGMA foreign_keys=ON (database.rs).
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE products (id INTEGER PRIMARY KEY);
             INSERT INTO products (id) VALUES (1);",
        )
        .unwrap();
        asegurar_tabla(&conn).unwrap();
        conn.execute(
            "INSERT INTO product_fotos (product_id, archivo, updated_at) VALUES (1, '1.jpg', 't')",
            [],
        )
        .unwrap();
        // Segundo arranque: no falla ni borra datos.
        asegurar_tabla(&conn).unwrap();

        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM product_fotos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);

        let mut stmt = conn.prepare("PRAGMA table_info(product_fotos)").unwrap();
        let columnas: Vec<String> = stmt
            .query_map([], |r| r.get(1))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(columnas, vec!["product_id", "archivo", "updated_at"]);

        // ON DELETE CASCADE: al borrar el producto desaparece la referencia.
        conn.execute("DELETE FROM products WHERE id=1", []).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM product_fotos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
}
