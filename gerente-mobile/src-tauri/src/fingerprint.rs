#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::process::Command;

#[cfg(target_os = "linux")]
use std::path::PathBuf;

/// Todas las huellas estables que este equipo puede presentar, en orden de
/// prioridad. La primera es la "primaria": la que se muestra en la pantalla
/// de activación y con la que se emiten licencias y demos nuevas. El resto
/// son candidatas de aceptación: una licencia firmada se considera de este
/// equipo si su fingerprint coincide con **cualquiera** de ellas.
///
/// Esto evita el fallo clásico: la licencia se emitió con el método A
/// (p. ej. el UUID vía WMIC) y días después ese método deja de responder
/// (WMIC eliminado en Windows recientes, una fuente DMI no legible…) y el
/// equipo pasa a identificarse por el método B, rechazando una licencia
/// válida. Con el conjunto de candidatas, basta que un método estable
/// coincida. Las candidatas incluyen además los valores "legados" tal cual
/// los producían las versiones anteriores, para no invalidar licencias ya
/// entregadas.
pub fn get_fingerprint_candidatas() -> Result<Vec<String>, String> {
    let (candidatas, errores) = candidatas_internas();
    if candidatas.is_empty() {
        Err(format!(
            "No se pudo identificar el equipo: {}",
            errores.join(" | ")
        ))
    } else {
        Ok(candidatas)
    }
}

/// Fingerprint primario del equipo (el primero de `get_fingerprint_candidatas`).
pub fn get_fingerprint() -> Result<String, String> {
    get_fingerprint_candidatas().map(|candidatas| candidatas[0].clone())
}

fn push_unico(candidatas: &mut Vec<String>, id: Option<String>) {
    if let Some(id) = id {
        let id = id.trim().to_string();
        if !id.is_empty() && !candidatas.contains(&id) {
            candidatas.push(id);
        }
    }
}

fn candidatas_internas() -> (Vec<String>, Vec<String>) {
    let mut candidatas: Vec<String> = Vec::new();
    let mut errores: Vec<String> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        // Valores crudos legados (una sola ejecución de cada comando) para
        // aceptación de licencias antiguas; y versiones validadas para ser
        // primaria/candidatas nuevas.
        let uuid_wmic_crudo = try_wmic_uuid_crudo();
        let bios_crudo = try_wmic_serial_crudo("bios", "serialnumber");
        let baseboard_crudo = try_wmic_serial_crudo("baseboard", "serialnumber");
        let disco_crudo = try_wmic_serial_crudo("diskdrive", "serial");

        // 1) Primarias validadas, de más a menos estable.
        push_unico(&mut candidatas, try_cim_uuid());
        if candidatas.is_empty() {
            errores.push("CIM (PowerShell) UUID no disponible".to_string());
        }
        push_unico(
            &mut candidatas,
            uuid_wmic_crudo.as_deref().and_then(es_uuid_valido),
        );
        push_unico(
            &mut candidatas,
            bios_crudo.as_deref().and_then(es_serial_valido),
        );
        push_unico(
            &mut candidatas,
            baseboard_crudo.as_deref().and_then(es_serial_valido),
        );
        push_unico(
            &mut candidatas,
            disco_crudo.as_deref().and_then(es_serial_valido),
        );
        push_unico(&mut candidatas, try_vol_serial());

        // 2) Candidatas legadas sin validar (licencias ya emitidas con los
        //    criterios antiguos, incluidos placeholders de BIOS).
        push_unico(&mut candidatas, bios_crudo);
        push_unico(&mut candidatas, baseboard_crudo);
        push_unico(&mut candidatas, disco_crudo);
        push_unico(&mut candidatas, uuid_wmic_crudo);

        push_unico(&mut candidatas, try_hostname());
        if candidatas.is_empty() {
            errores.push("wmic/vol/CIM y hostname no disponibles".to_string());
        }
    }

    #[cfg(target_os = "linux")]
    {
        let machine_id = try_file("/etc/machine-id")
            .filter(|id| !id.chars().all(|c| c == '0'));
        let product_uuid = try_file("/sys/class/dmi/id/product_uuid")
            .filter(|id| !es_todo_ceros(id));

        if machine_id.is_none() {
            errores.push("/etc/machine-id no disponible".to_string());
        }
        if product_uuid.is_none() {
            errores.push("product_uuid (DMI) no disponible".to_string());
        }

        // Primaria nueva: solo el machine-id (estable aunque cambie la
        // legibilidad del DMI). Antes se hasheaba el conjunto variable
        // {machine-id?, product_uuid?}: si una fuente aparecía o dejaba de
        // ser legible, el hash cambiaba por completo.
        if let Some(mid) = &machine_id {
            push_unico(&mut candidatas, Some(fingerprint_combinado(mid)));
        }
        // Candidatas legadas: el combinado anterior y el UUID suelto.
        if let (Some(mid), Some(uuid)) = (&machine_id, &product_uuid) {
            push_unico(
                &mut candidatas,
                Some(fingerprint_combinado(&format!("{}|{}", mid, uuid))),
            );
        }
        if machine_id.is_none() {
            if let Some(uuid) = &product_uuid {
                push_unico(&mut candidatas, Some(fingerprint_combinado(uuid)));
            }
        }

        if candidatas.is_empty() {
            // Sin machine-id ni UUID de placa (contenedores, equipos antiguos):
            // se usa un identificador persistente propio. Nunca boot_id, que
            // cambia en cada arranque e invalidaría la licencia al reiniciar.
            match id_persistente_linux() {
                Ok(Some(id)) => push_unico(&mut candidatas, Some(id)),
                Ok(None) => errores.push("no hay directorio para guardar el id del equipo".to_string()),
                Err(e) => errores.push(e),
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let disco = try_diskutil_uuid();
        push_unico(
            &mut candidatas,
            disco.as_deref().and_then(es_uuid_valido),
        );
        if candidatas.is_empty() {
            errores.push("diskutil/UUID no disponible".to_string());
        }

        let serial_crudo = try_hardware_serial();
        push_unico(
            &mut candidatas,
            serial_crudo.as_deref().and_then(es_serial_valido),
        );
        // Legado: tal cual lo producían las versiones anteriores.
        push_unico(&mut candidatas, disco);
        push_unico(&mut candidatas, serial_crudo);
    }

    // Android no expone machine-id ni UUID de motherboard, y boot_id cambia
    // con cada arranque. La identidad del dispositivo se deriva de un UUID v4
    // persistido en el directorio privado de la app (estable hasta que se
    // desinstala la app). lib.rs exporta VENTABOX_DATA_DIR en el setup.
    #[cfg(target_os = "android")]
    {
        push_unico(&mut candidatas, id_dispositivo_android(&mut errores));
    }

    (candidatas, errores)
}

/// UUID con formato estricto 8-4-4-4-12 y sin ser todo ceros ni todo F.
/// Devuelve el UUID en mayúsculas si es válido.
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn es_uuid_valido(s: &str) -> Option<String> {
    let t = s.trim().to_uppercase();
    if t.len() != 36 {
        return None;
    }
    for (i, b) in t.bytes().enumerate() {
        if i == 8 || i == 13 || i == 18 || i == 23 {
            if b != b'-' {
                return None;
            }
        } else if !b.is_ascii_hexdigit() {
            return None;
        }
    }
    let hex: String = t.chars().filter(|c| *c != '-').collect();
    if hex.chars().all(|c| c == '0') || hex.chars().all(|c| c == 'F') {
        return None;
    }
    Some(t)
}

/// Serial de hardware utilizable como identificador: longitud mínima, con
/// algún carácter alfanumérico, no repetitivo constante y no placeholder
/// conocido de fabricantes ("To be filled by O.E.M.", "Default string"…).
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn es_serial_valido(s: &str) -> Option<String> {
    let t = s.trim().to_uppercase();
    if t.len() < 4 {
        return None;
    }
    if !t.chars().any(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let primero = t.chars().next()?;
    if t.chars().all(|c| c == primero) {
        return None;
    }
    const PLACEHOLDERS: &[&str] = &[
        "TO BE FILLED BY O.E.M.",
        "DEFAULT STRING",
        "NONE",
        "N/A",
        "NOT APPLICABLE",
        "NOT SPECIFIED",
        "SYSTEM SERIAL NUMBER",
        "SERIAL NUMBER",
        "SERIALNUMBER",
        "UNKNOWN",
        "00000000",
        "FFFFFFFF",
    ];
    if PLACEHOLDERS.contains(&t.as_str()) {
        return None;
    }
    Some(t)
}

#[cfg(target_os = "windows")]
fn extract_hex_pattern(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let bytes = trimmed.as_bytes();

        let mut start = None;
        for (i, &b) in bytes.iter().enumerate() {
            if b.is_ascii_hexdigit() {
                if start.is_none() {
                    start = Some(i);
                }
            } else if b == b'-' {
                continue;
            } else if let Some(s) = start.take() {
                let candidate = &trimmed[s..i];
                let parts: Vec<&str> = candidate.split('-').collect();
                if parts.len() == 2
                    && parts[0].len() == 4
                    && parts[1].len() == 4
                    && parts[0].chars().all(|c| c.is_ascii_hexdigit())
                    && parts[1].chars().all(|c| c.is_ascii_hexdigit())
                {
                    return Some(candidate.to_uppercase());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn extract_uuid(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let bytes = trimmed.as_bytes();

        if trimmed.len() < 36 {
            continue;
        }

        let mut start = None;
        for (i, &b) in bytes.iter().enumerate() {
            if b.is_ascii_hexdigit() {
                if start.is_none() {
                    start = Some(i);
                }
            } else if b == b'-' || b == b'{' || b == b'}' {
                continue;
            } else if let Some(s) = start.take() {
                let candidate = &trimmed[s..i];
                let clean: String = candidate.chars().filter(|c| c.is_ascii_hexdigit() || *c == '-').collect();
                if clean.len() == 36 && clean.chars().filter(|&c| c == '-').count() == 4 {
                    return Some(clean.to_uppercase());
                }
            }
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    // La app se compila como subsistema GUI: sin CREATE_NO_WINDOW cada
    // subproceso de consola (wmic, powershell, cmd, hostname) abriría su
    // propia ventana de consola parpadeando en pantalla.
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn try_vol_serial() -> Option<String> {
    let stdout = run_cmd("cmd", &["/C", "vol", "C:"])?;
    let serial = extract_hex_pattern(&stdout)?;
    // Un volumen recién formateado puede reportar ceros; no sirve de huella.
    if serial.chars().filter(|c| *c != '-').all(|c| c == '0') {
        return None;
    }
    Some(serial)
}

/// UUID de placa vía CIM/PowerShell. WMIC está deprecado y puede no venir
/// instalado en Windows recientes, por eso esta es la vía primaria.
#[cfg(target_os = "windows")]
fn try_cim_uuid() -> Option<String> {
    let stdout = run_cmd(
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "(Get-CimInstance Win32_ComputerSystemProduct -Property UUID).UUID",
        ],
    )?;
    stdout.lines().find_map(es_uuid_valido)
}

/// Valor de la primera línea de datos de `wmic <clase> get <propiedad>`
/// (salta la cabecera), en mayúsculas y sin recortar por validación alguna:
/// es el valor "legado" de aceptación.
#[cfg(target_os = "windows")]
fn try_wmic_serial_crudo(clase: &str, propiedad: &str) -> Option<String> {
    let stdout = run_cmd("wmic", &[clase, "get", propiedad])?;
    stdout.lines().map(|l| l.trim().to_uppercase()).find(|l| {
        !l.is_empty()
            && !l.eq_ignore_ascii_case(propiedad)
            && !l.eq_ignore_ascii_case("serial")
            && !l.eq_ignore_ascii_case("serialnumber")
    })
}

#[cfg(target_os = "windows")]
fn try_wmic_uuid_crudo() -> Option<String> {
    let stdout = run_cmd("wmic", &["csproduct", "get", "uuid"])?;
    stdout
        .lines()
        .map(|l| l.trim().to_uppercase())
        .find(|l| l.len() >= 36)
}

#[cfg(target_os = "windows")]
fn try_hostname() -> Option<String> {
    // Intenta la variable de entorno primero (rápido, sin subproceso)
    if let Ok(h) = std::env::var("COMPUTERNAME") {
        let h = h.trim().to_uppercase();
        if h.len() >= 3 {
            return Some(format!("HOST-{}", h));
        }
    }
    // Respaldo: ejecuta el comando hostname
    let output = run_cmd("hostname", &[])?;
    let h = output.trim().to_uppercase();
    if h.len() >= 3 {
        Some(format!("HOST-{}", h))
    } else {
        None
    }
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn fingerprint_combinado(entrada: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(entrada.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn try_file(path: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let id = content.trim().to_string();
    if !id.is_empty() {
        Some(id)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn es_todo_ceros(id: &str) -> bool {
    let limpio: String = id.chars().filter(|c| *c != '-').collect();
    !limpio.is_empty() && limpio.chars().all(|c| c == '0')
}

#[cfg(target_os = "linux")]
fn directorio_datos_linux() -> Option<PathBuf> {
    if let Ok(dir) = std::env::var("VENTABOX_DATA_DIR") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return Some(PathBuf::from(dir));
        }
    }
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return Some(PathBuf::from(dir).join("VentaBox"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = home.trim();
        if !home.is_empty() {
            return Some(PathBuf::from(home).join(".local/share/VentaBox"));
        }
    }
    None
}

/// Device id persistente para Linux cuando no hay identificadores de hardware.
/// Se genera una sola vez y se guarda en el directorio de datos de la app.
#[cfg(target_os = "linux")]
fn id_persistente_linux() -> Result<Option<String>, String> {
    let dir = match directorio_datos_linux() {
        Some(d) => d,
        None => return Ok(None),
    };
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear '{}': {}", dir.display(), e))?;
    let archivo = dir.join("ventabox_device_id.txt");
    if let Some(id) = try_file(archivo.to_str().unwrap_or("")) {
        return Ok(Some(id));
    }
    let nuevo = generar_uuid_v4();
    std::fs::write(&archivo, &nuevo)
        .map_err(|e| format!("No se pudo guardar el id del equipo: {}", e))?;
    Ok(Some(nuevo))
}

#[cfg(target_os = "android")]
fn id_dispositivo_android(errores: &mut Vec<String>) -> Option<String> {
    let dir = match std::env::var("VENTABOX_DATA_DIR") {
        Ok(d) if !d.is_empty() => d,
        _ => {
            errores.push("VENTABOX_DATA_DIR no definida".to_string());
            return None;
        }
    };

    let dir = dir.trim_end_matches('/').to_string();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        errores.push(format!("No se pudo asegurar el directorio de datos: {}", e));
        return None;
    }

    let archivo = format!("{}/ventabox_device_id.txt", dir);
    if let Some(id) = try_file(&archivo) {
        return Some(id);
    }
    errores.push("device id no persistido; generando uno nuevo".to_string());

    let nuevo = generar_uuid_v4();
    match std::fs::write(&archivo, &nuevo) {
        Ok(()) => Some(nuevo),
        Err(e) => {
            errores.push(format!("No se pudo guardar el device id: {}", e));
            None
        }
    }
}

// UUID v4 canónico (rand ya es dependencia del proyecto).
#[cfg(any(target_os = "linux", target_os = "android"))]
fn generar_uuid_v4() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let a: u32 = rng.gen();
    let b: u16 = rng.gen();
    let c: u16 = rng.gen();
    let d: u16 = (rng.gen::<u16>() & 0x3FFF) | 0x8000;
    let e: u64 = rng.gen();
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a, b, c & 0x0FFF, d, e & 0xFFFF_FFFF_FFFF
    )
}

#[cfg(target_os = "macos")]
fn run_macos_cmd(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn try_diskutil_uuid() -> Option<String> {
    let stdout = run_macos_cmd("diskutil", &["info", "/"])?;
    extract_uuid(&stdout)
}

#[cfg(target_os = "macos")]
fn try_hardware_serial() -> Option<String> {
    let stdout = run_macos_cmd("system_profiler", &["SPHardwareDataType"])?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.to_lowercase().contains("serial number") {
            if let Some(val) = trimmed.split(':').nth(1) {
                let serial = val.trim().to_string();
                if !serial.is_empty() {
                    return Some(serial.to_uppercase());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_unico_deduplica_y_ignora_vacios() {
        let mut candidatas = vec!["AAA".to_string()];
        push_unico(&mut candidatas, Some("AAA".to_string()));
        push_unico(&mut candidatas, Some("  BBB  ".to_string()));
        push_unico(&mut candidatas, Some("   ".to_string()));
        push_unico(&mut candidatas, None);
        assert_eq!(candidatas, vec!["AAA".to_string(), "BBB".to_string()]);
    }

    #[test]
    fn candidatas_no_vacias_en_este_equipo() {
        let candidatas = get_fingerprint_candidatas().expect("Debe haber al menos una candidata");
        assert!(!candidatas.is_empty());
        assert_eq!(get_fingerprint().unwrap(), candidatas[0]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn todo_ceros_se_detecta() {
        assert!(es_todo_ceros("00000000-0000-0000-0000-000000000000"));
        assert!(es_todo_ceros("0000"));
        assert!(!es_todo_ceros("0123-0000"));
        assert!(!es_todo_ceros(""));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn uuid_valido_estricto() {
        assert_eq!(
            es_uuid_valido("32444335-3232-3530-5931-313532324435").as_deref(),
            Some("32444335-3232-3530-5931-313532324435")
        );
        assert!(es_uuid_valido("ffffffff-ffff-ffff-ffff-ffffffffffff").is_none());
        assert!(es_uuid_valido("00000000-0000-0000-0000-000000000000").is_none());
        assert!(es_uuid_valido("To be filled by O.E.M.").is_none());
        assert!(es_uuid_valido("1234").is_none());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn serial_valido_rechaza_placeholders() {
        assert_eq!(es_serial_valido(" abc-1234 ").as_deref(), Some("ABC-1234"));
        assert!(es_serial_valido("To be filled by O.E.M.").is_none());
        assert!(es_serial_valido("Default string").is_none());
        assert!(es_serial_valido("00000000").is_none());
        assert!(es_serial_valido("XXXX").is_none());
        assert!(es_serial_valido("ab").is_none());
    }
}
