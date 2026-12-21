//! Almacenamiento seguro de la clave privada Ed25519 en el dispositivo.
//!
//! La seed (32 bytes) se guarda cifrada en `app_data_dir/clave.json` con
//! Argon2id (derivación desde el PIN) + XChaCha20-Poly1305. La clave solo
//! existe en claro en memoria mientras la app está desbloqueada; al arrancar
//! siempre está bloqueada. Nunca se embebe en el APK ni se escribe en claro.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use argon2::Argon2;
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use ed25519_dalek::SigningKey;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::license::{clave_publica_b64, parse_seed, VENTABOX_PUBLIC_KEY_B64};

const ARCHIVO_CLAVE: &str = "clave.json";
const VERSION_ALMACEN: u32 = 1;
const AAD: &[u8] = b"ventabox-licencias-clave-v1";
const PIN_MIN: usize = 4;
const PIN_MAX: usize = 256;

#[derive(Debug, Serialize, Deserialize)]
struct ClaveAlmacenada {
    version: u32,
    kdf: String,
    salt: String,
    nonce: String,
    ciphertext: String,
    public_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoClave {
    pub configurada: bool,
    pub desbloqueada: bool,
    pub public_key_b64: Option<String>,
    /// true si la clave pública derivada es la que acepta VentaBox hoy.
    pub coincide_ventabox: bool,
}

/// Clave desbloqueada en memoria (solo durante la sesión).
#[derive(Default)]
pub struct KeyState {
    signing: Mutex<Option<SigningKey>>,
}

impl KeyState {
    /// Devuelve la seed desbloqueada (el llamador debe envolverla en
    /// `Zeroizing` para borrarla de memoria al terminar).
    pub fn seed_actual(&self) -> Result<[u8; 32], String> {
        let guard = self
            .signing
            .lock()
            .map_err(|_| "El estado de la clave está bloqueado; reiniciá la app.".to_string())?;
        guard.as_ref().map(|s| s.to_bytes()).ok_or_else(|| {
            "La clave privada está bloqueada. Ingresá tu PIN para continuar.".to_string()
        })
    }

    pub fn desbloqueada(&self) -> bool {
        self.signing
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false)
    }

    pub fn bloquear(&self) {
        if let Ok(mut guard) = self.signing.lock() {
            *guard = None;
        }
    }

    fn set(&self, signing: SigningKey) -> Result<(), String> {
        let mut guard = self
            .signing
            .lock()
            .map_err(|_| "El estado de la clave está bloqueado; reiniciá la app.".to_string())?;
        *guard = Some(signing);
        Ok(())
    }
}

fn ruta_clave(app_dir: &Path) -> PathBuf {
    app_dir.join(ARCHIVO_CLAVE)
}

fn leer_almacen(app_dir: &Path) -> Result<Option<ClaveAlmacenada>, String> {
    match fs::read_to_string(ruta_clave(app_dir)) {
        Ok(contenido) => serde_json::from_str(&contenido).map(Some).map_err(|_| {
            "El archivo de clave guardado está dañado. Borrá la clave desde Ajustes y volvé a importarla."
                .to_string()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("No se pudo leer la clave guardada: {}", e)),
    }
}

fn escribir_almacen(app_dir: &Path, almacen: &ClaveAlmacenada) -> Result<(), String> {
    fs::create_dir_all(app_dir)
        .map_err(|e| format!("No se pudo crear el directorio de datos: {}", e))?;
    let contenido = serde_json::to_string_pretty(almacen)
        .map_err(|e| format!("No se pudo serializar la clave: {}", e))?;
    let destino = ruta_clave(app_dir);
    let temporal = app_dir.join("clave.json.tmp");
    fs::write(&temporal, contenido)
        .map_err(|e| format!("No se pudo guardar la clave: {}", e))?;
    if fs::rename(&temporal, &destino).is_err() {
        // En algunos sistemas rename no reemplaza un archivo existente.
        let _ = fs::remove_file(&destino);
        fs::rename(&temporal, &destino).map_err(|e| {
            let _ = fs::remove_file(&temporal);
            format!("No se pudo guardar la clave: {}", e)
        })?;
    }
    Ok(())
}

pub fn validar_pin(pin: &str) -> Result<(), String> {
    let largo = pin.chars().count();
    if largo < PIN_MIN {
        return Err(format!(
            "El PIN debe tener al menos {} caracteres.",
            PIN_MIN
        ));
    }
    if largo > PIN_MAX {
        return Err("El PIN es demasiado largo.".into());
    }
    Ok(())
}

fn derivar_llave(pin: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let mut llave = Zeroizing::new([0u8; 32]);
    Argon2::default()
        .hash_password_into(pin.as_bytes(), salt, llave.as_mut())
        .map_err(|e| format!("No se pudo derivar la llave desde el PIN: {}", e))?;
    Ok(llave)
}

fn cifrar(seed: &[u8; 32], pin: &str) -> Result<ClaveAlmacenada, String> {
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 24];
    let mut rng = rand::rngs::OsRng;
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce);

    let llave = derivar_llave(pin, &salt)?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(llave.as_ref()));
    let ciphertext = cipher
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: seed,
                aad: AAD,
            },
        )
        .map_err(|_| "No se pudo cifrar la clave privada.".to_string())?;

    Ok(ClaveAlmacenada {
        version: VERSION_ALMACEN,
        kdf: "argon2id".to_string(),
        salt: B64.encode(salt),
        nonce: B64.encode(nonce),
        ciphertext: B64.encode(ciphertext),
        public_key: clave_publica_b64(seed),
    })
}

fn decodificar_exacto(texto: &str, largo: usize, campo: &str) -> Result<Vec<u8>, String> {
    let bytes = B64
        .decode(texto.as_bytes())
        .map_err(|_| format!("La clave guardada está dañada ({} inválido).", campo))?;
    if bytes.len() != largo {
        return Err(format!(
            "La clave guardada está dañada ({} con tamaño incorrecto).",
            campo
        ));
    }
    Ok(bytes)
}

fn descifrar(almacen: &ClaveAlmacenada, pin: &str) -> Result<[u8; 32], String> {
    if almacen.version != VERSION_ALMACEN || almacen.kdf != "argon2id" {
        return Err(
            "El formato de la clave guardada no es compatible. Volvé a importarla.".into(),
        );
    }
    let salt = decodificar_exacto(&almacen.salt, 16, "sal")?;
    let nonce = decodificar_exacto(&almacen.nonce, 24, "nonce")?;
    let ciphertext = B64
        .decode(almacen.ciphertext.as_bytes())
        .map_err(|_| "La clave guardada está dañada.".to_string())?;

    let llave = derivar_llave(pin, &salt)?;
    let cipher = XChaCha20Poly1305::new(Key::from_slice(llave.as_ref()));
    let plano = cipher
        .decrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &ciphertext,
                aad: AAD,
            },
        )
        // El fallo de autenticación en AEAD es indistinguible de un PIN
        // incorrecto: no se filtra información extra.
        .map_err(|_| "PIN incorrecto.".to_string())?;
    let plano = Zeroizing::new(plano);

    let seed: [u8; 32] = plano.as_slice().try_into().map_err(|_| {
        "La clave descifrada no tiene el tamaño esperado. Volvé a importarla.".to_string()
    })?;
    if clave_publica_b64(&seed) != almacen.public_key {
        return Err(
            "La clave guardada no coincide con su clave pública. Volvé a importarla.".into(),
        );
    }
    Ok(seed)
}

pub fn estado(app_dir: &Path, key_state: &KeyState) -> Result<EstadoClave, String> {
    let almacen = leer_almacen(app_dir)?;
    Ok(EstadoClave {
        configurada: almacen.is_some(),
        desbloqueada: key_state.desbloqueada(),
        public_key_b64: almacen.as_ref().map(|a| a.public_key.clone()),
        coincide_ventabox: almacen
            .as_ref()
            .map(|a| a.public_key == VENTABOX_PUBLIC_KEY_B64)
            .unwrap_or(false),
    })
}

/// Importa la seed (contenido de private_key.txt), la cifra con el PIN y deja
/// la clave desbloqueada en memoria. Si ya existe una clave distinta exige
/// `reemplazar = true`.
pub fn importar(
    app_dir: &Path,
    key_state: &KeyState,
    seed_b64: &str,
    pin: &str,
    reemplazar: bool,
) -> Result<(), String> {
    validar_pin(pin)?;
    let seed = Zeroizing::new(parse_seed(seed_b64)?);
    if ruta_clave(app_dir).exists() && !reemplazar {
        return Err(
            "Ya hay una clave privada configurada. Confirmá que querés reemplazarla.".into(),
        );
    }
    let almacen = cifrar(&seed, pin)?;
    escribir_almacen(app_dir, &almacen)?;
    key_state.set(SigningKey::from_bytes(&seed))
}

pub fn desbloquear(app_dir: &Path, key_state: &KeyState, pin: &str) -> Result<(), String> {
    let almacen = leer_almacen(app_dir)?
        .ok_or_else(|| "No hay ninguna clave privada configurada.".to_string())?;
    let seed = Zeroizing::new(descifrar(&almacen, pin)?);
    key_state.set(SigningKey::from_bytes(&seed))
}

pub fn cambiar_pin(
    app_dir: &Path,
    key_state: &KeyState,
    pin_actual: &str,
    pin_nuevo: &str,
) -> Result<(), String> {
    validar_pin(pin_nuevo)?;
    let almacen = leer_almacen(app_dir)?
        .ok_or_else(|| "No hay ninguna clave privada configurada.".to_string())?;
    let seed = Zeroizing::new(descifrar(&almacen, pin_actual)?);
    let nuevo = cifrar(&seed, pin_nuevo)?;
    escribir_almacen(app_dir, &nuevo)?;
    key_state.set(SigningKey::from_bytes(&seed))
}

/// Borra la clave guardada tras verificar el PIN.
pub fn borrar(app_dir: &Path, key_state: &KeyState, pin: &str) -> Result<(), String> {
    let almacen = leer_almacen(app_dir)?
        .ok_or_else(|| "No hay ninguna clave privada configurada.".to_string())?;
    let _seed = Zeroizing::new(descifrar(&almacen, pin)?);
    match fs::remove_file(ruta_clave(app_dir)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("No se pudo borrar la clave guardada: {}", e)),
    }
    key_state.bloquear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::parse_seed;

    const SEED_B64: &str = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA=";
    const PUB_B64: &str = "ebVWLo/mVPlAeLES6KmLp5AfhTrmlb7X4OORC60ElmQ=";

    fn dir_temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ventabox_lic_key_test_{}_{}",
            std::process::id(),
            nombre
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn importar_bloquear_desbloquear_y_cambiar_pin() {
        let dir = dir_temporal("ciclo");
        let state = KeyState::default();

        let e = estado(&dir, &state).unwrap();
        assert!(!e.configurada && !e.desbloqueada);

        importar(&dir, &state, SEED_B64, "1234", false).unwrap();
        let e = estado(&dir, &state).unwrap();
        assert!(e.configurada && e.desbloqueada);
        assert_eq!(e.public_key_b64.as_deref(), Some(PUB_B64));
        assert!(!e.coincide_ventabox);

        // La seed en memoria coincide.
        assert_eq!(state.seed_actual().unwrap(), parse_seed(SEED_B64).unwrap());

        // El archivo guardado no contiene la seed en claro.
        let guardado = fs::read_to_string(dir.join(ARCHIVO_CLAVE)).unwrap();
        assert!(!guardado.contains(SEED_B64));
        let json: serde_json::Value = serde_json::from_str(&guardado).unwrap();
        assert_eq!(json["kdf"], "argon2id");
        assert_eq!(json["public_key"], PUB_B64);

        state.bloquear();
        assert!(!estado(&dir, &state).unwrap().desbloqueada);
        assert!(state.seed_actual().is_err());

        // PIN incorrecto.
        let err = desbloquear(&dir, &state, "0000").unwrap_err();
        assert_eq!(err, "PIN incorrecto.");
        assert!(!state.desbloqueada());

        // PIN correcto.
        desbloquear(&dir, &state, "1234").unwrap();
        assert!(state.desbloqueada());
        assert_eq!(state.seed_actual().unwrap(), parse_seed(SEED_B64).unwrap());

        // Cambiar PIN invalida el anterior.
        cambiar_pin(&dir, &state, "1234", "clave-nueva").unwrap();
        state.bloquear();
        assert_eq!(
            desbloquear(&dir, &state, "1234").unwrap_err(),
            "PIN incorrecto."
        );
        desbloquear(&dir, &state, "clave-nueva").unwrap();

        // Borrar exige el PIN correcto y luego bloquea.
        assert!(borrar(&dir, &state, "otro").is_err());
        borrar(&dir, &state, "clave-nueva").unwrap();
        assert!(!estado(&dir, &state).unwrap().configurada);
        assert!(!state.desbloqueada());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn importar_valida_entradas_y_reemplazo() {
        let dir = dir_temporal("validaciones");
        let state = KeyState::default();

        assert!(importar(&dir, &state, "no-es-base64!!", "1234", false).is_err());
        assert!(importar(&dir, &state, "AQID", "1234", false).is_err());
        assert!(importar(&dir, &state, SEED_B64, "12", false).is_err());
        assert!(importar(&dir, &state, "   ", "1234", false).is_err());

        importar(&dir, &state, SEED_B64, "1234", false).unwrap();
        // Sin reemplazar=true no se sobrescribe.
        assert!(importar(&dir, &state, SEED_B64, "5678", false).is_err());

        // Reemplazar usa el PIN nuevo.
        importar(&dir, &state, SEED_B64, "5678", true).unwrap();
        state.bloquear();
        assert!(desbloquear(&dir, &state, "1234").is_err());
        desbloquear(&dir, &state, "5678").unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn archivo_danado_no_paniquea() {
        let dir = dir_temporal("danado");
        let state = KeyState::default();
        fs::write(dir.join(ARCHIVO_CLAVE), "{ esto no es json").unwrap();
        assert!(estado(&dir, &state).is_err());
        assert!(desbloquear(&dir, &state, "1234").is_err());

        // Ciphertext manipulado: falla la autenticación, no explota.
        importar(&dir, &state, SEED_B64, "1234", true).unwrap();
        let mut json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join(ARCHIVO_CLAVE)).unwrap()).unwrap();
        let ct = json["ciphertext"].as_str().unwrap().to_string();
        let mut bytes = B64.decode(ct).unwrap();
        bytes[0] ^= 0xff;
        json["ciphertext"] = serde_json::Value::String(B64.encode(bytes));
        fs::write(dir.join(ARCHIVO_CLAVE), serde_json::to_string(&json).unwrap()).unwrap();
        state.bloquear();
        assert_eq!(
            desbloquear(&dir, &state, "1234").unwrap_err(),
            "PIN incorrecto."
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
