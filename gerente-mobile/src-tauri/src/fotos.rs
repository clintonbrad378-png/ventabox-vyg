//! Fotos de producto guardadas SOLO en el dispositivo.
//!
//! Por diseño las fotos nunca se sincronizan por WiFi ni forman parte del
//! catálogo: viven en `app_data_dir/fotos_productos/<product_id>.<ext>` y en
//! la base de datos solo queda la referencia (`product_fotos`). La tabla se
//! crea desde este módulo y no desde `database.rs` para que la copia de
//! `database.rs` siga siendo verbatim respecto a la app grande (control de
//! paridad en `scripts/verificar-paridad.sh`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Borra los archivos previos del producto (pueden tener otra extensión),
/// excepto `conservar` (la versión recién escrita). Se llama DESPUÉS del
/// upsert: si la escritura del archivo nuevo falla, la fila sigue apuntando a
/// un archivo existente.
fn borrar_archivos_producto(
    dir: &Path,
    product_id: i64,
    conservar: Option<&str>,
) -> Result<(), String> {
    let stem = product_id.to_string();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(()), // carpeta inexistente: nada que borrar
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let es_del_producto = path.file_stem().and_then(|s| s.to_str()) == Some(stem.as_str());
        let es_la_nueva = conservar.is_some()
            && path.file_name().and_then(|n| n.to_str()) == conservar;
        if es_del_producto && !es_la_nueva {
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
    let archivo = nombre_archivo(product_id, ext);
    let destino = dir.join(&archivo);
    // 1) Archivo nuevo: si falla, la fila anterior y su archivo quedan intactos.
    fs::write(&destino, &datos).map_err(|e| format!("No se pudo guardar la foto: {}", e))?;

    // 2) Referencia en BD.
    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO product_fotos (product_id, archivo, updated_at) VALUES (?1, ?2, ?3)",
            rusqlite::params![product_id, &archivo, ahora()],
        )
        .map_err(|e| e.to_string())?;
    }

    // 3) Recién ahora se borran las versiones viejas con otra extensión.
    borrar_archivos_producto(&dir, product_id, Some(&archivo))?;

    Ok(destino.to_string_lossy().to_string())
}

#[tauri::command]
pub fn listar_fotos_productos(
    app: AppHandle,
    db: State<Database>,
) -> Result<Vec<FotoProducto>, String> {
    let dir = ruta_fotos(&app)?;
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
        let foto = fila.map_err(|e| e.to_string())?;
        // Referencias rotas (archivo borrado a mano o por el sistema): no se
        // muestran en la UI.
        if dir.join(&foto.archivo).is_file() {
            fotos.push(foto);
        }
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
    borrar_archivos_producto(&dir, product_id, None)?;

    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "DELETE FROM product_fotos WHERE product_id=?1",
        rusqlite::params![product_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Archivos referenciados por la BD (`product_id`, `archivo`).
fn referencias(conn: &rusqlite::Connection) -> Result<Vec<(i64, String)>, String> {
    let mut stmt = conn
        .prepare("SELECT product_id, archivo FROM product_fotos ORDER BY product_id")
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for fila in filas {
        items.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(items)
}

/// Cuenta solo referencias cuyo archivo existe, sumando su tamaño real en
/// disco. Las filas sin archivo (referencias rotas) no cuentan.
fn contar_referencias(dir: &Path, conn: &rusqlite::Connection) -> Result<ResumenFotos, String> {
    let mut cantidad = 0i64;
    let mut bytes = 0u64;
    for (_, archivo) in referencias(conn)? {
        if let Ok(meta) = fs::metadata(dir.join(&archivo)) {
            if meta.is_file() {
                cantidad += 1;
                bytes += meta.len();
            }
        }
    }
    Ok(ResumenFotos { cantidad, bytes })
}

/// Borra archivos de la carpeta que no tienen fila en `product_fotos`
/// (huérfanos de escrituras fallidas o de filas eliminadas). Idempotente:
/// devuelve cuántos borró.
fn limpiar_huerfanos(dir: &Path, conn: &rusqlite::Connection) -> Result<usize, String> {
    let referenciados: HashSet<String> = referencias(conn)?
        .into_iter()
        .map(|(_, archivo)| archivo)
        .collect();
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Ok(0), // carpeta inexistente: nada que limpiar
    };
    let mut borrados = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(nombre) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !referenciados.contains(nombre) {
            fs::remove_file(&path)
                .map_err(|e| format!("No se pudo borrar la foto huérfana: {}", e))?;
            borrados += 1;
        }
    }
    Ok(borrados)
}

/// Totales para la pantalla de Ajustes: solo referencias existentes, con su
/// tamaño real en disco, y de paso limpia los archivos huérfanos.
#[tauri::command]
pub fn resumen_fotos(app: AppHandle, db: State<Database>) -> Result<ResumenFotos, String> {
    let dir = ruta_fotos(&app)?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let resumen = contar_referencias(&dir, &conn)?;
    limpiar_huerfanos(&dir, &conn)?;
    Ok(resumen)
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
    fn limpieza_conserva_la_foto_nueva() {
        let dir = std::env::temp_dir().join(format!("vb_fotos_limpieza_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("7.png"), b"vieja").unwrap();
        fs::write(dir.join("7.jpg"), b"nueva").unwrap();
        fs::write(dir.join("8.jpg"), b"otro").unwrap();

        borrar_archivos_producto(&dir, 7, Some("7.jpg")).unwrap();
        assert!(dir.join("7.jpg").exists(), "la foto nueva se conserva");
        assert!(!dir.join("7.png").exists(), "la vieja extensión se borra");
        assert!(dir.join("8.jpg").exists(), "otro producto no se toca");

        borrar_archivos_producto(&dir, 7, None).unwrap();
        assert!(!dir.join("7.jpg").exists());
        assert!(dir.join("8.jpg").exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resumen_ignora_referencias_sin_archivo_y_limpia_huerfanos() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE products (id INTEGER PRIMARY KEY);
             INSERT INTO products (id) VALUES (1), (2), (9);",
        )
        .unwrap();
        asegurar_tabla(&conn).unwrap();
        let dir = std::env::temp_dir().join(format!("vb_fotos_huerfanos_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("1.jpg"), b"abc").unwrap();
        fs::write(dir.join("2.jpg"), b"de").unwrap();
        fs::write(dir.join("huerfano.png"), b"xyz").unwrap();
        conn.execute(
            "INSERT INTO product_fotos (product_id, archivo, updated_at)
             VALUES (1, '1.jpg', 't'), (2, '2.jpg', 't'), (9, '9.jpg', 't')",
            [],
        )
        .unwrap();

        let resumen = contar_referencias(&dir, &conn).unwrap();
        assert_eq!(resumen.cantidad, 2, "la referencia rota 9.jpg no cuenta");
        assert_eq!(resumen.bytes, 5);

        assert_eq!(limpiar_huerfanos(&dir, &conn).unwrap(), 1);
        assert!(!dir.join("huerfano.png").exists());
        assert!(dir.join("1.jpg").exists());
        assert!(dir.join("2.jpg").exists());
        assert_eq!(limpiar_huerfanos(&dir, &conn).unwrap(), 0, "idempotente");
        fs::remove_dir_all(&dir).ok();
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
