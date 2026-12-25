use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use chrono::{Days, Local, NaiveDate};
use base64::{engine::general_purpose, Engine as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::applog;
use crate::fingerprint::{get_fingerprint, get_fingerprint_candidatas};

const PUBLIC_KEY_B64: &str = "fcq4lcF/qczYaDompzHsPwpgz3u1ama+puTdTRJ54+k=";

/// Resultado válido se cachea durante este lapso para no releer el archivo
/// de licencia en cada comando de escritura.
const CACHE_TTL: Duration = Duration::from_secs(60);

/// Tolerancia para desfases de reloj legítimos (DST, sincronización NTP,
/// corte de luz breve). Un retroceso mayor a este margen solo bloquea si el
/// reloj parece configurado; si la fecha es anterior a la emisión de la
/// licencia o al año de uso de la app se asume reloj reiniciado (CMOS) y se
/// usa la última fecha válida registrada como fecha efectiva.
const TOLERANCIA_RELOJ_DIAS: u64 = 7;

/// Primer año en que pudo existir una instalación de VentaBox. Una fecha
/// anterior indica reloj sin configurar tras un corte de energía.
fn anio_minimo_plausible() -> NaiveDate {
    NaiveDate::from_ymd_opt(2024, 1, 1).unwrap_or(NaiveDate::MIN)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LicenseData {
    pub cliente: String,
    pub fingerprint: String,
    pub emitida: String,
    pub expira: String,
    pub features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint_method: Option<String>,
    /// Cupo firmado de cajas/móviles extra. `None` = licencia legacy sin
    /// límite; `Some(n)` = límite de `n` móviles extra (siempre se serializa,
    /// incluso `0`, para que la firma lo cubra).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cajas_extra: Option<u32>,
}

impl LicenseData {
    /// Plan Pro: se activa únicamente cuando la licencia firmada incluye la
    /// característica "pro". Las licencias básicas antiguas (o la demo, sin
    /// features) siguen siendo válidas con el Plan Básico.
    pub fn es_pro(&self) -> bool {
        self.features
            .iter()
            .any(|f| f.eq_ignore_ascii_case("pro"))
    }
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

fn clave_publica_produccion() -> Result<VerifyingKey, LicenseError> {
    let public_key_bytes = general_purpose::STANDARD
        .decode(PUBLIC_KEY_B64)
        .map_err(|_| LicenseError::ClavePublicaInvalida)?;

    VerifyingKey::from_bytes(
        public_key_bytes.as_slice().try_into()
            .map_err(|_| LicenseError::ClavePublicaInvalida)?
    ).map_err(|_| LicenseError::ClavePublicaInvalida)
}

/// Valida firma, formato y fingerprint de un `.lic` desde una ruta.
/// La vigencia se decide en `LicenseGuard::validar` con la fecha efectiva
/// del anti-rollback.
pub fn validar_licencia(ruta: &str) -> Result<LicenseData, LicenseError> {
    let contenido = fs::read(ruta).map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    validar_licencia_bytes(&contenido)
}

/// Igual que `validar_licencia`, pero sin evaluar la vigencia contra el reloj.
/// La usa `LicenseGuard` para poder ejecutar primero el anti-rollback y
/// persistir la fecha máxima incluso cuando la licencia ya venció.
fn validar_licencia_archivo_sin_fecha(ruta: &str) -> Result<LicenseData, LicenseError> {
    let contenido = fs::read(ruta).map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    validar_licencia_bytes_sin_fecha(&contenido)
}

/// Valida firma, formato y fingerprint de un `.lic` ya leído (archivo de
/// disco o contenido de un URI de Android). La vigencia se decide en
/// `LicenseGuard::validar` con la fecha efectiva del anti-rollback.
pub fn validar_licencia_bytes(contenido: &[u8]) -> Result<LicenseData, LicenseError> {
    let verifying_key = clave_publica_produccion()?;
    validar_licencia_con_clave(contenido, &verifying_key)
}

/// Valida firma, formato, fingerprint y orden de fechas, pero no la vigencia
/// frente al reloj actual (la evalúa `LicenseGuard` con la fecha efectiva).
fn validar_licencia_bytes_sin_fecha(contenido: &[u8]) -> Result<LicenseData, LicenseError> {
    let verifying_key = clave_publica_produccion()?;
    validar_licencia_con_clave_estructura(contenido, &verifying_key)
}

/// Valida un `.lic` con una clave pública explícita. La app usa la clave de
/// producción vía `validar_licencia_bytes`; los tests usan una clave propia
/// para poder firmar vectores sin la privada real.
///
/// No evalúa la vigencia: esa decisión la toma `LicenseGuard::validar` con
/// la fecha efectiva del anti-rollback (un retroceso del reloj no debe
/// extender la vigencia ni validar una licencia vencida por retroceso).
fn validar_licencia_con_clave(
    contenido: &[u8],
    verifying_key: &VerifyingKey,
) -> Result<LicenseData, LicenseError> {
    validar_licencia_con_clave_estructura(contenido, verifying_key)
}

/// Parte no temporal de la validación: firma Ed25519, formato, fingerprint y
/// coherencia `emitida <= expira`. No decide si está vencida según el reloj.
fn validar_licencia_con_clave_estructura(
    contenido: &[u8],
    verifying_key: &VerifyingKey,
) -> Result<LicenseData, LicenseError> {
    let license_file: LicenseFile = serde_json::from_slice(contenido)
        .map_err(|_| LicenseError::FormatoInvalido)?;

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

    let candidatas = get_fingerprint_candidatas()
        .map_err(|_| LicenseError::FingerprintNoObtenido)?;

    if !candidatas.contains(&license_file.data.fingerprint) {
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
        return match validar_licencia_archivo_sin_fecha(ruta_lic.to_str().unwrap_or("")) {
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
        cajas_extra: Some(0),
    })
}

/// Valida integridad, equipo y fechas del archivo demo, sin evaluar aún la
/// vigencia contra el reloj actual.
fn validar_demo_estructura(app_dir: &Path) -> Result<LicenseData, LicenseError> {
    let contenido = fs::read_to_string(default_demo_path(app_dir))
        .map_err(|_| LicenseError::ArchivoNoEncontrado)?;
    let demo: DemoData = serde_json::from_str(&contenido)
        .map_err(|_| LicenseError::DemoInvalida)?;

    // Integridad: detecta edición manual de fechas o del fingerprint.
    if demo.hash != demo_hash(&demo.fingerprint, &demo.inicio, &demo.fin) {
        return Err(LicenseError::DemoInvalida);
    }

    let candidatas = get_fingerprint_candidatas()
        .map_err(|_| LicenseError::FingerprintNoObtenido)?;
    if !candidatas.contains(&demo.fingerprint) {
        return Err(LicenseError::FingerprintNoCoincide);
    }

    let inicio = NaiveDate::parse_from_str(&demo.inicio, "%Y-%m-%d")
        .map_err(|_| LicenseError::DemoInvalida)?;
    let fin = NaiveDate::parse_from_str(&demo.fin, "%Y-%m-%d")
        .map_err(|_| LicenseError::DemoInvalida)?;
    if inicio > fin {
        return Err(LicenseError::DemoInvalida);
    }

    Ok(LicenseData {
        cliente: "DEMO".to_string(),
        fingerprint: demo.fingerprint,
        emitida: demo.inicio,
        expira: demo.fin,
        features: Vec::new(),
        fingerprint_method: Some("demo".to_string()),
        cajas_extra: Some(0),
    })
}

/// Valida el archivo demo instalado (integridad, equipo y vigencia).
#[cfg_attr(not(test), allow(dead_code))]
pub fn validar_demo(app_dir: &Path) -> Result<LicenseData, LicenseError> {
    let data = validar_demo_estructura(app_dir)?;
    let fin = NaiveDate::parse_from_str(&data.expira, "%Y-%m-%d")
        .map_err(|_| LicenseError::DemoInvalida)?;
    let hoy = Local::now().date_naive();
    if hoy > fin {
        return Err(LicenseError::DemoExpirada);
    }

    eprintln!(
        "[LICENCIA] Período de prueba DEMO activo (vence {}, quedan {} días)",
        data.expira,
        (fin - hoy).num_days().max(0)
    );

    Ok(data)
}

/// Valida la licencia instalada: primero la real (firmada) y, solo si no hay
/// archivo de licencia, la demo. Un archivo presente pero inválido no cae a
/// la demo, para no enmascarar manipulaciones.
/// La vigencia se decide en `LicenseGuard::validar` con la fecha efectiva
/// del anti-rollback.
#[cfg_attr(not(test), allow(dead_code))]
pub fn validar_licencia_instalada(licencia: &Path, app_dir: &Path) -> Result<LicenseData, LicenseError> {
    match validar_licencia(licencia.to_str().unwrap_or("")) {
        Ok(data) => Ok(data),
        Err(LicenseError::ArchivoNoEncontrado) => validar_demo(app_dir),
        Err(e) => Err(e),
    }
}

/// Igual que `validar_licencia_instalada`, pero sin evaluar la vigencia por
/// reloj. La vigencia se decide en `LicenseGuard::validar` con la fecha
/// efectiva del anti-rollback.
fn validar_licencia_instalada_sin_fecha(
    licencia: &Path,
    app_dir: &Path,
) -> Result<LicenseData, LicenseError> {
    match validar_licencia_archivo_sin_fecha(licencia.to_str().unwrap_or("")) {
        Ok(data) => Ok(data),
        Err(LicenseError::ArchivoNoEncontrado) => validar_demo_estructura(app_dir),
        Err(e) => Err(e),
    }
}

/// Resultado de evaluar la vigencia de un `data` ya estructuralmente
/// válido, usando la fecha efectiva del anti-rollback.
enum ResultadoVigencia {
    /// La licencia sigue vigente según la fecha efectiva.
    Valida,
    /// La fecha efectiva ya pasó `expira`.
    Vencida(LicenseError),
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
    /// Último error ya registrado en `errores.log`, con su momento, para no
    /// escribir una línea por cada comando mientras la licencia es inválida.
    ultimo_error: Mutex<Option<(String, Instant)>>,
}

/// Un mismo error de licencia se graba como mucho una vez por hora.
const LOG_ERROR_DEDUP: Duration = Duration::from_secs(60 * 60);

impl LicenseGuard {
    pub fn new(app_dir: &Path) -> Self {
        Self {
            licencia: default_licencia_path(app_dir),
            app_dir: app_dir.to_path_buf(),
            estado: app_dir.join(".license_state"),
            cache: Mutex::new(None),
            verificado_en: Mutex::new(None),
            ultimo_error: Mutex::new(None),
        }
    }

    /// Verifica que la licencia sea válida. Firma, formato y fingerprint se
    /// cachean durante CACHE_TTL para no releer el archivo en cada llamada,
    /// pero la vigencia y el anti-rollback se evalúan siempre con la fecha
    /// efectiva: la caché no permite operar tras expirar ni tras retrasar el
    /// reloj.
    pub fn validar(&self) -> Result<LicenseData, String> {
        let (data, desde_cache) = match self.obtener_datos_cache_o_disco() {
            Ok(resultado) => resultado,
            Err(e) => {
                self.registrar_error_licencia(e.clone());
                return Err(error_to_string(e));
            }
        };

        match self.evaluar_vigencia(&data) {
            Ok(ResultadoVigencia::Valida) => {
                if !desde_cache {
                    if let (Ok(mut cache), Ok(mut verificado)) =
                        (self.cache.lock(), self.verificado_en.lock())
                    {
                        *cache = Some(data.clone());
                        *verificado = Some(Instant::now());
                    }
                }
                Ok(data)
            }
            Ok(ResultadoVigencia::Vencida(e)) => {
                self.invalidar();
                self.registrar_error_licencia(e.clone());
                Err(error_to_string(e))
            }
            Err(mensaje) => {
                // Un reloj retrocedido no debe seguir sirviéndose desde caché.
                self.invalidar();
                Err(mensaje)
            }
        }
    }

    /// Evalúa la vigencia de `data` (estructura ya validada) con la fecha
    /// efectiva del anti-rollback: dentro de la tolerancia el máximo ya
    /// registrado (`max(hoy, max_anterior)`) se usa, nunca el reloj
    /// retrasado, para no extender la vigencia.
    fn evaluar_vigencia(&self, data: &LicenseData) -> Result<ResultadoVigencia, String> {
        let emitida = NaiveDate::parse_from_str(&data.emitida, "%Y-%m-%d").ok();
        let expira = NaiveDate::parse_from_str(&data.expira, "%Y-%m-%d").ok();
        let fecha_efectiva = self.verificar_reloj_hasta(emitida)?;
        if let Some(expira) = expira {
            if fecha_efectiva > expira {
                let e = if data.fingerprint_method.as_deref() == Some("demo") {
                    LicenseError::DemoExpirada
                } else {
                    LicenseError::Expirada
                };
                return Ok(ResultadoVigencia::Vencida(e));
            }
        }
        Ok(ResultadoVigencia::Valida)
    }

    /// Valida la vigencia de un `data` candidato (estructura ya
    /// verificada) sin instalar nada ni tocar la caché. Se usa al
    /// activar una licencia: el archivo no debe quedar instalado si ya
    /// está expirada según la fecha efectiva del anti-rollback.
    pub fn validar_vigencia_efectiva(&self, data: &LicenseData) -> Result<(), String> {
        match self.evaluar_vigencia(data)? {
            ResultadoVigencia::Valida => Ok(()),
            ResultadoVigencia::Vencida(e) => Err(error_to_string(e)),
        }
    }

    /// Devuelve los datos de licencia desde la caché si sigue vigente el TTL;
    /// si no, los relee y valida su estructura (firma/fingerprint/formato).
    /// El `bool` indica si el resultado vino de caché.
    fn obtener_datos_cache_o_disco(&self) -> Result<(LicenseData, bool), LicenseError> {
        if let (Ok(cache), Ok(verificado)) = (self.cache.lock(), self.verificado_en.lock()) {
            if let (Some(data), Some(instante)) = (cache.as_ref(), *verificado) {
                if instante.elapsed() < CACHE_TTL {
                    return Ok((data.clone(), true));
                }
            }
        }
        let data = validar_licencia_instalada_sin_fecha(&self.licencia, &self.app_dir)?;
        Ok((data, false))
    }

    /// Descarta la caché (útil tras activar o reemplazar la licencia).
    pub fn invalidar(&self) {
        if let (Ok(mut cache), Ok(mut verificado)) = (self.cache.lock(), self.verificado_en.lock()) {
            *cache = None;
            *verificado = None;
        }
    }

    /// Reinicia el anti-rollback de reloj a la fecha de hoy. Se llama al
    /// activar una licencia firmada nueva (o al generar la demo): esa
    /// licencia es el nuevo ancla de confianza, así que una fecha máxima
    /// registrada en el pasado por un reloj adelantado ya no debe bloquear.
    /// Sin esto, activar "funcionaba" pero el siguiente `validar()` volvía
    /// a bloquear con el error de reloj. También descarta la caché.
    pub fn reiniciar_reloj(&self) {
        let hoy = Local::now().date_naive();
        match fs::write(&self.estado, hoy.to_string()) {
            Ok(()) => applog::registrar_info(
                &self.app_dir,
                "LICENCIA",
                &format!("anti-rollback de reloj reiniciado tras activar licencia (fecha={})", hoy),
            ),
            Err(e) => applog::registrar_error(
                &self.app_dir,
                "LICENCIA",
                &format!("no se pudo reiniciar el anti-rollback de reloj: {}", e),
            ),
        }
        self.invalidar();
    }

    /// Graba un rechazo de licencia en `errores.log` con el contexto útil
    /// para diagnosticar sin reproducir el fallo: huella actual, ruta y
    /// existencia del archivo, fecha de hoy y fecha anti-rollback guardada.
    /// Deduplicado por mensaje durante `LOG_ERROR_DEDUP`.
    fn registrar_error_licencia(&self, e: LicenseError) {
        let mensaje = error_to_string(e.clone());
        let estado_reloj = fs::read_to_string(&self.estado)
            .map(|c| c.trim().to_string())
            .unwrap_or_default();
        let huella = get_fingerprint().unwrap_or_else(|err| format!("(error: {})", err));
        let detalle = format!(
            "validación rechazada: {} | detalle={:?} | licencia.lic_existe={} ruta={} huella_actual={} hoy={} estado_reloj={}",
            mensaje,
            e,
            self.licencia.exists(),
            self.licencia.display(),
            huella,
            Local::now().date_naive(),
            if estado_reloj.is_empty() { "-".to_string() } else { estado_reloj },
        );
        self.registrar_error_dedup(&mensaje, &detalle);
    }

    /// Escribe en el registro solo si este mismo error no se grabó en la
    /// última hora (la validación se ejecuta en cada escritura y por poll).
    fn registrar_error_dedup(&self, clave: &str, detalle: &str) {
        {
            let Ok(mut ultimo) = self.ultimo_error.lock() else {
                return;
            };
            if let Some((previo, instante)) = &*ultimo {
                if previo == clave && instante.elapsed() < LOG_ERROR_DEDUP {
                    return;
                }
            }
            *ultimo = Some((clave.to_string(), Instant::now()));
        }
        applog::registrar_error(&self.app_dir, "LICENCIA", detalle);
    }

    /// Detecta retroceso del reloj: si la última fecha registrada supera la
    /// fecha actual (más tolerancia), la licencia queda inválida, salvo que
    /// el reloj parezca reiniciado (fecha anterior a la emisión o al primer
    /// año de uso): ahí se continúa con la última fecha válida registrada.
    #[cfg_attr(not(test), allow(dead_code))]
    fn verificar_reloj(&self) -> Result<(), String> {
        self.verificar_reloj_hasta(None).map(|_| ())
    }

    /// Igual que `verificar_reloj`, pero devuelve la fecha efectiva que debe
    /// usarse para comprobar el vencimiento. Un retroceso dentro de la
    /// tolerancia no bloquea, pero se evalúa con la fecha máxima ya registrada
    /// (nunca con el reloj retrasado) para no extender la vigencia. Si el reloj
    /// fue reiniciado por un corte de luz (CMOS), devuelve la última fecha
    /// válida registrada para que un reloj atrasado no extienda la licencia ni
    /// bloquee el negocio.
    fn verificar_reloj_hasta(&self, emitida: Option<NaiveDate>) -> Result<NaiveDate, String> {
        let hoy = Local::now().date_naive();
        let tope = hoy + Days::new(TOLERANCIA_RELOJ_DIAS);

        let previa: Option<NaiveDate> = fs::read_to_string(&self.estado)
            .ok()
            .and_then(|contenido| NaiveDate::parse_from_str(contenido.trim(), "%Y-%m-%d").ok());

        if let Some(max_anterior) = previa {
            if max_anterior > tope {
                let reloj_reiniciado = hoy < anio_minimo_plausible()
                    || emitida.map(|e| hoy < e).unwrap_or(false);
                if reloj_reiniciado && emitida.is_some() {
                    let efectiva = emitida
                        .map(|e| e.max(max_anterior))
                        .unwrap_or(max_anterior);
                    self.registrar_error_dedup(
                        "reloj_reiniciado",
                        &format!(
                            "reloj del sistema parece reiniciado tras corte de luz (hoy={}); se usa fecha efectiva={} (última registrada={})",
                            hoy, efectiva, max_anterior
                        ),
                    );
                    let _ = fs::write(&self.estado, max_anterior.max(efectiva).to_string());
                    return Ok(efectiva);
                }

                let dias = (max_anterior - tope).num_days();
                let tiempo = if dias == 1 {
                    "en 1 día".to_string()
                } else {
                    format!("en {} días", dias)
                };
                let desbloqueo = max_anterior - Days::new(TOLERANCIA_RELOJ_DIAS);
                let mensaje = format!(
                    "El reloj del sistema fue retrocedido. La licencia se desbloqueará automáticamente {} (o restablece la fecha correcta). Ajusta la fecha y hora del equipo y reinicia la aplicación",
                    tiempo
                );
                self.registrar_error_dedup(
                    "reloj_retrocedido",
                    &format!(
                        "{} | hoy={} max_registrado={} tope={} desbloqueo_aprox={}",
                        mensaje, hoy, max_anterior, tope, desbloqueo
                    ),
                );
                return Err(mensaje);
            }
        }

        // Dentro de tolerancia (o primera vez): el máximo avanza con hoy o se
        // conserva si el reloj está levemente retrasado. Se persiste siempre,
        // incluso si luego la licencia resulta expirada, para que el ancla no
        // quede congelada en el último día válido.
        let max = match previa {
            Some(p) if p > hoy => p,
            _ => hoy,
        };
        let _ = fs::write(&self.estado, max.to_string());

        // Un reloj anterior a la emisión (p. ej. demo recién generada con el
        // reloj retrasado) no debe evaluar la vigencia en una fecha anterior
        // al inicio de la licencia: se usa al menos la fecha de emisión.
        let fecha_efectiva = match emitida {
            Some(e) if e > max => e,
            _ => max,
        };
        Ok(fecha_efectiva)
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
        assert_eq!(data.cajas_extra, Some(0), "la demo es Básico con 0 cajas extra");
        assert!(!data.es_pro(), "la demo nunca es Pro");

        let validada = validar_demo(&dir).expect("La demo debe validar");
        assert_eq!(validada.expira, data.expira);
        assert_eq!(validada.cajas_extra, Some(0));
        assert!(!validada.es_pro());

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

    #[test]
    fn reloj_reiniciado_usa_fecha_maxima_sin_bloquear() {
        let (guard, dir) = guard_temp("cmos");
        let max_anterior = Local::now().date_naive() + Days::new(30);
        std::fs::write(dir.join(".license_state"), max_anterior.to_string()).unwrap();
        let emision_futura = Some(Local::now().date_naive() + Days::new(10));
        let efectiva = guard
            .verificar_reloj_hasta(emision_futura)
            .expect("Un reloj anterior a la emisión (CMOS) no debe bloquear");
        assert_eq!(efectiva, max_anterior);
        let log = std::fs::read_to_string(dir.join("errores.log")).unwrap_or_default();
        assert!(log.contains("reloj del sistema parece reiniciado"), "log: {log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reiniciar_reloj_libera_tras_rollback() {
        let (guard, dir) = guard_temp("reinicia");
        let futura = (Local::now().date_naive() + Days::new(10)).to_string();
        std::fs::write(dir.join(".license_state"), &futura).unwrap();
        assert!(guard.verificar_reloj().is_err(), "con fecha futura debe bloquear");

        guard.reiniciar_reloj();
        guard.verificar_reloj().expect("tras reiniciar debe validar");

        // El reinicio también quedó registrado en errores.log
        let log = std::fs::read_to_string(dir.join("errores.log")).unwrap_or_default();
        assert!(
            log.contains("anti-rollback de reloj reiniciado"),
            "el reinicio debe quedar grabado: {log}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn error_de_validacion_queda_registrado_una_sola_vez() {
        let dir = std::env::temp_dir().join(format!("lic_test_{}_errorlog", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let guard = LicenseGuard::new(&dir);

        // Sin licencia ni demo: debe fallar y grabar el error con contexto.
        assert!(guard.validar().is_err());
        assert!(guard.validar().is_err());

        let log = std::fs::read_to_string(dir.join("errores.log")).expect("errores.log debe existir");
        let veces = log.matches("validación rechazada").count();
        assert_eq!(veces, 1, "el mismo error se deduplica (1h):\n{log}");
        assert!(log.contains("No se encontró archivo de licencia"), "detalle: {log}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Anti-rollback de reloj y vigencia efectiva ------------------------

    /// Crea un `demo.json` válido para este equipo con las fechas indicadas.
    fn escribir_demo(dir: &Path, inicio: NaiveDate, fin: NaiveDate) {
        let fp = crate::fingerprint::get_fingerprint().expect("El fingerprint debe obtenerse");
        let inicio = inicio.to_string();
        let fin = fin.to_string();
        let demo = serde_json::json!({
            "fingerprint": fp,
            "inicio": inicio,
            "fin": fin,
            "hash": demo_hash(&fp, &inicio, &fin),
        });
        std::fs::write(
            default_demo_path(dir),
            serde_json::to_string_pretty(&demo).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn rollback_pequeno_tras_expirar_no_valida() {
        let dir = dir_demo("rollback_exp");
        let hoy = Local::now().date_naive();
        // La demo vence mañana según el reloj actual.
        escribir_demo(&dir, hoy - Days::new(10), hoy + Days::new(1));
        // El anti-rollback indica que el reloj iba 3 días adelante (retroceso
        // dentro de la tolerancia de 7): la fecha efectiva ya superó el fin.
        let max_registrado = hoy + Days::new(3);
        std::fs::write(dir.join(".license_state"), max_registrado.to_string()).unwrap();

        let guard = LicenseGuard::new(&dir);
        let resultado = guard.validar();
        assert!(
            resultado.is_err(),
            "un retroceso dentro de tolerancia no debe validar una licencia vencida"
        );
        assert!(
            resultado.unwrap_err().contains("prueba"),
            "debe reportarse como demo expirada"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            max_registrado.to_string()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rollback_mayor_tolerancia_se_rechaza() {
        let dir = dir_demo("rollback_tolerancia");
        let hoy = Local::now().date_naive();
        escribir_demo(&dir, hoy, hoy + Days::new(7));
        let max_registrado = hoy + Days::new(10);
        std::fs::write(dir.join(".license_state"), max_registrado.to_string()).unwrap();

        let guard = LicenseGuard::new(&dir);
        let error = guard.validar().expect_err("retroceso > 7 días debe rechazarse");
        assert!(error.contains("reloj"), "error: {error}");
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            max_registrado.to_string()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn avance_normal_actualiza_license_state() {
        let dir = dir_demo("avance_normal");
        let hoy = Local::now().date_naive();
        escribir_demo(&dir, hoy - Days::new(1), hoy + Days::new(6));
        std::fs::write(
            dir.join(".license_state"),
            (hoy - Days::new(1)).to_string(),
        )
        .unwrap();

        let guard = LicenseGuard::new(&dir);
        guard.validar().expect("La demo vigente debe validar");
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            hoy.to_string(),
            "el avance normal del reloj debe persistirse aunque la fecha no cambie de día"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reloj_retrasado_dentro_tolerancia_no_extiende_expiracion() {
        let dir = dir_demo("efectiva_tolerancia");
        let guard = LicenseGuard::new(&dir);
        let hoy = Local::now().date_naive();
        let max_registrado = hoy + Days::new(4);
        std::fs::write(dir.join(".license_state"), max_registrado.to_string()).unwrap();

        let efectiva = guard
            .verificar_reloj_hasta(Some(hoy - Days::new(30)))
            .expect("retroceso dentro de tolerancia no bloquea, pero no extiende");
        assert_eq!(
            efectiva, max_registrado,
            "debe evaluar la vigencia con la fecha máxima registrada, no con el reloj retrasado"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            max_registrado.to_string()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reloj_anterior_a_emision_no_extiende_vigencia() {
        let dir = dir_demo("antes_emision");
        let guard = LicenseGuard::new(&dir);
        let hoy = Local::now().date_naive();
        let emitida = hoy + Days::new(5);

        let efectiva = guard
            .verificar_reloj_hasta(Some(emitida))
            .expect("un reloj anterior a la emisión no debe bloquear");
        assert_eq!(
            efectiva, emitida,
            "la fecha efectiva no puede quedar antes de la emisión"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expirada_persiste_fecha_maxima_en_estado() {
        let dir = dir_demo("exp_persiste");
        let hoy = Local::now().date_naive();
        escribir_demo(&dir, hoy - Days::new(20), hoy - Days::new(2));
        std::fs::write(
            dir.join(".license_state"),
            (hoy - Days::new(1)).to_string(),
        )
        .unwrap();

        let guard = LicenseGuard::new(&dir);
        let error = guard.validar().expect_err("La demo vencida debe rechazarse");
        assert!(error.contains("prueba"), "error: {error}");
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            hoy.to_string(),
            "el máximo debe persistirse aunque la licencia esté expirada"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_no_permite_operar_tras_expirar() {
        let dir = dir_demo("cache_exp");
        let hoy = Local::now().date_naive();
        escribir_demo(&dir, hoy - Days::new(2), hoy + Days::new(5));
        let guard = LicenseGuard::new(&dir);
        guard.validar().expect("La demo vigente debe validar y llenar la caché");

        // Simula que la licencia cacheada venció sin esperar el TTL de 60s.
        {
            let mut cache = guard.cache.lock().unwrap();
            let data = cache.as_mut().expect("La caché debe estar llena");
            data.expira = (hoy - Days::new(1)).to_string();
        }
        assert!(
            guard.verificado_en.lock().unwrap().unwrap().elapsed() < CACHE_TTL,
            "la prueba debe ejecutarse dentro del TTL"
        );

        assert!(
            guard.validar().is_err(),
            "la caché no debe permitir operar una vez vencida la licencia"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn demo_sigue_funcionando_con_guard() {
        let dir = dir_demo("guard_demo_ok");
        let demo = generar_demo(&dir).expect("Debe generar la demo");
        let guard = LicenseGuard::new(&dir);

        let data = guard.validar().expect("La demo generada debe validar en el guard");
        assert_eq!(data.cliente, "DEMO");
        assert_eq!(data.expira, demo.expira);
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            Local::now().date_naive().to_string()
        );
        // La segunda llamada, servida desde caché, sigue siendo válida.
        assert_eq!(guard.validar().unwrap().cliente, "DEMO");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Vigencia decidida por LicenseGuard (fecha efectiva) -------------

    #[test]
    fn validar_con_clave_no_evalua_vigencia_con_reloj_actual() {
        // La validación directa solo cubre estructura, firma y fingerprint.
        // La vigencia (hoy vs expira) la decide LicenseGuard con la fecha
        // efectiva del anti-rollback.
        let mut data = data_base();
        data.emitida = (Local::now().date_naive() - Days::new(30)).to_string();
        data.expira = (Local::now().date_naive() - Days::new(1)).to_string();
        let archivo = archivo_firmado(&data, &clave_test());
        assert!(
            validar_con_clave(&archivo).is_ok(),
            "la validación directa no debe rechazar por la reloj actual"
        );
    }

    #[test]
    fn validar_vigencia_efectiva_rechaza_candidato_vencido() {
        let (guard, dir) = guard_temp("vigefectiva");
        let hoy = Local::now().date_naive();
        // El anti-rollback registra que el reloj iba 3 días adelantado
        // (retroceso dentro de la tolerancia): la fecha efectiva es hoy+3.
        let max_registrado = hoy + Days::new(3);
        std::fs::write(dir.join(".license_state"), max_registrado.to_string()).unwrap();

        let fp = get_fingerprint().expect("El fingerprint debe obtenerse");
        let data_vencida = LicenseData {
            cliente: "Cliente Prueba".into(),
            fingerprint: fp.clone(),
            emitida: (hoy - Days::new(10)).to_string(),
            expira: (hoy + Days::new(1)).to_string(), // vence antes que hoy+3
            features: Vec::new(),
            fingerprint_method: None,
            cajas_extra: None,
        };
        let error = guard
            .validar_vigencia_efectiva(&data_vencida)
            .expect_err("el candidato vencido según la fecha efectiva debe rechazarse");
        assert!(error.contains("expirado"), "error: {error}");

        // Un candidato válido según la fecha efectiva sí pasa.
        let data_valida = LicenseData {
            expira: (hoy + Days::new(10)).to_string(),
            ..data_vencida
        };
        assert!(guard.validar_vigencia_efectiva(&data_valida).is_ok());
        assert_eq!(
            std::fs::read_to_string(dir.join(".license_state")).unwrap(),
            max_registrado.to_string()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Firma de licencias con cajas_extra -------------------------------

    use ed25519_dalek::{Signer, SigningKey};

    /// Clave de prueba: permite firmar vectores sin la clave privada real.
    fn clave_test() -> SigningKey {
        SigningKey::from_bytes(&[42u8; 32])
    }

    /// Datos válidos para este equipo (fingerprint real) con vencimiento
    /// futuro, para que la validación solo dependa de la firma.
    fn data_base() -> LicenseData {
        LicenseData {
            cliente: "Cliente Prueba".into(),
            fingerprint: get_fingerprint().expect("El fingerprint debe obtenerse"),
            emitida: "2026-01-01".into(),
            expira: (Local::now().date_naive() + Days::new(365)).to_string(),
            features: vec!["inventario".into(), "reportes".into()],
            fingerprint_method: None,
            cajas_extra: None,
        }
    }

    fn archivo_firmado(data: &LicenseData, clave: &SigningKey) -> Vec<u8> {
        let data_json = serde_json::to_string(data).unwrap();
        let firma = clave.sign(data_json.as_bytes());
        let archivo = LicenseFile {
            data: data.clone(),
            signature: general_purpose::STANDARD.encode(firma.to_bytes()),
        };
        serde_json::to_vec(&archivo).unwrap()
    }

    /// Modifica el JSON del archivo (no la firma) para simular manipulación.
    fn manipular_archivo(archivo: &[u8], f: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
        let mut valor: serde_json::Value = serde_json::from_slice(archivo).unwrap();
        f(&mut valor);
        serde_json::to_vec(&valor).unwrap()
    }

    fn validar_con_clave(archivo: &[u8]) -> Result<LicenseData, LicenseError> {
        validar_licencia_con_clave(archivo, &clave_test().verifying_key())
    }

    #[test]
    fn licencia_nueva_con_cero_cajas_extra_serializa_al_final_y_valida() {
        let mut data = data_base();
        data.cajas_extra = Some(0);
        let data_json = serde_json::to_string(&data).unwrap();
        assert!(
            data_json.ends_with(r#""cajas_extra":0}"#),
            "cajas_extra:0 debe serializarse al final: {data_json}"
        );

        let archivo = archivo_firmado(&data, &clave_test());
        let validada = validar_con_clave(&archivo).expect("La firma nueva debe validar");
        assert_eq!(validada.cajas_extra, Some(0));
    }

    #[test]
    fn licencia_con_cajas_extra_positivas_conserva_el_valor() {
        let mut data = data_base();
        data.cajas_extra = Some(5);
        let archivo = archivo_firmado(&data, &clave_test());
        let validada = validar_con_clave(&archivo).expect("La firma nueva debe validar");
        assert_eq!(validada.cajas_extra, Some(5));
    }

    #[test]
    fn licencia_legacy_sin_cajas_extra_sigue_validando() {
        let data = data_base();
        let data_json = serde_json::to_string(&data).unwrap();
        assert!(
            !data_json.contains("cajas_extra"),
            "una legacy no debe serializar el campo: {data_json}"
        );

        let archivo = archivo_firmado(&data, &clave_test());
        let validada = validar_con_clave(&archivo).expect("La legacy debe validar igual que antes");
        assert_eq!(validada.cajas_extra, None);
    }

    #[test]
    fn manipular_cajas_extra_invalida_la_firma() {
        let clave = clave_test();

        // Nueva (Some(0)) alterada a 1.
        let mut nueva = data_base();
        nueva.cajas_extra = Some(0);
        let archivo_nueva = archivo_firmado(&nueva, &clave);
        let alterada = manipular_archivo(&archivo_nueva, |v| {
            v["data"]["cajas_extra"] = serde_json::json!(1);
        });
        assert!(matches!(validar_con_clave(&alterada), Err(LicenseError::FirmaInvalida)));

        // Nueva (Some(0)) a la que se le quita el campo.
        let sin_campo = manipular_archivo(&archivo_nueva, |v| {
            v["data"].as_object_mut().unwrap().remove("cajas_extra");
        });
        assert!(matches!(validar_con_clave(&sin_campo), Err(LicenseError::FirmaInvalida)));

        // Legacy (None) a la que se le agrega cajas_extra.
        let archivo_legacy = archivo_firmado(&data_base(), &clave);
        let con_campo = manipular_archivo(&archivo_legacy, |v| {
            v["data"]["cajas_extra"] = serde_json::json!(0);
        });
        assert!(matches!(validar_con_clave(&con_campo), Err(LicenseError::FirmaInvalida)));

        // La original sigue validando (la manipulación no tocó el archivo base).
        assert!(validar_con_clave(&archivo_nueva).is_ok());
        assert!(validar_con_clave(&archivo_legacy).is_ok());
    }
}
