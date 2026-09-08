use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use chrono::{Days, Local, NaiveDate};
use base64::{engine::general_purpose, Engine as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::fingerprint::get_fingerprint;

const PUBLIC_KEY_B64: &str = "fcq4lcF/qczYaDompzHsPwpgz3u1ama+puTdTRJ54+k=";

/// Resultado válido se cachea durante este lapso para no releer el archivo
/// de licencia en cada comando de escritura.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// Tolerancia para desfases de reloj legítimos (DST, sincronización NTP).
/// Un retroceso mayor a este margen invalida la licencia.
const TOLERANCIA_RELOJ_DIAS: u64 = 2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LicenseData {
    pub cliente: String,
    pub fingerprint: String,
    pub emitida: String,
    pub expira: String,
    pub features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint_method: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LicenseFile {
    pub data: LicenseData,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum LicenseError {
    ArchivoNoEncontrado,
    FormatoInvalido,
    FirmaInvalida,
    FingerprintNoCoincide,
    Expirada,
    ClavePublicaInvalida,
    FingerprintNoObtenido,
}

pub fn default_licencia_path(app_dir: &Path) -> PathBuf {
    app_dir.join("licencia.lic")
}

pub fn error_to_string(e: LicenseError) -> String {
    match e {
        LicenseError::ArchivoNoEncontrado => "No se encontró archivo de licencia".into(),
        LicenseError::FormatoInvalido => "El archivo de licencia tiene un formato inválido".into(),
        LicenseError::FirmaInvalida => "La firma de la licencia no es válida".into(),
        LicenseError::FingerprintNoCoincide => "Esta licencia no corresponde a este equipo".into(),
        LicenseError::Expirada => "La licencia ha expirado".into(),
        LicenseError::ClavePublicaInvalida => "Error interno: clave pública inválida".into(),
        LicenseError::FingerprintNoObtenido => "No se pudo obtener el identificador del equipo".into(),
    }
}

pub fn validar_licencia(ruta: &str) -> Result<LicenseData, LicenseError> {
    let contenido = fs::read_to_string(ruta)
        .map_err(|_| LicenseError::ArchivoNoEncontrado)?;

    let license_file: LicenseFile = serde_json::from_str(&contenido)
        .map_err(|_| LicenseError::FormatoInvalido)?;

    let public_key_bytes = general_purpose::STANDARD
        .decode(PUBLIC_KEY_B64)
        .map_err(|_| LicenseError::ClavePublicaInvalida)?;

    let verifying_key = VerifyingKey::from_bytes(
        public_key_bytes.as_slice().try_into()
            .map_err(|_| LicenseError::ClavePublicaInvalida)?
    ).map_err(|_| LicenseError::ClavePublicaInvalida)?;

    let sig_bytes = general_purpose::STANDARD
        .decode(&license_file.signature)
        .map_err(|_| LicenseError::FormatoInvalido)?;

    let signature = Signature::from_bytes(
        sig_bytes.as_slice().try_into()
            .map_err(|_| LicenseError::FormatoInvalido)?
    );

    let data_json = serde_json::to_string(&license_file.data)
        .map_err(|_| LicenseError::FormatoInvalido)?;

    verifying_key
        .verify(data_json.as_bytes(), &signature)
        .map_err(|_| LicenseError::FirmaInvalida)?;

    let fingerprint_actual = get_fingerprint()
        .map_err(|_| LicenseError::FingerprintNoObtenido)?;

    if fingerprint_actual != license_file.data.fingerprint {
        return Err(LicenseError::FingerprintNoCoincide);
    }

    // Después de verificar que el fingerprint coincide:
    // Aviso informativo si la licencia está vinculada al nombre del equipo.
    // No bloquea la validación, solo advierte que renombrar el equipo la invalidará.
    if license_file.data.fingerprint.starts_with("HOST-") {
        eprintln!(
            "[LICENCIA] Esta licencia está vinculada al nombre del equipo '{}'. \
             Si el equipo es renombrado, la licencia dejará de ser válida.",
            license_file.data.fingerprint
        );
    }

    let emitida = NaiveDate::parse_from_str(&license_file.data.emitida, "%Y-%m-%d")
        .map_err(|_| LicenseError::FormatoInvalido)?;
    let expira = NaiveDate::parse_from_str(&license_file.data.expira, "%Y-%m-%d")
        .map_err(|_| LicenseError::FormatoInvalido)?;

    if emitida > expira {
        return Err(LicenseError::FormatoInvalido);
    }

    if Local::now().date_naive() > expira {
        return Err(LicenseError::Expirada);
    }

    Ok(license_file.data)
}

/// Guardia de licencia gestionada como estado de Tauri.
///
/// Se verifica en cada comando de escritura (firma, fingerprint y vigencia)
/// y además protege contra el retroceso del reloj del sistema: la fecha más
/// alta vista se persiste en un archivo fuera de la base de datos, de modo
/// que cambiar el reloj hacia atrás invalida la licencia.
pub struct LicenseGuard {
    licencia: PathBuf,
    estado: PathBuf,
    cache: Mutex<Option<LicenseData>>,
    verificado_en: Mutex<Option<Instant>>,
}

impl LicenseGuard {
    pub fn new(app_dir: &Path) -> Self {
        Self {
            licencia: default_licencia_path(app_dir),
            estado: app_dir.join(".license_state"),
            cache: Mutex::new(None),
            verificado_en: Mutex::new(None),
        }
    }

    /// Verifica que la licencia sea válida. El resultado correcto se cachea
    /// durante CACHE_TTL para no releer el archivo en cada llamada.
    pub fn validar(&self) -> Result<LicenseData, String> {
        if let (Ok(cache), Ok(verificado)) = (self.cache.lock(), self.verificado_en.lock()) {
            if let (Some(data), Some(instante)) = (cache.as_ref(), *verificado) {
                if instante.elapsed() < CACHE_TTL {
                    return Ok(data.clone());
                }
            }
        }

        let data = validar_licencia(self.licencia.to_str().unwrap_or(""))
            .map_err(error_to_string)?;

        self.verificar_reloj()?;

        if let (Ok(mut cache), Ok(mut verificado)) = (self.cache.lock(), self.verificado_en.lock()) {
            *cache = Some(data.clone());
            *verificado = Some(Instant::now());
        }
        Ok(data)
    }

    /// Descarta la caché (útil tras activar o reemplazar la licencia).
    pub fn invalidar(&self) {
        if let (Ok(mut cache), Ok(mut verificado)) = (self.cache.lock(), self.verificado_en.lock()) {
            *cache = None;
            *verificado = None;
        }
    }

    /// Detecta retroceso del reloj: si la última fecha registrada supera la
    /// fecha actual (más tolerancia), la licencia queda inválida.
    fn verificar_reloj(&self) -> Result<(), String> {
        let hoy = Local::now().date_naive();
        let tope = hoy + Days::new(TOLERANCIA_RELOJ_DIAS);

        let previa: Option<NaiveDate> = fs::read_to_string(&self.estado)
            .ok()
            .and_then(|contenido| NaiveDate::parse_from_str(contenido.trim(), "%Y-%m-%d").ok());

        if let Some(max_anterior) = previa {
            if max_anterior > tope {
                let dias = (max_anterior - tope).num_days();
                let tiempo = if dias == 1 {
                    "en 1 día".to_string()
                } else {
                    format!("en {} días", dias)
                };
                return Err(format!(
                    "El reloj del sistema fue retrocedido. La licencia se desbloqueará automáticamente {} (o restablece la fecha correcta). Ajusta la fecha y hora del equipo y reinicia la aplicación",
                    tiempo
                ));
            }
        }

        let max = match previa {
            Some(p) if p > hoy => p,
            _ => hoy,
        };
        let _ = fs::write(&self.estado, max.to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard_temp(nombre: &str) -> (LicenseGuard, PathBuf) {
        let dir = std::env::temp_dir().join(format!("lic_test_{}_{}", std::process::id(), nombre));
        std::fs::create_dir_all(&dir).unwrap();
        let guard = LicenseGuard::new(&dir);
        (guard, dir)
    }

    #[test]
    fn rollback_rechazado() {
        let (guard, dir) = guard_temp("rollback");
        let manana = (Local::now().date_naive() + Days::new(10)).to_string();
        std::fs::write(dir.join(".license_state"), &manana).unwrap();
        let resultado = guard.verificar_reloj();
        assert!(resultado.is_err(), "Debe rechazar un reloj retrocedido");
    }

    #[test]
    fn rollback_normal_ok() {
        let (guard, dir) = guard_temp("normal");
        let ayer = (Local::now().date_naive() - Days::new(1)).to_string();
        std::fs::write(dir.join(".license_state"), &ayer).unwrap();
        guard.verificar_reloj().expect("Reloj normal debe pasar");
        let escrito = std::fs::read_to_string(dir.join(".license_state")).unwrap();
        assert_eq!(escrito, Local::now().date_naive().to_string());
    }

    #[test]
    fn primera_vez_crea_estado() {
        let (guard, dir) = guard_temp("primera");
        guard.verificar_reloj().expect("Primera vez debe pasar");
        assert!(dir.join(".license_state").exists());
    }

    #[test]
    fn fingerprint_disponible() {
        let fp = crate::fingerprint::get_fingerprint().expect("El fingerprint debe obtenerse");
        assert!(!fp.is_empty());
        // Registra el tipo de método para que sea visible en la salida del test
        if fp.starts_with("HOST-") {
            eprintln!("ADVERTENCIA: fingerprint por hostname: {}", fp);
        } else {
            eprintln!("fingerprint por hardware: {}", fp);
        }
    }
}
