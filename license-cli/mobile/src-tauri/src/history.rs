//! Historial local de licencias emitidas (`app_data_dir/historial.json`).
//!
//! Guarda el JSON firmado completo de cada licencia para poder reexportarla o
//! copiarla sin necesitar la clave privada. La entrada más reciente va primero.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};

use crate::license::LicenciaEmitida;

const ARCHIVO_HISTORIAL: &str = "historial.json";
const MAX_ENTRADAS: usize = 2000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntradaHistorial {
    pub id: String,
    pub cliente: String,
    pub fingerprint: String,
    pub emitida: String,
    pub expira: String,
    pub dias: u32,
    /// Fecha y hora local en que se emitió desde esta app.
    pub generada_en: String,
    /// Contenido exacto del archivo `.lic` (JSON firmado con 2 espacios).
    pub json: String,
}

fn ruta_historial(app_dir: &Path) -> PathBuf {
    app_dir.join(ARCHIVO_HISTORIAL)
}

fn leer(app_dir: &Path) -> Vec<EntradaHistorial> {
    let Ok(contenido) = fs::read_to_string(ruta_historial(app_dir)) else {
        return Vec::new();
    };
    // Un historial dañado no debe impedir emitir licencias: se trata como vacío.
    serde_json::from_str(&contenido).unwrap_or_default()
}

fn escribir(app_dir: &Path, entradas: &[EntradaHistorial]) -> Result<(), String> {
    fs::create_dir_all(app_dir)
        .map_err(|e| format!("No se pudo crear el directorio de datos: {}", e))?;
    let contenido = serde_json::to_string_pretty(entradas)
        .map_err(|e| format!("No se pudo serializar el historial: {}", e))?;
    let destino = ruta_historial(app_dir);
    let temporal = app_dir.join("historial.json.tmp");
    fs::write(&temporal, contenido)
        .map_err(|e| format!("No se pudo guardar el historial: {}", e))?;
    if fs::rename(&temporal, &destino).is_err() {
        let _ = fs::remove_file(&destino);
        fs::rename(&temporal, &destino).map_err(|e| {
            let _ = fs::remove_file(&temporal);
            format!("No se pudo guardar el historial: {}", e)
        })?;
    }
    Ok(())
}

/// Agrega una licencia recién emitida al inicio del historial.
pub fn agregar(
    app_dir: &Path,
    emitida: &LicenciaEmitida,
    dias: u32,
) -> Result<EntradaHistorial, String> {
    let mut entradas = leer(app_dir);
    let entrada = EntradaHistorial {
        id: format!(
            "{}-{:08x}",
            Utc::now().timestamp_millis(),
            rand::random::<u32>()
        ),
        cliente: emitida.data.cliente.clone(),
        fingerprint: emitida.data.fingerprint.clone(),
        emitida: emitida.data.emitida.clone(),
        expira: emitida.data.expira.clone(),
        dias,
        generada_en: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        json: emitida.json.clone(),
    };
    entradas.insert(0, entrada.clone());
    entradas.truncate(MAX_ENTRADAS);
    escribir(app_dir, &entradas)?;
    Ok(entrada)
}

/// Devuelve las licencias del historial, la más reciente primero.
pub fn listar(app_dir: &Path) -> Vec<EntradaHistorial> {
    leer(app_dir)
}

pub fn borrar(app_dir: &Path, id: &str) -> Result<(), String> {
    let mut entradas = leer(app_dir);
    let antes = entradas.len();
    entradas.retain(|e| e.id != id);
    if entradas.len() == antes {
        return Err("La licencia ya no está en el historial.".into());
    }
    escribir(app_dir, &entradas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::{generar_licencia_con_fecha, parse_seed};
    use chrono::NaiveDate;

    const SEED_B64: &str = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA=";

    fn dir_temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ventabox_lic_hist_test_{}_{}",
            std::process::id(),
            nombre
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn licencia(cliente: &str) -> LicenciaEmitida {
        let seed = parse_seed(SEED_B64).unwrap();
        let hoy = NaiveDate::from_ymd_opt(2026, 12, 17).unwrap();
        generar_licencia_con_fecha(cliente, "fp-123", 30, hoy, &seed).unwrap()
    }

    #[test]
    fn agregar_listar_y_borrar() {
        let dir = dir_temporal("crud");
        assert!(listar(&dir).is_empty());

        let l1 = licencia("Primero");
        let e1 = agregar(&dir, &l1, 30).unwrap();
        let l2 = licencia("Segundo");
        let e2 = agregar(&dir, &l2, 30).unwrap();

        // Más reciente primero y con el JSON firmado completo.
        let lista = listar(&dir);
        assert_eq!(lista.len(), 2);
        assert_eq!(lista[0].id, e2.id);
        assert_eq!(lista[1].id, e1.id);
        assert_eq!(lista[0].cliente, "Segundo");
        assert_eq!(lista[0].json, l2.json);
        assert_eq!(lista[0].expira, "2027-01-16");
        assert!(!lista[0].generada_en.is_empty());

        // Sobrevive a releer desde disco.
        assert_eq!(listar(&dir).len(), 2);

        borrar(&dir, &e1.id).unwrap();
        let lista = listar(&dir);
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].id, e2.id);
        assert!(borrar(&dir, &e1.id).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn historial_danado_no_bloquea() {
        let dir = dir_temporal("danado");
        fs::write(dir.join(ARCHIVO_HISTORIAL), "[{ roto").unwrap();
        assert!(listar(&dir).is_empty());
        let e = agregar(&dir, &licencia("Nuevo"), 30).unwrap();
        assert_eq!(listar(&dir).len(), 1);
        assert_eq!(listar(&dir)[0].id, e.id);
        let _ = fs::remove_dir_all(&dir);
    }
}
