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
    DemoYaUtilizada,
    DemoExpirada,
    DemoInvalida,
    LicenciaActiva,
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
        LicenseError::DemoYaUtilizada => "Este equipo ya utilizó su período de prueba de 7 días".into(),
        LicenseError::DemoExpirada => "El período de prueba ha terminado. Activa una licencia para continuar".into(),
        LicenseError::DemoInvalida => "El archivo de prueba no es válido para este equipo".into(),
        LicenseError::LicenciaActiva => "Ya tienes una licencia activa, no necesitas la versión de prueba".into(),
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

/// Duración del período de prueba demo, en días.
const DEMO_DIAS: i64 = 7;

/// Sal para el código de integridad del archivo demo.
/// Es anti-manipulación casual (editar fechas a mano), no seguridad
/// criptográfica: quien descompile la app podría regenerarlo. Para el
/// caso de uso (pruebas de 7 días en pequeños negocios) es suficiente.
const DEMO_SAL: &str = "VentaBox-demo-v1";

/// Contenido del archivo demo. No va firmado con ed25519 (la llave privada
/// vive solo en la herramienta externa del desarrollador); se protege con
/// un hash de integridad atado al fingerprint del equipo.
#[derive(Debug, Serialize, Deserialize)]
struct DemoData {
    fingerprint: String,
    inicio: String,
    fin: String,
    hash: String,
}

pub fn default_demo_path(app_dir: &Path) -> PathBuf {
    app_dir.join("demo.json")
}

/// Marca persistente de que el equipo ya usó su demo. Sobrevive al borrado
/// o vencimiento del demo.json, así la prueba es una sola vez por equipo.
/// (Vive junto a la base de datos: borrarlo a mano es posible pero engorroso,
//  y borrar toda la carpeta pierde también los datos del negocio.)
fn demo_marca_path(app_dir: &Path) -> PathBuf {
    app_dir.join(".demo_usada")
}

fn sha_hex(texto: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(texto.as_bytes());
    format!("{:x}", hasher.finalize())
}

fn demo_hash(fingerprint: &str, inicio: &str, fin: &str) -> String {
    sha_hex(&format!("{}|{}|{}|{}", fingerprint, inicio, fin, DEMO_SAL))
}

/// Indica si el equipo aún puede generar su demo (no la ha usado nunca).
pub fn demo_disponible(app_dir: &Path) -> bool {
    !demo_marca_path(app_dir).exists()
}

/// Días calendario restantes hasta `expira` (formato %Y-%m-%d). Nunca negativo.
pub fn dias_restantes(expira: &str) -> Option<i64> {
    let fin = NaiveDate::parse_from_str(expira, "%Y-%m-%d").ok()?;
    Some((fin - Local::now().date_naive()).num_days().max(0))
}

/// Genera la licencia demo de 7 días atada a este equipo. Una sola vez por
/// equipo y solo si no hay una licencia real válida.
pub fn generar_demo(app_dir: &Path) -> Result<LicenseData, LicenseError> {
    let fp = get_fingerprint().map_err(|_| LicenseError::FingerprintNoObtenido)?;

    let ruta_lic = default_licencia_path(app_dir);
    if ruta_lic.exists() {
        // Si ya hay un archivo de licencia (válido o no), no se genera demo:
        // una licencia vencida o manipulada no debe convertirse en prueba nueva.
        return match validar_licencia(ruta_lic.to_str().unwrap_or("")) {
            Ok(_) => Err(LicenseError::LicenciaActiva),
            Err(e) => Err(e),
        };
    }

    if demo_marca_path(app_dir).exists() {
        return Err(LicenseError::DemoYaUtilizada);
    }

    let hoy = Local::now().date_naive();
    let inicio = hoy.to_string();
    let fin = (hoy + Days::new(DEMO_DIAS as u64)).to_string();

    let demo = DemoData {
        fingerprint: fp.clone(),
        inicio: inicio.clone(),
        fin: fin.clone(),
        hash: demo_hash(&fp, &inicio, &fin),
    };

    let contenido = serde_json::to_string_pretty(&demo)
        .map_err(|_| LicenseError::FormatoInvalido)?;
    fs::create_dir_all(app_dir).map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    fs::write(default_demo_path(app_dir), &contenido)
        .map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    // La marca se escribe al final: si algo falló antes, se puede reintentar.
    fs::write(demo_marca_path(app_dir), &fp)
        .map_err(|_| LicenseError::ArchivoNoEncontrado)?;

    eprintln!("[LICENCIA] Demo de {} días generada para este equipo (vence {})", DEMO_DIAS, fin);

    Ok(LicenseData {
        cliente: "DEMO".to_string(),
        fingerprint: fp,
        emitida: inicio,
        expira: fin,
        features: Vec::new(),
        fingerprint_method: Some("demo".to_string()),
    })
}

/// Valida el archivo demo instalado (integridad, equipo y vigencia).
pub fn validar_demo(app_dir: &Path) -> Result<LicenseData, LicenseError> {
    let contenido = fs::read_to_string(default_demo_path(app_dir))
        .map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    let demo: DemoData = serde_json::from_str(&contenido)
        .map_err(|_| LicenseError::DemoInvalida)?;

    // Integridad: detecta edición manual de fechas o del fingerprint.
    if demo.hash != demo_hash(&demo.fingerprint, &demo.inicio, &demo.fin) {
        return Err(LicenseError::DemoInvalida);
    }

    let fp = get_fingerprint().map_err(|_| LicenseError::FingerprintNoObtenido)?;
    if fp != demo.fingerprint {
        return Err(LicenseError::FingerprintNoCoincide);
    }

    let fin = NaiveDate::parse_from_str(&demo.fin, "%Y-%m-%d")
        .map_err(|_| LicenseError::DemoInvalida)?;
    let hoy = Local::now().date_naive();
    if hoy > fin {
        return Err(LicenseError::DemoExpirada);
    }

    eprintln!(
        "[LICENCIA] Período de prueba DEMO activo (vence {}, quedan {} días)",
        demo.fin,
        (fin - hoy).num_days().max(0)
    );

    Ok(LicenseData {
        cliente: "DEMO".to_string(),
        fingerprint: demo.fingerprint,
        emitida: demo.inicio,
        expira: demo.fin,
        features: Vec::new(),
        fingerprint_method: Some("demo".to_string()),
    })
}

/// Valida la licencia instalada: primero la real (firmada) y, solo si no hay
/// archivo de licencia, la demo. Un archivo presente pero inválido no cae a
/// la demo, para no enmascarar manipulaciones.
pub fn validar_licencia_instalada(licencia: &Path, app_dir: &Path) -> Result<LicenseData, LicenseError> {
    match validar_licencia(licencia.to_str().unwrap_or("")) {
        Ok(data) => Ok(data),
        Err(LicenseError::ArchivoNoEncontrado) => validar_demo(app_dir),
        Err(e) => Err(e),
    }
}

/// Guardia de licencia gestionada como estado de Tauri.
///
/// Se verifica en cada comando de escritura (firma, fingerprint y vigencia)
/// y además protege contra el retroceso del reloj del sistema: la fecha más
/// alta vista se persiste en un archivo fuera de la base de datos, de modo
/// que cambiar el reloj hacia atrás invalida la licencia.
pub struct LicenseGuard {
    licencia: PathBuf,
    app_dir: PathBuf,
    estado: PathBuf,
    cache: Mutex<Option<LicenseData>>,
    verificado_en: Mutex<Option<Instant>>,
}

impl LicenseGuard {
    pub fn new(app_dir: &Path) -> Self {
        Self {
            licencia: default_licencia_path(app_dir),
            app_dir: app_dir.to_path_buf(),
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

        let data = validar_licencia_instalada(&self.licencia, &self.app_dir)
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

    fn dir_demo(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("demo_test_{}_{}", std::process::id(), nombre));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn demo_generar_y_validar_una_sola_vez() {
        let dir = dir_demo("ok");
        let data = generar_demo(&dir).expect("Debe generar la demo");
        assert_eq!(data.cliente, "DEMO");
        assert_eq!(data.fingerprint_method.as_deref(), Some("demo"));
        assert_eq!(dias_restantes(&data.expira), Some(7));

        let validada = validar_demo(&dir).expect("La demo debe validar");
        assert_eq!(validada.expira, data.expira);

        // La demo también vale por la vía instalada (sin licencia real)
        let instalada = validar_licencia_instalada(&default_licencia_path(&dir), &dir)
            .expect("La instalada debe caer a la demo");
        assert_eq!(instalada.cliente, "DEMO");

        // Segunda demo en el mismo equipo: bloqueada aunque se borre el demo.json
        assert!(matches!(generar_demo(&dir), Err(LicenseError::DemoYaUtilizada)));
        std::fs::remove_file(default_demo_path(&dir)).unwrap();
        assert!(matches!(generar_demo(&dir), Err(LicenseError::DemoYaUtilizada)));
        assert!(!demo_disponible(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_manipulada_se_rechaza() {
        let dir = dir_demo("tamp");
        generar_demo(&dir).expect("Debe generar la demo");
        // Edición manual: extender la fecha sin actualizar el hash
        let contenido = std::fs::read_to_string(default_demo_path(&dir)).unwrap();
        let manipulado = contenido.replace(
            &(Local::now().date_naive() + Days::new(7)).to_string(),
            "2099-01-01",
        );
        std::fs::write(default_demo_path(&dir), manipulado).unwrap();
        assert!(matches!(validar_demo(&dir), Err(LicenseError::DemoInvalida)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_expirada_se_rechaza() {
        let dir = dir_demo("exp");
        let fp = crate::fingerprint::get_fingerprint().expect("El fingerprint debe obtenerse");
        let ayer = (Local::now().date_naive() - Days::new(1)).to_string();
        let vieja = serde_json::json!({
            "fingerprint": fp,
            "inicio": "2000-01-01",
            "fin": ayer,
            "hash": demo_hash(&fp, "2000-01-01", &ayer),
        });
        std::fs::write(
            default_demo_path(&dir),
            serde_json::to_string_pretty(&vieja).unwrap(),
        )
        .unwrap();
        assert!(matches!(validar_demo(&dir), Err(LicenseError::DemoExpirada)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
