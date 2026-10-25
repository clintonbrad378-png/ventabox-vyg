#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::process::Command;

#[cfg(target_os = "linux")]
use std::path::PathBuf;

pub fn get_fingerprint() -> Result<String, String> {
    let mut errores: Vec<String> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if let Some(id) = try_wmic_uuid() {
            return Ok(id);
        }
        errores.push("wmic csproduct uuid falló".to_string());

        if let Some(id) = try_vol_serial() {
            return Ok(id);
        }
        errores.push("vol C: no devolvió un serial válido".to_string());

        if let Some(id) = try_disk_serial() {
            return Ok(id);
        }
        errores.push("wmic diskdrive serial falló".to_string());

        if let Some(id) = try_bios_serial() {
            return Ok(id);
        }
        errores.push("wmic bios serial falló".to_string());

        if let Some(id) = try_baseboard_serial() {
            return Ok(id);
        }
        errores.push("wmic baseboard serial falló".to_string());

        if let Some(id) = try_hostname() {
            return Ok(id);
        }
        errores.push("hostname no disponible".to_string());
    }

    #[cfg(target_os = "linux")]
    {
        let mut partes: Vec<String> = Vec::new();
        if let Some(id) = try_file("/etc/machine-id") {
            partes.push(id);
        } else {
            errores.push("/etc/machine-id no disponible".to_string());
        }

        if let Some(uuid) = try_file("/sys/class/dmi/id/product_uuid") {
            partes.push(uuid);
        } else {
            errores.push("product_uuid (DMI) no disponible".to_string());
        }

        if !partes.is_empty() {
            return Ok(fingerprint_combinado(&partes.join("|")));
        }

        // Sin machine-id ni UUID de placa (contenedores, equipos antiguos):
        // se usa un identificador persistente propio. Nunca boot_id, que
        // cambia en cada arranque e invalidaría la licencia al reiniciar.
        match id_persistente_linux() {
            Ok(Some(id)) => return Ok(id),
            Ok(None) => errores.push("no hay directorio para guardar el id del equipo".to_string()),
            Err(e) => errores.push(e),
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(id) = try_diskutil_uuid() {
            return Ok(id);
        }
        errores.push("diskutil volume UUID falló".to_string());

        if let Some(id) = try_hardware_serial() {
            return Ok(id);
        }
        errores.push("system_profiler serial falló".to_string());
    }

    // Android no expone machine-id ni UUID de motherboard, y boot_id cambia
    // con cada arranque. La identidad del dispositivo se deriva de un UUID v4
    // persistido en el directorio privado de la app (estable hasta que se
    // desinstala la app). lib.rs exporta VENTABOX_DATA_DIR en el setup.
    #[cfg(target_os = "android")]
    {
        let dir = match std::env::var("VENTABOX_DATA_DIR") {
            Ok(d) if !d.is_empty() => d,
            _ => {
                errores.push("VENTABOX_DATA_DIR no definida".to_string());
                return Err(format!(
                    "No se pudo identificar el dispositivo Android: {}",
                    errores.join(" | ")
                ));
            }
        };

        let dir = dir.trim_end_matches('/').to_string();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Err(format!("No se pudo asegurar el directorio de datos: {}", e));
        }

        let archivo = format!("{}/ventabox_device_id.txt", dir);
        if let Some(id) = try_file(&archivo) {
            return Ok(id);
        }
        errores.push("device id no persistido; generando uno nuevo".to_string());

        let nuevo = generar_uuid_v4();
        std::fs::write(&archivo, &nuevo)
            .map_err(|e| format!("No se pudo guardar el device id: {}", e))?;
        return Ok(nuevo);
    }

    Err(format!(
        "No se pudo identificar el equipo: {}",
        errores.join(" | ")
    ))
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
fn has_any_hexdigit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_hexdigit())
}

#[cfg(target_os = "windows")]
fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn try_vol_serial() -> Option<String> {
    let stdout = run_cmd("cmd", &["/C", "vol", "C:"])?;
    extract_hex_pattern(&stdout)
}

#[cfg(target_os = "windows")]
fn try_wmic_uuid() -> Option<String> {
    let stdout = run_cmd("wmic", &["csproduct", "get", "uuid"])?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.len() >= 36 && has_any_hexdigit(trimmed) {
            return Some(trimmed.to_uppercase());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn try_disk_serial() -> Option<String> {
    let stdout = run_cmd("wmic", &["diskdrive", "get", "serial"])?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("serialnumber")
            && has_any_hexdigit(trimmed)
        {
            return Some(trimmed.to_uppercase());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn try_bios_serial() -> Option<String> {
    let stdout = run_cmd("wmic", &["bios", "get", "serialnumber"])?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("serialnumber")
            && trimmed.len() > 3
            && has_any_hexdigit(trimmed)
        {
            return Some(trimmed.to_uppercase());
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn try_baseboard_serial() -> Option<String> {
    let stdout = run_cmd("wmic", &["baseboard", "get", "serialnumber"])?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("serialnumber")
            && trimmed.len() > 3
            && has_any_hexdigit(trimmed)
        {
            return Some(trimmed.to_uppercase());
        }
    }
    None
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
