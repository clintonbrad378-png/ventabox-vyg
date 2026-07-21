use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use chrono::{Local, NaiveDate};
use base64::{engine::general_purpose, Engine as _};
use std::fs;

use crate::fingerprint::get_fingerprint;

const PUBLIC_KEY_B64: &str = "lrKnllrO9ry7Lg9Uk8Dqu1aUkQBsekq9l1dGmcg76ME=";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LicenseData {
    pub cliente: String,
    pub fingerprint: String,
    pub emitida: String,
    pub expira: String,
    pub features: Vec<String>,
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

    let expira = NaiveDate::parse_from_str(&license_file.data.expira, "%Y-%m-%d")
        .map_err(|_| LicenseError::FormatoInvalido)?;

    if Local::now().date_naive() > expira {
        return Err(LicenseError::Expirada);
    }

    Ok(license_file.data)
}
