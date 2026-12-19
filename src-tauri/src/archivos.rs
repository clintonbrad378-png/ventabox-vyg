//! Lectura y escritura de archivos elegidos por el usuario.
//!
//! En Android los diálogos de Tauri (SAF) devuelven URIs `content://` en vez
//! de rutas de disco, y `std::fs` no puede abrirlas. El plugin `fs` sí las
//! resuelve con el `ContentResolver` de Android y en escritorio usa `std::fs`
//! normal, así que todo archivo seleccionado o elegido para guardar debe
//! leerse/escribirse pasando por este módulo.

use std::io::{Read, Write};
use std::str::FromStr;
use tauri::{AppHandle, Runtime};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

/// Abre `ruta` (ruta de disco o URI de Android) en modo lectura.
fn abrir_lectura<R: Runtime>(app: &AppHandle<R>, ruta: &str) -> Result<std::fs::File, String> {
    let mut opciones = OpenOptions::new();
    opciones.read(true);
    app.fs()
        .open(parsear_ruta(ruta), opciones)
        .map_err(|e| format!("No se pudo abrir el archivo: {}", e))
}

/// Abre `ruta` (ruta de disco o URI de Android) para escribir, creando o
/// truncando el archivo destino.
fn abrir_escritura<R: Runtime>(app: &AppHandle<R>, ruta: &str) -> Result<std::fs::File, String> {
    let mut opciones = OpenOptions::new();
    opciones.write(true).create(true).truncate(true);
    app.fs()
        .open(parsear_ruta(ruta), opciones)
        .map_err(|e| format!("No se pudo abrir el archivo para escritura: {}", e))
}

/// Interpreta la ruta recibida como ruta de disco o como URI (`content://`,
/// `file://`). `FilePath::from_str` es infalible: si no es URL es `Path`.
fn parsear_ruta(ruta: &str) -> FilePath {
    FilePath::from_str(ruta).unwrap_or_else(|_| FilePath::Path(ruta.into()))
}

/// Lee el contenido completo de una ruta de disco o de un URI de Android.
pub fn leer_bytes<R: Runtime>(app: &AppHandle<R>, ruta: &str) -> Result<Vec<u8>, String> {
    let mut archivo = abrir_lectura(app, ruta)?;
    let mut contenido = Vec::new();
    archivo
        .read_to_end(&mut contenido)
        .map_err(|e| format!("No se pudo leer el archivo: {}", e))?;
    Ok(contenido)
}

/// Escribe `datos` en una ruta de disco o en un URI de Android, creando o
/// truncando el archivo destino.
pub fn escribir_bytes<R: Runtime>(
    app: &AppHandle<R>,
    ruta: &str,
    datos: &[u8],
) -> Result<(), String> {
    let mut archivo = abrir_escritura(app, ruta)?;
    archivo
        .write_all(datos)
        .map_err(|e| format!("No se pudo escribir el archivo: {}", e))?;
    archivo
        .flush()
        .map_err(|e| format!("No se pudo guardar el archivo: {}", e))?;
    Ok(())
}

/// Copia el contenido de `origen` a `destino` en bloques (sin cargar el
/// archivo completo en memoria). Ambos pueden ser rutas de disco o URIs.
pub fn copiar<R: Runtime>(
    app: &AppHandle<R>,
    origen: &str,
    destino: &str,
) -> Result<(), String> {
    let mut entrada = abrir_lectura(app, origen)?;
    let mut salida = abrir_escritura(app, destino)?;
    std::io::copy(&mut entrada, &mut salida)
        .map_err(|e| format!("No se pudo copiar el archivo: {}", e))?;
    salida
        .flush()
        .map_err(|e| format!("No se pudo guardar el archivo: {}", e))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distingue_rutas_de_disco_y_uris() {
        assert!(matches!(parsear_ruta("/tmp/archivo.lic"), FilePath::Path(_)));
        assert!(matches!(parsear_ruta("C:\\Users\\Jorge\\licencia.lic"), FilePath::Path(_)));
        assert!(matches!(
            parsear_ruta("content://com.android.providers.downloads.documents/document/42"),
            FilePath::Url(_)
        ));
        assert!(matches!(parsear_ruta("file:///tmp/archivo.pdf"), FilePath::Url(_)));
    }
}
