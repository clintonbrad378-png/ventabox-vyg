//! Registro persistente de errores e incidencias de la app.
//!
//! Todo error relevante queda grabado en `errores.log` dentro del
//! directorio de datos de la app (el mismo que guarda la licencia y la
//! base de datos), de modo que el desarrollador puede pedir ese archivo
//! o ver los últimos errores desde Configuración > Licencia sin depender
//! de la consola. El archivo rota a `errores.log.1` al superar el tamaño
//! máximo, para que nunca crezca sin límite.
//!
//! Escribir el registro jamás debe tumbar la app: cualquier fallo de E/S
//! al registrar se ignora en silencio (además se deja una copia en stderr
//! para los errores, útil en desarrollo).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const NOMBRE_ARCHIVO: &str = "errores.log";
const MAX_BYTES: u64 = 512 * 1024;

pub fn ruta_errores(app_dir: &Path) -> PathBuf {
    app_dir.join(NOMBRE_ARCHIVO)
}

fn una_linea(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Registra un error (categoría en mayúsculas, p. ej. "LICENCIA", "APP").
pub fn registrar_error(app_dir: &Path, categoria: &str, mensaje: &str) {
    registrar(app_dir, "ERROR", categoria, mensaje);
}

/// Registra un evento informativo relevante (p. ej. licencia activada).
pub fn registrar_info(app_dir: &Path, categoria: &str, mensaje: &str) {
    registrar(app_dir, "INFO", categoria, mensaje);
}

pub fn registrar(app_dir: &Path, nivel: &str, categoria: &str, mensaje: &str) {
    registrar_con_limite(app_dir, nivel, categoria, mensaje, MAX_BYTES);
}

fn registrar_con_limite(app_dir: &Path, nivel: &str, categoria: &str, mensaje: &str, max_bytes: u64) {
    let _ = fs::create_dir_all(app_dir);
    let ruta = ruta_errores(app_dir);
    rotar_si_necesario(&ruta, max_bytes);

    let marca = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let linea = format!(
        "[{}] [{}] [{}] {}\n",
        marca,
        nivel,
        categoria,
        una_linea(mensaje)
    );

    if let Ok(mut archivo) = OpenOptions::new().create(true).append(true).open(&ruta) {
        let _ = archivo.write_all(linea.as_bytes());
    }

    if nivel == "ERROR" {
        eprintln!("[{}] {}", categoria, una_linea(mensaje));
    }
}

fn rotar_si_necesario(ruta: &Path, max_bytes: u64) {
    if max_bytes == 0 {
        return;
    }
    if let Ok(meta) = fs::metadata(ruta) {
        if meta.len() >= max_bytes {
            let destino = ruta.with_extension("log.1");
            let _ = fs::rename(ruta, &destino);
        }
    }
}

/// Lee las últimas `limite` líneas del registro, las más recientes primero.
pub fn leer_recientes(app_dir: &Path, limite: usize) -> Vec<String> {
    let contenido = fs::read_to_string(ruta_errores(app_dir)).unwrap_or_default();
    let mut lineas: Vec<String> = contenido
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.to_string())
        .collect();
    if lineas.len() > limite {
        lineas = lineas.split_off(lineas.len() - limite);
    }
    lineas.reverse();
    lineas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_log(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("applog_test_{}_{}", std::process::id(), nombre));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn registra_errores_en_archivo() {
        let dir = dir_log("escribe");
        registrar_error(&dir, "LICENCIA", "La licencia ha expirado");
        registrar_error(&dir, "APP", "fallo\ncon salto de línea");
        let contenido = fs::read_to_string(ruta_errores(&dir)).unwrap();
        assert!(contenido.contains("[LICENCIA] La licencia ha expirado"), "contenido: {contenido}");
        assert!(contenido.contains("fallo con salto de línea"), "sin saltos literales: {contenido}");
        assert_eq!(contenido.lines().count(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rota_al_superar_el_limite() {
        let dir = dir_log("rota");
        registrar_con_limite(&dir, "ERROR", "LICENCIA", "primer mensaje largo", 10);
        registrar_con_limite(&dir, "ERROR", "LICENCIA", "segundo mensaje", 10);
        let rotado = dir.join("errores.log.1");
        assert!(rotado.exists(), "debe existir el archivo rotado");
        assert!(fs::read_to_string(&rotado).unwrap().contains("primer mensaje largo"));
        assert!(fs::read_to_string(ruta_errores(&dir)).unwrap().contains("segundo mensaje"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn leer_recientes_devuelve_las_ultimas_primero() {
        let dir = dir_log("lee");
        for i in 1..=5 {
            registrar_info(&dir, "APP", &format!("evento {i}"));
        }
        let recientes = leer_recientes(&dir, 2);
        assert_eq!(recientes.len(), 2);
        assert!(recientes[0].contains("evento 5"), "más reciente primero: {:?}", recientes);
        assert!(recientes[1].contains("evento 4"));
        let _ = fs::remove_dir_all(&dir);
    }
}
