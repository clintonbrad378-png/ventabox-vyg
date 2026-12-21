//! Lógica de licencias compatible con VentaBox Inventario.
//!
//! Replica exactamente lo que hace `license-cli/index.mjs`:
//! - Firma Ed25519 sobre el JSON compacto (`serde_json::to_string`) de
//!   `LicenseData`.
//! - Fechas locales `AAAA-MM-DD`: `emitida` = hoy, `expira` = hoy + días.
//! - Plan Básico: features `["inventario", "reportes"]` (idénticas a las
//!   licencias históricas). Plan Pro: agrega la feature `"pro"`, que es la
//!   única forma en que la app activa los límites ilimitados.
//!
//! La app VentaBox valida re-serializando `LicenseData` con serde_json y
//! verificando la firma con `PUBLIC_KEY_B64`, así que usar la misma struct y
//! el mismo serializador garantiza compatibilidad byte a byte.

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use chrono::{Days, Local, NaiveDate};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

/// Clave pública Ed25519 actual de VentaBox (`PUBLIC_KEY_B64` en
/// `src-tauri/src/license.rs`). Solo se usa para avisar en Ajustes si la
/// clave importada no coincide con la que acepta la app.
pub const VENTABOX_PUBLIC_KEY_B64: &str = "fcq4lcF/qczYaDompzHsPwpgz3u1ama+puTdTRJ54+k=";

pub const FEATURES: [&str; 2] = ["inventario", "reportes"];
pub const FEATURE_PRO: &str = "pro";

/// Plan comercial que se firma dentro de la licencia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanLicencia {
    Basico,
    Pro,
}

impl PlanLicencia {
    /// Acepta "basico", "básico", "basic" (o vacío = Básico) y "pro".
    pub fn parse(valor: &str) -> Result<Self, String> {
        let normal = valor.trim().to_lowercase().replace('á', "a");
        match normal.as_str() {
            "" | "basico" | "basic" => Ok(PlanLicencia::Basico),
            "pro" => Ok(PlanLicencia::Pro),
            _ => Err("El plan debe ser 'basico' o 'pro'.".to_string()),
        }
    }

    pub fn features(self) -> Vec<String> {
        let mut features: Vec<String> = FEATURES.iter().map(|f| (*f).to_string()).collect();
        if self == PlanLicencia::Pro {
            features.push(FEATURE_PRO.to_string());
        }
        features
    }

}

pub const DIAS_MIN: u32 = 1;
pub const DIAS_MAX: u32 = 3650;
const MAX_CLIENTE: usize = 120;
const MAX_FINGERPRINT: usize = 256;

/// Debe coincidir campo a campo con `LicenseData` de VentaBox para que
/// `serde_json::to_string` produzca exactamente los mismos bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseFile {
    pub data: LicenseData,
    pub signature: String,
}

/// Resultado de emitir una licencia (lo que consume el frontend).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenciaEmitida {
    pub data: LicenseData,
    pub signature: String,
    /// Contenido exacto del archivo `.lic` (JSON con 2 espacios).
    pub json: String,
    pub nombre_sugerido: String,
}

/// Resultado de verificar un archivo `.lic` en la pestaña Validar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultadoValidacion {
    /// Firma y formato correctos según la clave pública actual.
    pub valida: bool,
    /// Además de válida, no está vencida hoy.
    pub vigente: bool,
    pub motivo: Option<String>,
    pub data: Option<LicenseData>,
    /// Días que faltan para expirar (0 si ya venció).
    pub dias_restantes: Option<i64>,
}

pub fn normalizar_cliente(cliente: &str) -> Result<String, String> {
    let cliente = cliente.trim();
    if cliente.is_empty() {
        return Err("El nombre del cliente es obligatorio.".into());
    }
    if cliente.chars().count() > MAX_CLIENTE {
        return Err(format!(
            "El nombre del cliente es demasiado largo (máximo {} caracteres).",
            MAX_CLIENTE
        ));
    }
    Ok(cliente.to_string())
}

/// Quita espacios y saltos de línea (útil al pegar o escanear el fingerprint).
pub fn normalizar_fingerprint(fingerprint: &str) -> Result<String, String> {
    let fp: String = fingerprint.chars().filter(|c| !c.is_whitespace()).collect();
    if fp.is_empty() {
        return Err("El fingerprint es obligatorio.".into());
    }
    if fp.chars().count() > MAX_FINGERPRINT {
        return Err("El fingerprint es demasiado largo.".into());
    }
    Ok(fp)
}

/// Acepta el contenido de `private_key.txt`: seed Ed25519 de 32 bytes en
/// base64 estándar (tolera espacios y saltos de línea).
pub fn parse_seed(seed_b64: &str) -> Result<[u8; 32], String> {
    let limpio: String = seed_b64.chars().filter(|c| !c.is_whitespace()).collect();
    if limpio.is_empty() {
        return Err("Pegá el contenido de private_key.txt (la seed en base64).".into());
    }
    let bytes = B64
        .decode(limpio.as_bytes())
        .map_err(|_| "La clave privada no es base64 válido.".to_string())?;
    let seed: [u8; 32] = bytes.as_slice().try_into().map_err(|_| {
        "La clave privada debe ser una seed Ed25519 de 32 bytes (contenido de private_key.txt)."
            .to_string()
    })?;
    Ok(seed)
}

/// Clave pública (32 bytes en base64) derivada de la seed, igual que
/// `public_key.txt` / `PUBLIC_KEY_B64`.
pub fn clave_publica_b64(seed: &[u8; 32]) -> String {
    let signing = SigningKey::from_bytes(seed);
    B64.encode(signing.verifying_key().to_bytes())
}

pub fn parse_clave_publica(public_key_b64: &str) -> Result<VerifyingKey, String> {
    let bytes = B64
        .decode(public_key_b64.trim().as_bytes())
        .map_err(|_| "La clave pública guardada no es base64 válido.".to_string())?;
    let arr: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| "La clave pública debe tener 32 bytes.".to_string())?;
    VerifyingKey::from_bytes(&arr)
        .map_err(|_| "La clave pública no es una clave Ed25519 válida.".to_string())
}

fn slug_cliente(cliente: &str) -> String {
    let mut out = String::new();
    let mut ultimo_guion = true;
    for ch in cliente.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            ultimo_guion = false;
        } else if !ultimo_guion {
            out.push('-');
            ultimo_guion = true;
        }
    }
    let slug = out.trim_matches('-').to_string();
    let slug: String = slug.chars().take(32).collect();
    if slug.is_empty() {
        "cliente".to_string()
    } else {
        slug.trim_matches('-').to_string()
    }
}

/// Firma unos datos ya construidos. Valida la firma recién creada antes de
/// devolverla (guardia contra errores de serialización o de clave).
pub fn firmar_data(data: LicenseData, seed: &[u8; 32]) -> Result<LicenciaEmitida, String> {
    let signing = SigningKey::from_bytes(seed);
    let data_json = serde_json::to_string(&data)
        .map_err(|e| format!("No se pudieron serializar los datos de la licencia: {}", e))?;

    let firma = signing.sign(data_json.as_bytes());
    signing
        .verifying_key()
        .verify(data_json.as_bytes(), &firma)
        .map_err(|_| "La firma generada no se pudo verificar; no se emite la licencia.".to_string())?;

    let signature = B64.encode(firma.to_bytes());
    let archivo = LicenseFile {
        data: data.clone(),
        signature: signature.clone(),
    };
    let json = serde_json::to_string_pretty(&archivo)
        .map_err(|e| format!("No se pudo serializar el archivo de licencia: {}", e))?;
    let nombre_sugerido = format!(
        "licencia-{}-{}.lic",
        slug_cliente(&data.cliente),
        data.expira
    );

    Ok(LicenciaEmitida {
        data,
        signature,
        json,
        nombre_sugerido,
    })
}

/// Genera una licencia con una fecha "hoy" explícita (testeable), el plan
/// indicado y el cupo de cajas extra firmado.
pub fn generar_licencia_con_fecha_plan(
    cliente: &str,
    fingerprint: &str,
    dias: u32,
    hoy: NaiveDate,
    seed: &[u8; 32],
    plan: PlanLicencia,
    cajas_extra: u32,
) -> Result<LicenciaEmitida, String> {
    generar_licencia_con_fecha_plan_opcional(
        cliente,
        fingerprint,
        dias,
        hoy,
        seed,
        plan,
        Some(cajas_extra),
    )
}

/// Implementación común. `cajas_extra: None` se usa solo en tests para
/// reproducir los vectores históricos firmados sin el campo.
fn generar_licencia_con_fecha_plan_opcional(
    cliente: &str,
    fingerprint: &str,
    dias: u32,
    hoy: NaiveDate,
    seed: &[u8; 32],
    plan: PlanLicencia,
    cajas_extra: Option<u32>,
) -> Result<LicenciaEmitida, String> {
    let cliente = normalizar_cliente(cliente)?;
    let fingerprint = normalizar_fingerprint(fingerprint)?;

    if !(DIAS_MIN..=DIAS_MAX).contains(&dias) {
        return Err(format!(
            "Los días de validez deben estar entre {} y {}.",
            DIAS_MIN, DIAS_MAX
        ));
    }

    let expira = hoy
        .checked_add_days(Days::new(dias as u64))
        .ok_or_else(|| "La fecha de expiración calculada es inválida.".to_string())?;

    // Guardia de duración exacta (equivalente a diasEntre() de index.mjs).
    if (expira - hoy).num_days() != dias as i64 {
        return Err(format!(
            "Duración calculada {} días != solicitada {} días. No se genera la licencia.",
            (expira - hoy).num_days(),
            dias
        ));
    }

    let data = LicenseData {
        cliente,
        fingerprint,
        emitida: hoy.format("%Y-%m-%d").to_string(),
        expira: expira.format("%Y-%m-%d").to_string(),
        features: plan.features(),
        fingerprint_method: None,
        cajas_extra,
    };

    firmar_data(data, seed)
}

/// Genera una licencia del Plan Básico con una fecha "hoy" explícita
/// (testeable). Se conserva esta firma para los vectores y compatibilidad.
#[cfg(test)]
pub fn generar_licencia_con_fecha(
    cliente: &str,
    fingerprint: &str,
    dias: u32,
    hoy: NaiveDate,
    seed: &[u8; 32],
) -> Result<LicenciaEmitida, String> {
    generar_licencia_con_fecha_plan_opcional(
        cliente,
        fingerprint,
        dias,
        hoy,
        seed,
        PlanLicencia::Basico,
        None,
    )
}

/// Igual que `generar_licencia_con_fecha` pero con plan explícito y sin
/// `cajas_extra`: preserva los vectores históricos firmados sin el campo.
#[cfg(test)]
fn generar_licencia_con_fecha_plan_legacy(
    cliente: &str,
    fingerprint: &str,
    dias: u32,
    hoy: NaiveDate,
    seed: &[u8; 32],
    plan: PlanLicencia,
) -> Result<LicenciaEmitida, String> {
    generar_licencia_con_fecha_plan_opcional(cliente, fingerprint, dias, hoy, seed, plan, None)
}

/// Genera una licencia usando la fecha local de hoy (igual que index.mjs).
pub fn crear_licencia_con_plan(
    cliente: &str,
    fingerprint: &str,
    dias: u32,
    seed: &[u8; 32],
    plan: PlanLicencia,
    cajas_extra: u32,
) -> Result<LicenciaEmitida, String> {
    generar_licencia_con_fecha_plan(
        cliente,
        fingerprint,
        dias,
        Local::now().date_naive(),
        seed,
        plan,
        cajas_extra,
    )
}



fn invalida(motivo: &str, data: Option<LicenseData>) -> ResultadoValidacion {
    ResultadoValidacion {
        valida: false,
        vigente: false,
        motivo: Some(motivo.to_string()),
        data,
        dias_restantes: None,
    }
}

/// Verifica firma, formato y vigencia de un `.lic` con una fecha "hoy"
/// explícita (testeable). No puede comprobar el fingerprint: el teléfono que
/// emite no es el equipo del cliente.
pub fn validar_licencia_con_fecha(
    contenido: &str,
    public_key_b64: &str,
    hoy: NaiveDate,
) -> ResultadoValidacion {
    let verifying_key = match parse_clave_publica(public_key_b64) {
        Ok(k) => k,
        Err(e) => return invalida(&e, None),
    };

    let archivo: LicenseFile = match serde_json::from_str(contenido) {
        Ok(a) => a,
        Err(_) => {
            return invalida(
                "El archivo no tiene el formato de licencia esperado (JSON con data y signature).",
                None,
            )
        }
    };

    let sig_bytes = match B64.decode(archivo.signature.trim().as_bytes()) {
        Ok(b) => b,
        Err(_) => return invalida("La firma no es base64 válido.", Some(archivo.data)),
    };
    let sig_arr: [u8; 64] = match sig_bytes.as_slice().try_into() {
        Ok(a) => a,
        Err(_) => return invalida("La firma no tiene el tamaño esperado.", Some(archivo.data)),
    };
    let signature = Signature::from_bytes(&sig_arr);

    // Mismo procedimiento que validar_licencia() de VentaBox: re-serializar
    // LicenseData con serde_json y verificar la firma sobre esos bytes.
    let data_json = match serde_json::to_string(&archivo.data) {
        Ok(s) => s,
        Err(_) => return invalida("No se pudieron leer los datos de la licencia.", None),
    };
    if verifying_key
        .verify(data_json.as_bytes(), &signature)
        .is_err()
    {
        return invalida(
            "La firma de la licencia no es válida: no la emitió tu clave privada o los datos fueron alterados.",
            Some(archivo.data),
        );
    }

    let emitida = match NaiveDate::parse_from_str(&archivo.data.emitida, "%Y-%m-%d") {
        Ok(f) => f,
        Err(_) => {
            return invalida(
                "La fecha de emisión tiene un formato inválido (se espera AAAA-MM-DD).",
                Some(archivo.data),
            )
        }
    };
    let expira = match NaiveDate::parse_from_str(&archivo.data.expira, "%Y-%m-%d") {
        Ok(f) => f,
        Err(_) => {
            return invalida(
                "La fecha de expiración tiene un formato inválido (se espera AAAA-MM-DD).",
                Some(archivo.data),
            )
        }
    };
    if emitida > expira {
        return invalida(
            "La fecha de emisión es posterior a la fecha de expiración.",
            Some(archivo.data),
        );
    }

    let dias = (expira - hoy).num_days();
    let vigente = dias >= 0;
    ResultadoValidacion {
        valida: true,
        vigente,
        motivo: if vigente {
            None
        } else {
            Some(format!(
                "La licencia expiró el {} (hace {} días).",
                archivo.data.expira, -dias
            ))
        },
        data: Some(archivo.data),
        dias_restantes: Some(dias.max(0)),
    }
}

/// Valida con la fecha local de hoy.
pub fn validar_licencia(contenido: &str, public_key_b64: &str) -> ResultadoValidacion {
    validar_licencia_con_fecha(contenido, public_key_b64, Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED_B64: &str = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA=";
    const PUB_B64: &str = "ebVWLo/mVPlAeLES6KmLp5AfhTrmlb7X4OORC60ElmQ=";
    const SIG_B64: &str = "mE0UwXxCC1w5K4euB2mn51sd5m3lfpHrUqpzfosAmCAYJeUJcPpm1kvvbpjj2fy3yUpTquwSP3ACqYpIZBcgDQ==";
    const SIG2_B64: &str = "TZeY+6p4/+JeTITzO/pA0xZkvq10ferL4BOLIZWFjGA4MtQTKbkFjZtoSXGYMLUR0Kz8Jez+SS8A4mrJZRDXAg==";
    const SIG_PRO_B64: &str = "0uQf87Q4vG6VMPblYN4LOXI9Kk0FlfPPcMAh+Oe7WZYl+/cqkO6ZyDEP4KaD5jw6chRAgmZZW1cKS5mCnLsRCg==";

    fn seed() -> [u8; 32] {
        parse_seed(SEED_B64).unwrap()
    }

    fn fecha(anio: i32, mes: u32, dia: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(anio, mes, dia).unwrap()
    }

    #[test]
    fn clave_publica_coincide_con_node() {
        assert_eq!(clave_publica_b64(&seed()), PUB_B64);
    }

    #[test]
    fn firma_coincide_byte_a_byte_con_index_mjs() {
        // Vector generado con Node (mismo algoritmo que index.mjs).
        let emitida = generar_licencia_con_fecha(
            "Cliente Prueba",
            "fp-123",
            365,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();

        assert_eq!(emitida.signature, SIG_B64);
        assert_eq!(emitida.data.emitida, "2026-12-17");
        assert_eq!(emitida.data.expira, "2027-12-17");
        assert_eq!(emitida.data.features, vec!["inventario", "reportes"]);
        assert_eq!(emitida.data.fingerprint_method, None);
        assert_eq!(emitida.data.cajas_extra, None);
        assert_eq!(emitida.nombre_sugerido, "licencia-cliente-prueba-2027-12-17.lic");
    }

    #[test]
    fn plan_pro_agrega_feature_y_firma_igual_que_node() {
        let emitida = generar_licencia_con_fecha_plan_legacy(
            "Cliente Prueba",
            "fp-123",
            365,
            fecha(2026, 12, 17),
            &seed(),
            PlanLicencia::Pro,
        )
        .unwrap();

        assert_eq!(
            emitida.data.features,
            vec!["inventario", "reportes", "pro"]
        );
        assert_eq!(emitida.signature, SIG_PRO_B64);

        let data_json = serde_json::to_string(&emitida.data).unwrap();
        assert_eq!(
            data_json,
            r#"{"cliente":"Cliente Prueba","fingerprint":"fp-123","emitida":"2026-12-17","expira":"2027-12-17","features":["inventario","reportes","pro"]}"#
        );
        let r = validar_licencia_con_fecha(&emitida.json, PUB_B64, fecha(2026, 12, 17));
        assert!(r.valida && r.vigente);

        // El plan por defecto (y las licencias históricas) sigue siendo Básico.
        assert_eq!(PlanLicencia::parse("").unwrap(), PlanLicencia::Basico);
        assert_eq!(PlanLicencia::parse("básico").unwrap(), PlanLicencia::Basico);
        assert_eq!(PlanLicencia::parse("Pro").unwrap(), PlanLicencia::Pro);
        assert!(PlanLicencia::parse("oro").is_err());
        assert_eq!(PlanLicencia::Basico.features(), vec!["inventario", "reportes"]);
    }

    #[test]
    fn acentos_coinciden_con_node() {
        let emitida = generar_licencia_con_fecha(
            "Café Ñandú",
            "abc",
            30,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();
        assert_eq!(emitida.data.expira, "2027-01-16");
        assert_eq!(emitida.signature, SIG2_B64);
    }

    #[test]
    fn json_compacto_firmado_tiene_orden_de_campos_de_ventabox() {
        let emitida = generar_licencia_con_fecha(
            "Cliente Prueba",
            "fp-123",
            365,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();
        let data = LicenseData {
            cliente: "Cliente Prueba".into(),
            fingerprint: "fp-123".into(),
            emitida: "2026-12-17".into(),
            expira: "2027-12-17".into(),
            features: vec!["inventario".into(), "reportes".into()],
            fingerprint_method: None,
            cajas_extra: None,
        };
        let data_json = serde_json::to_string(&data).unwrap();
        assert_eq!(
            data_json,
            r#"{"cliente":"Cliente Prueba","fingerprint":"fp-123","emitida":"2026-12-17","expira":"2027-12-17","features":["inventario","reportes"]}"#
        );

        // El archivo guardado es JSON con 2 espacios, data primero y luego signature.
        let archivo: serde_json::Value = serde_json::from_str(&emitida.json).unwrap();
        assert_eq!(archivo["data"]["cliente"], "Cliente Prueba");
        assert_eq!(archivo["signature"], SIG_B64);
        assert!(emitida.json.starts_with("{\n  \"data\": {"));
        assert!(emitida.json.contains("\n  \"signature\": \""));
    }

    #[test]
    fn validar_acepta_licencia_propia_y_calcula_dias() {
        let emitida = generar_licencia_con_fecha(
            "Cliente Prueba",
            "fp-123",
            365,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();

        let r = validar_licencia_con_fecha(&emitida.json, PUB_B64, fecha(2026, 12, 17));
        assert!(r.valida);
        assert!(r.vigente);
        assert!(r.motivo.is_none());
        assert_eq!(r.dias_restantes, Some(365));
        assert_eq!(r.data.unwrap().cliente, "Cliente Prueba");

        // El día de expiración todavía es válido.
        let ultimo = validar_licencia_con_fecha(&emitida.json, PUB_B64, fecha(2027, 12, 17));
        assert!(ultimo.valida && ultimo.vigente && ultimo.dias_restantes == Some(0));

        // Un día después ya está vencida.
        let vencida = validar_licencia_con_fecha(&emitida.json, PUB_B64, fecha(2027, 12, 18));
        assert!(vencida.valida);
        assert!(!vencida.vigente);
        assert_eq!(vencida.dias_restantes, Some(0));
        assert!(vencida.motivo.unwrap().contains("expiró"));
    }

    #[test]
    fn validar_detecta_datos_alterados() {
        let emitida = generar_licencia_con_fecha(
            "Cliente Prueba",
            "fp-123",
            365,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();
        let alterada = emitida.json.replace("Cliente Prueba", "Otro Cliente");
        let r = validar_licencia_con_fecha(&alterada, PUB_B64, fecha(2026, 12, 17));
        assert!(!r.valida);
        assert!(!r.vigente);
        assert!(r.motivo.unwrap().contains("firma"));
    }

    #[test]
    fn validar_rechaza_otra_clave_publica_y_basura() {
        let emitida = generar_licencia_con_fecha(
            "Cliente Prueba",
            "fp-123",
            30,
            fecha(2026, 12, 17),
            &seed(),
        )
        .unwrap();

        // Clave pública de VentaBox: la licencia de prueba no fue firmada con su privada.
        let r = validar_licencia_con_fecha(&emitida.json, VENTABOX_PUBLIC_KEY_B64, fecha(2026, 12, 17));
        assert!(!r.valida);
        assert!(r.motivo.unwrap().contains("firma"));

        let r = validar_licencia_con_fecha("no es json", PUB_B64, fecha(2026, 12, 17));
        assert!(!r.valida);
        assert!(r.data.is_none());

        let r = validar_licencia_con_fecha("{}", PUB_B64, fecha(2026, 12, 17));
        assert!(!r.valida);
    }

    #[test]
    fn fechas_exactas_en_bisiesto_y_fin_de_mes() {
        // 2026-01-01 + 30 días = 2026-01-31
        let e = generar_licencia_con_fecha("A", "fp", 30, fecha(2026, 1, 1), &seed()).unwrap();
        assert_eq!(e.data.expira, "2026-01-31");

        // 2028 es bisiesto: 2028-02-28 + 2 días = 2028-03-01
        let e = generar_licencia_con_fecha("A", "fp", 2, fecha(2028, 2, 28), &seed()).unwrap();
        assert_eq!(e.data.expira, "2028-03-01");

        // Un año desde 2028-02-29 = 2029-02-28
        let e = generar_licencia_con_fecha("A", "fp", 365, fecha(2028, 2, 29), &seed()).unwrap();
        assert_eq!(e.data.expira, "2029-02-28");

        // 10 años (máximo)
        let e = generar_licencia_con_fecha("A", "fp", 3650, fecha(2026, 12, 17), &seed()).unwrap();
        assert_eq!(e.data.expira, "2036-12-14");
    }

    #[test]
    fn valida_entradas() {
        let s = seed();
        let hoy = fecha(2026, 12, 17);

        assert!(generar_licencia_con_fecha("   ", "fp", 30, hoy, &s).is_err());
        assert!(generar_licencia_con_fecha("A", "  ", 30, hoy, &s).is_err());
        assert!(generar_licencia_con_fecha("A", "fp", 0, hoy, &s).is_err());
        assert!(generar_licencia_con_fecha("A", "fp", 3651, hoy, &s).is_err());

        // Normaliza espacios y saltos de línea.
        let e = generar_licencia_con_fecha("  Saily  ", " 3244-3232 \n", 30, hoy, &s).unwrap();
        assert_eq!(e.data.cliente, "Saily");
        assert_eq!(e.data.fingerprint, "3244-3232");

        assert!(parse_seed("no-es-base64!!").is_err());
        assert!(parse_seed("AQID").is_err());
        assert_eq!(parse_seed(SEED_B64).unwrap(), s);
        // Tolerante a saltos de línea al copiar el archivo.
        let con_saltos = format!("{}\n", SEED_B64);
        assert_eq!(parse_seed(&con_saltos).unwrap(), s);
    }

    /// Verifica las licencias reales del repo (si existen en disco) para
    /// confirmar compatibilidad con lo que ya emite VentaBox. En CI no están
    /// (están git-ignored) y el test simplemente no hace nada.
    #[test]
    fn verifica_licencias_reales_del_repo_si_existen() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let hoy = fecha(2026, 12, 16);
        let mut revisadas = 0;
        for nombre in ["license.lic", "licenciatest.lic", "licencia.lic", "licenceSaily.lic"] {
            let ruta = base.join(nombre);
            if let Ok(contenido) = std::fs::read_to_string(&ruta) {
                let r = validar_licencia_con_fecha(&contenido, VENTABOX_PUBLIC_KEY_B64, hoy);
                assert!(
                    r.valida,
                    "{} debería validar con la clave pública de VentaBox: {:?}",
                    nombre, r.motivo
                );
                revisadas += 1;
            }
        }
        eprintln!("licencias reales verificadas: {}", revisadas);
    }

    #[test]
    fn firmas_nuevas_incluyen_cajas_extra() {
        let hoy = fecha(2026, 12, 17);

        let con_cero = generar_licencia_con_fecha_plan(
            "Cliente Prueba",
            "fp-123",
            365,
            hoy,
            &seed(),
            PlanLicencia::Basico,
            0,
        )
        .unwrap();
        assert_eq!(con_cero.data.cajas_extra, Some(0));
        let json = serde_json::to_string(&con_cero.data).unwrap();
        assert!(json.ends_with(r#""cajas_extra":0}"#), "json: {json}");
        let r = validar_licencia_con_fecha(&con_cero.json, PUB_B64, hoy);
        assert!(r.valida && r.vigente);
        assert_eq!(r.data.unwrap().cajas_extra, Some(0));

        let con_tres = generar_licencia_con_fecha_plan(
            "Cliente Prueba",
            "fp-123",
            365,
            hoy,
            &seed(),
            PlanLicencia::Pro,
            3,
        )
        .unwrap();
        assert_eq!(con_tres.data.cajas_extra, Some(3));
        let json = serde_json::to_string(&con_tres.data).unwrap();
        assert!(json.ends_with(r#""cajas_extra":3}"#), "json: {json}");
        let r = validar_licencia_con_fecha(&con_tres.json, PUB_B64, hoy);
        assert!(r.valida);
        assert_eq!(r.data.unwrap().cajas_extra, Some(3));
    }

    #[test]
    fn licencia_legacy_sin_cajas_extra_sigue_validando() {
        let hoy = fecha(2026, 12, 17);
        let legacy =
            generar_licencia_con_fecha("Cliente Prueba", "fp-123", 365, hoy, &seed()).unwrap();
        let json = serde_json::to_string(&legacy.data).unwrap();
        assert!(!json.contains("cajas_extra"), "legacy sin campo: {json}");

        let r = validar_licencia_con_fecha(&legacy.json, PUB_B64, hoy);
        assert!(r.valida && r.vigente);
        assert_eq!(r.data.unwrap().cajas_extra, None);
    }

    /// Modifica el JSON ya emitido (no la firma) para simular manipulación.
    fn manipular(json: &str, f: impl FnOnce(&mut serde_json::Value)) -> String {
        let mut valor: serde_json::Value = serde_json::from_str(json).unwrap();
        f(&mut valor);
        serde_json::to_string_pretty(&valor).unwrap()
    }

    #[test]
    fn manipular_o_quitar_cajas_extra_invalida_la_firma() {
        let hoy = fecha(2026, 12, 17);
        let nueva = generar_licencia_con_fecha_plan(
            "Cliente Prueba",
            "fp-123",
            365,
            hoy,
            &seed(),
            PlanLicencia::Basico,
            0,
        )
        .unwrap();

        // 0 -> 1
        let alterada = manipular(&nueva.json, |v| {
            v["data"]["cajas_extra"] = serde_json::json!(1);
        });
        let r = validar_licencia_con_fecha(&alterada, PUB_B64, hoy);
        assert!(!r.valida);
        assert!(r.motivo.unwrap().contains("firma"));

        // Quitar el campo de una licencia nueva.
        let sin_campo = manipular(&nueva.json, |v| {
            v["data"].as_object_mut().unwrap().remove("cajas_extra");
        });
        let r = validar_licencia_con_fecha(&sin_campo, PUB_B64, hoy);
        assert!(!r.valida);
        assert!(r.motivo.unwrap().contains("firma"));

        // Agregar el campo a una legacy.
        let legacy =
            generar_licencia_con_fecha("Cliente Prueba", "fp-123", 365, hoy, &seed()).unwrap();
        let con_campo = manipular(&legacy.json, |v| {
            v["data"]["cajas_extra"] = serde_json::json!(0);
        });
        let r = validar_licencia_con_fecha(&con_campo, PUB_B64, hoy);
        assert!(!r.valida);
        assert!(r.motivo.unwrap().contains("firma"));

        // Las originales siguen válidas.
        assert!(validar_licencia_con_fecha(&nueva.json, PUB_B64, hoy).valida);
        assert!(validar_licencia_con_fecha(&legacy.json, PUB_B64, hoy).valida);
    }
}
