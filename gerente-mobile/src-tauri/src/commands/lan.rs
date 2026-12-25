//! Cliente WiFi del gerente: EXTRACTO de `src-tauri/src/commands/lan.rs`.
//!
//! La app grande tiene el canal completo (servidor HTTP receptor, importación
//! de ventas en la computadora y asignación de puntos/Mi Cadena). El teléfono
//! del gerente solo necesita el lado CLIENTE: descubrir la computadora,
//! guardar el destino, probar la conexión, enviar la cola de ventas pendientes
//! y descargar/aplicar el catálogo.
//!
//! Las funciones se copiaron verbatim del original siempre que no dependieran
//! del servidor. NO se copiaron: servidor HTTP (`atender`, `responder`,
//! `leer_peticion`, `lan_servidor_*`), importación de ventas del lado PC
//! (`procesar_lote`, `importar_venta*`), puntos/Mi Cadena (`lan_listar_puntos`,
//! `lan_asignar_punto`, `activar_wifi_punto_plan`, `lan_eliminar_punto`, …) ni
//! la construcción del catálogo del servidor (`construir_catalogo_db`).
//! `ips_locales` se incluye porque el envío automático la usa para no hablarse
//! a sí mismo.
//!
//! Al cambiar el original hay que re-sincronizar este extracto a mano:
//! `gerente-mobile/scripts/verificar-paridad.sh` documenta la excepción.
//!
//! **Añadido del mini (no existe en el original):** la sección «Fase 3:
//! estado y ops» al final del archivo implementa el espejo del estado de la PC
//! (`POST /api/estado`) y el envío de la cola de operaciones (`POST /api/ops`)
//! apoyándose en `crate::sync_ops`.

use std::collections::HashSet;
use std::io::Read;
use std::net::{IpAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use chrono::Local;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use crate::database::Database;
use crate::sync_ops;
use crate::util::r2;

const PUERTO_DISCOVERY: u16 = 14552;
const SONDA_DISCOVERY: &[u8] = b"ventabox-descubrir";

// ---------------------------------------------------------------------------
// Helpers compartidos
// ---------------------------------------------------------------------------

/// Emite un evento a la webview (silencioso: la UI debe arreglárselas sin él).
fn emitir(app: &AppHandle, evento: &str, payload: impl Serialize + Clone) {
    use tauri::Emitter;
    let _ = app.emit(evento, payload);
}

fn generar_dispositivo_id() -> String {
    let n: u128 = rand::thread_rng().gen();
    format!("{:016x}", n & 0xffff_ffff_ffff_ffff)
}

/// IPs locales visibles en la red. Se prueban primero las puertas de enlace
/// típicas de puntos de acceso móviles: si la computadora está conectada al
/// hotspot del teléfono, el `connect` UDP elige esa interfaz y devuelve su IP
/// aunque exista otra red (Ethernet) como ruta predeterminada.
fn ips_locales() -> Vec<String> {
    let mut ips = Vec::new();
    {
        let mut agregar = |destino: &str, exigir_misma_red: bool| {
            let ip_destino = destino.split(':').next().unwrap_or("");
            let prefijo = ip_destino
                .rfind('.')
                .map(|pos| &ip_destino[..=pos])
                .unwrap_or(ip_destino);
            if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
                if socket.connect(destino).is_ok() {
                    if let Ok(addr) = socket.local_addr() {
                        let ip = addr.ip().to_string();
                        if !ip.starts_with("127.")
                            && (!exigir_misma_red || ip.starts_with(prefijo))
                            && !ips.contains(&ip)
                        {
                            ips.push(ip);
                        }
                    }
                }
            }
        };

        // Subredes habituales de hotspot Android/iPhone/Windows/Linux.
        for destino in [
            "192.168.43.1:80",
            "192.168.42.1:80",
            "192.168.49.1:80",
            "192.168.232.1:80",
            "192.168.137.1:80",
            "172.20.10.1:80",
            "10.42.0.1:80",
            "192.168.0.1:80",
            "192.168.1.1:80",
            "192.168.2.1:80",
            "192.168.4.1:80",
            "192.168.8.1:80",
            "192.168.50.1:80",
            "192.168.100.1:80",
        ] {
            agregar(destino, true);
        }
        // Ruta predeterminada (red principal de la computadora).
        for destino in ["8.8.8.8:80", "1.1.1.1:443"] {
            agregar(destino, false);
        }
    }

    // La primera IP se usa para el QR: priorizar las subredes de hotspot.
    ips.sort_by_key(|ip| {
        let hotspot = [
            "192.168.42.",
            "192.168.43.",
            "192.168.49.",
            "192.168.50.",
            "192.168.100.",
            "192.168.137.",
            "192.168.232.",
            "172.20.10.",
            "10.42.0.",
        ]
        .iter()
        .any(|prefijo| ip.starts_with(*prefijo));
        if hotspot {
            0
        } else {
            1
        }
    });
    ips
}

fn capitalizar(s: &str) -> String {
    let trimmed = s.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}


// ---------------------------------------------------------------------------
// Cliente HTTP (móvil o cualquier equipo emisor)
// ---------------------------------------------------------------------------

const TIMEOUT_CONEXION: Duration = Duration::from_secs(6);
const TIMEOUT_ENVIO: Duration = Duration::from_secs(90);

/// Tope propio para cualquier cuerpo de respuesta HTTP (éxito o error).
const MAX_CUERPO_RESPUESTA: usize = 4 * 1024 * 1024;
/// Límites de los datos de identificación enviados a la PC.
const MAX_PIN_CHARS: usize = 128;
const MAX_OP_ID_CHARS: usize = 128;

/// Lee un cuerpo completo con un tope de bytes. Devuelve error si lo excede,
/// sin llegar a materializar una respuesta arbitrariamente grande.
fn leer_cuerpo_con_tope<R: Read>(lector: R, max: usize) -> Result<String, String> {
    let mut bytes = Vec::new();
    let mut limitado = lector.take(max as u64 + 1);
    limitado
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Respuesta ilegible: {}", e))?;
    if bytes.len() > max {
        return Err(format!(
            "La respuesta del servidor excede el tamaño máximo permitido ({} bytes)",
            max
        ));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn leer_cuerpo_limitado<R: Read>(lector: R) -> Result<String, String> {
    leer_cuerpo_con_tope(lector, MAX_CUERPO_RESPUESTA)
}

/// Mensaje de error HTTP del cliente LAN.
///
/// - `error` y `codigo` en el cuerpo: `El servidor respondió {code} [{codigo}]: {error}`.
/// - solo `error`: `El servidor respondió {code}: {error}`.
/// - sin datos: `El servidor respondió con error {code}`.
fn mensaje_error_http(code: u16, cuerpo: Option<&Value>) -> String {
    let codigo = cuerpo
        .and_then(|v| v.get("codigo"))
        .and_then(|c| c.as_str());
    let error = cuerpo
        .and_then(|v| v.get("error"))
        .and_then(|e| e.as_str());
    match (codigo, error) {
        (Some(c), Some(m)) => format!("El servidor respondió {} [{}]: {}", code, c, m),
        (Some(c), None) => format!("El servidor respondió {} [{}]", code, c),
        (None, Some(m)) => format!("El servidor respondió {}: {}", code, m),
        (None, None) => format!("El servidor respondió con error {}", code),
    }
}

fn http_post_json(
    url: &str,
    pin: &str,
    body: &Value,
    extras: &[(&str, String)],
) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT_ENVIO).build();
    let mut peticion = agent
        .post(url)
        .timeout(TIMEOUT_CONEXION)
        .set("X-VB-Pin", pin);
    for (k, v) in extras {
        peticion = peticion.set(k, v);
    }
    let response = peticion.send_json(body.clone()).map_err(|e| match e {
        ureq::Error::Status(code, resp) => {
            // También los cuerpos de error están sujetos al tope: nunca se
            // llama a `into_string()` sin cota.
            let valor = leer_cuerpo_limitado(resp.into_reader())
                .ok()
                .and_then(|cuerpo| serde_json::from_str::<Value>(&cuerpo).ok());
            mensaje_error_http(code, valor.as_ref())
        }
        otro => format!("No se pudo conectar: {}", otro),
    })?;
    let texto = leer_cuerpo_limitado(response.into_reader())?;
    let valor = serde_json::from_str::<Value>(&texto)
        .map_err(|e| format!("La respuesta no es JSON válido: {}", e))?;
    // Un 200 con ok:false también es un fallo: conservar código y mensaje.
    if let Some(error) = error_de_respuesta(&valor) {
        return Err(error);
    }
    Ok(valor)
}

/// Convierte una respuesta JSON con `ok:false` en el error de la llamada,
/// conservando código y mensaje del servidor. `None` si la respuesta es válida.
fn error_de_respuesta(valor: &Value) -> Option<String> {
    if valor.get("ok").and_then(|o| o.as_bool()) != Some(false) {
        return None;
    }
    let codigo = valor.get("codigo").and_then(|c| c.as_str());
    let error = valor
        .get("error")
        .and_then(|e| e.as_str())
        .unwrap_or("error desconocido");
    Some(match codigo {
        Some(c) => format!("El servidor respondió [{}]: {}", c, error),
        None => format!("El servidor respondió: {}", error),
    })
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ServidorDestino {
    pub ip: String,
    pub puerto: u16,
    pub pin: String,
}

fn validar_destino(destino: &ServidorDestino) -> Result<(), String> {
    let ip = destino.ip.trim();
    if ip.is_empty() {
        return Err("La IP del servidor está vacía".to_string());
    }
    // Solo direcciones IP literales (IPv4 o IPv6): rechaza hostnames, URLs,
    // puertos embebidos y cualquier carácter extraño que pueda inyectarse en
    // la URL.
    ip.parse::<IpAddr>()
        .map_err(|_| "La IP del servidor no es válida".to_string())?;
    // `puerto` es u16, así que el rango válido es 1..=65535 (solo falta 0).
    if destino.puerto == 0 {
        return Err("El puerto es inválido".to_string());
    }
    let pin = destino.pin.trim();
    if pin.is_empty() {
        return Err("El PIN está vacío".to_string());
    }
    if pin.chars().count() > MAX_PIN_CHARS {
        return Err(format!(
            "El PIN es demasiado largo (máximo {} caracteres)",
            MAX_PIN_CHARS
        ));
    }
    if pin
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err("El PIN contiene caracteres no permitidos".to_string());
    }
    Ok(())
}

/// Construye la URL base de una ruta de la API usando la IP ya validada y
/// normalizada por `IpAddr` (con corchetes para IPv6), sin concatenar nunca
/// texto arbitrario del usuario en el host.
fn url_destino(destino: &ServidorDestino, ruta: &str) -> Result<String, String> {
    validar_destino(destino)?;
    let ip: IpAddr = destino
        .ip
        .trim()
        .parse()
        .map_err(|_| "La IP del servidor no es válida".to_string())?;
    let host = match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{}]", v6),
    };
    if !ruta.starts_with('/')
        || ruta
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("La ruta de la API no es válida".to_string());
    }
    Ok(format!("http://{}:{}{}", host, destino.puerto, ruta))
}

/// Resuelve el `op_id` de una operación en vivo: opcional; si se envía se
/// reutiliza tal cual (idempotente), si falta se genera uno nuevo.
fn resolver_op_id(op_id: Option<String>) -> Result<String, String> {
    match op_id {
        Some(id) => {
            let id = id.trim().to_string();
            validar_op_id(&id)?;
            Ok(id)
        }
        None => Ok(sync_ops::generar_op_id()),
    }
}

fn validar_op_id(op_id: &str) -> Result<(), String> {
    if op_id.is_empty() {
        return Err("El op_id no puede estar vacío".to_string());
    }
    if op_id.chars().count() > MAX_OP_ID_CHARS {
        return Err(format!(
            "El op_id es demasiado largo (máximo {} caracteres)",
            MAX_OP_ID_CHARS
        ));
    }
    if !op_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("El op_id contiene caracteres no permitidos".to_string());
    }
    Ok(())
}

fn guardar_destino(db: &Database, destino: &ServidorDestino) -> Result<(), String> {
    let destino = ServidorDestino {
        ip: destino.ip.trim().to_string(),
        puerto: destino.puerto,
        pin: destino.pin.trim().to_string(),
    };
    validar_destino(&destino)?;
    db.with_transaction(|conn| {
        for (key, valor) in [
            ("lan_cliente_ip", destino.ip.clone()),
            ("lan_cliente_puerto", destino.puerto.to_string()),
            ("lan_cliente_pin", destino.pin.clone()),
        ] {
            conn.execute(
                "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
                rusqlite::params![key, valor],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn lan_guardar_servidor(db: State<Database>, destino: ServidorDestino) -> Result<(), String> {
    db.licencia.validar()?;
    guardar_destino(&db, &destino)
}

fn leer_destino_guardado(conn: &rusqlite::Connection) -> Option<ServidorDestino> {
    let get = |key: &str| -> Option<String> {
        conn.query_row(
            "SELECT value FROM app_config WHERE key=?1",
            rusqlite::params![key],
            |row| row.get(0),
        )
        .ok()
    };
    let ip = get("lan_cliente_ip");
    let puerto = get("lan_cliente_puerto").and_then(|v| v.parse().ok());
    let pin = get("lan_cliente_pin");
    match (ip, puerto, pin) {
        (Some(ip), Some(puerto), Some(pin)) if !ip.is_empty() => {
            Some(ServidorDestino { ip, puerto, pin })
        }
        _ => None,
    }
}

#[tauri::command]
pub fn lan_obtener_servidor(db: State<Database>) -> Result<Option<ServidorDestino>, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(leer_destino_guardado(&conn))
}

fn encabezados_dispositivo(db: &Database) -> Vec<(&'static str, String)> {
    let id = dispositivo_id(db).unwrap_or_default();
    let negocio: String = {
        let Ok(conn) = db.conn.lock() else {
            return vec![("X-Vb-Device", id)];
        };
        conn.query_row(
            "SELECT value FROM app_config WHERE key='business_name'",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "VentaBox".to_string())
    };
    vec![("X-Vb-Device", id), ("X-Vb-Nombre", negocio)]
}

#[derive(Debug, Serialize)]
pub struct PingResultado {
    pub negocio: String,
    pub version: String,
    /// Nombre del punto WiFi asignado a este dispositivo en el servidor
    /// (None si no hay asignación aún).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub punto: Option<String>,
    /// Id del negocio de Mi Cadena asignado (None = tienda principal).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negocio_id: Option<i64>,
}

fn ping_destino(
    destino: &ServidorDestino,
    extras: &[(&str, String)],
) -> Result<PingResultado, String> {
    let url = url_destino(destino, "/api/ping")?;
    let respuesta = http_post_json(&url, destino.pin.trim(), &json!({}), extras)?;
    let ok = respuesta
        .get("ok")
        .and_then(|o| o.as_bool())
        .unwrap_or(false);
    if !ok {
        return Err("El servidor no aceptó la conexión".to_string());
    }
    let punto = respuesta
        .get("punto")
        .and_then(|p| p.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.trim().is_empty());
    let negocio_id = respuesta
        .get("negocio_id")
        .and_then(|n| n.as_i64())
        .filter(|n| *n > 0);
    Ok(PingResultado {
        negocio: respuesta
            .get("negocio")
            .and_then(|n| n.as_str())
            .unwrap_or("VentaBox")
            .to_string(),
        version: respuesta
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string(),
        punto,
        negocio_id,
    })
}

#[tauri::command(async)]
pub fn lan_probar_conexion(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<PingResultado, String> {
    db.licencia.validar()?;
    let extras = encabezados_dispositivo(&db);
    ping_destino(&destino, &extras)
}

// ---------------------------------------------------------------------------
// Cola local de ventas pendientes (emisor)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct PendienteItem {
    pub nombre: String,
    pub categoria: String,
    pub unidad_medida: String,
    pub cantidad: f64,
    pub precio_unitario: f64,
    pub precio_costo: f64,
}

#[derive(Debug, Serialize)]
pub struct VentaPendiente {
    pub id: i64,
    pub total: f64,
    pub fecha: String,
    pub dependiente: String,
    pub modo_pago: String,
    pub cliente: String,
    pub monto_transferencia: f64,
    pub monto_efectivo: f64,
    pub items: Vec<PendienteItem>,
}

#[derive(Debug, Serialize)]
pub struct VentasPendientes {
    pub cantidad: usize,
    pub total: f64,
    pub dispositivo_id: String,
    pub ventas: Vec<VentaPendiente>,
}

fn dispositivo_id(db: &Database) -> Result<String, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let existente: Option<String> = conn
        .query_row(
            "SELECT value FROM app_config WHERE key='lan_dispositivo_id'",
            [],
            |row| row.get(0),
        )
        .ok();
    if let Some(id) = existente.filter(|s| !s.is_empty()) {
        return Ok(id);
    }
    let id = generar_dispositivo_id();
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES ('lan_dispositivo_id', ?1)",
        rusqlite::params![id],
    )
    .map_err(|e| e.to_string())?;
    Ok(id)
}

fn recoger_pendientes(db: &Database) -> Result<VentasPendientes, String> {
    let id = dispositivo_id(db)?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;

    let ventas: Vec<(i64, f64, String, String, String, String, f64, f64)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, total, created_at, COALESCE(dependiente,''),
                        COALESCE(modo_pago,'efectivo'), COALESCE(cliente,''),
                        COALESCE(monto_transferencia,0), COALESCE(monto_efectivo,0)
                 FROM sales WHERE COALESCE(subida_lan,1) = 0 ORDER BY id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    let mut total = 0.0;
    let mut lista: Vec<VentaPendiente> = Vec::with_capacity(ventas.len());
    for (id, v_total, fecha, dependiente, modo_pago, cliente, mt, me) in ventas {
        total = r2(total + v_total);
        let items: Vec<PendienteItem> = {
            let mut stmt = conn
                .prepare(
                    "SELECT p.nombre, COALESCE(p.categoria,''), COALESCE(p.unidad_medida,'Unidades'),
                            si.cantidad, si.precio_unitario, COALESCE(si.precio_costo, 0)
                     FROM sale_items si
                     JOIN products p ON p.id = si.product_id
                     WHERE si.sale_id=?1",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(rusqlite::params![id], |row| {
                    Ok(PendienteItem {
                        nombre: row.get(0)?,
                        categoria: row.get(1)?,
                        unidad_medida: row.get(2)?,
                        cantidad: row.get(3)?,
                        precio_unitario: row.get(4)?,
                        precio_costo: row.get(5)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.filter_map(|r| r.ok()).collect()
        };
        lista.push(VentaPendiente {
            id,
            total: v_total,
            fecha,
            dependiente,
            modo_pago,
            cliente,
            monto_transferencia: mt,
            monto_efectivo: me,
            items,
        });
    }

    Ok(VentasPendientes {
        cantidad: lista.len(),
        total,
        dispositivo_id: id,
        ventas: lista,
    })
}

#[tauri::command]
pub fn lan_ventas_pendientes(db: State<Database>) -> Result<VentasPendientes, String> {
    db.licencia.validar()?;
    recoger_pendientes(&db)
}

#[derive(Debug, Serialize)]
pub struct EnvioResultado {
    pub enviadas: usize,
    pub fallidas: usize,
    pub ya_importadas: usize,
    pub detalles: Vec<String>,
}

#[tauri::command(async)]
pub fn lan_enviar_ventas(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<EnvioResultado, String> {
    db.licencia.validar()?;
    validar_destino(&destino)?;
    enviar_ventas_interno(&db, &destino)
}

/// Envío de la cola de ventas pendientes a la computadora. Reutilizado por el
/// comando clásico y por `lan_sincronizar_catalogo` (que empuja las ventas
/// antes de descargar el catálogo, para que la computadora descunte ese stock)
/// y por el envío automático.
fn enviar_ventas_interno(
    db: &Database,
    destino: &ServidorDestino,
) -> Result<EnvioResultado, String> {
    // Serializa el envío de ventas: dos ciclos concurrentes no pueden leer
    // el mismo lote y aplicar los resultados dos veces.
    let _guard = GuardEnvioVentas::tomar()?;
    validar_destino(destino)?;
    let dispositivo_local = dispositivo_id(db)?;
    let pendientes = recoger_pendientes(db)?;
    if pendientes.cantidad == 0 {
        return Ok(EnvioResultado {
            enviadas: 0,
            fallidas: 0,
            ya_importadas: 0,
            detalles: vec!["No hay ventas pendientes de enviar".to_string()],
        });
    }

    let negocio: String = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT value FROM app_config WHERE key='business_name'",
            [],
            |row| row.get(0),
        )
        .unwrap_or_else(|_| "VentaBox".to_string())
    };
    let extras = vec![
        ("X-Vb-Device", dispositivo_local.clone()),
        ("X-Vb-Nombre", negocio.clone()),
    ];

    let payload = json!({
        "dispositivo": negocio,
        "dispositivo_id": dispositivo_local,
        "ventas": pendientes.ventas.iter().map(|venta| {
            json!({
                "folio": venta.id.to_string(),
                "fecha": venta.fecha,
                "dependiente": venta.dependiente,
                "modo_pago": venta.modo_pago,
                "monto_transferencia": venta.monto_transferencia,
                "monto_efectivo": venta.monto_efectivo,
                "cliente": venta.cliente,
                "items": venta.items.iter().map(|item| {
                    json!({
                        "nombre": item.nombre,
                        "categoria": item.categoria,
                        "unidad_medida": item.unidad_medida,
                        "cantidad": item.cantidad,
                        "precio_unitario": item.precio_unitario,
                        "precio_costo": item.precio_costo,
                    })
                }).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>(),
    });

    let url = url_destino(destino, "/api/ventas")?;
    let respuesta = http_post_json(&url, destino.pin.trim(), &payload, &extras)?;
    let resultados = respuesta
        .get("resultados")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "El servidor no devolvió los resultados del envío de ventas".to_string())?;

    let lote: HashSet<i64> = pendientes.ventas.iter().map(|venta| venta.id).collect();
    validar_resultados_envio(resultados, &lote)?;

    let (enviadas, fallidas, ya_importadas, detalles) =
        db.with_transaction(|conn| aplicar_resultados_envio(conn, resultados))?;

    Ok(EnvioResultado {
        enviadas,
        fallidas,
        ya_importadas,
        detalles,
    })
}

/// Verifica que la respuesta cubra exactamente el lote enviado: sin folios
/// inventados, sin duplicados y sin ventas del lote a las que les falte
/// resultado. Evita que una respuesta incompleta se reporte como éxito 0/0.
fn validar_resultados_envio(resultados: &[Value], lote: &HashSet<i64>) -> Result<(), String> {
    if resultados.is_empty() {
        return Err("El servidor no devolvió los resultados del envío de ventas".to_string());
    }
    let mut vistos: HashSet<i64> = HashSet::new();
    for resultado in resultados {
        let folio = resultado
            .get("folio")
            .and_then(|f| f.as_str())
            .and_then(|f| f.parse::<i64>().ok())
            .ok_or_else(|| "El servidor devolvió un resultado sin folio válido".to_string())?;
        if !lote.contains(&folio) {
            return Err(format!(
                "El servidor devolvió un resultado para una venta que no pertenece al lote enviado (#{})",
                folio
            ));
        }
        if !vistos.insert(folio) {
            return Err(format!(
                "El servidor devolvió resultados duplicados para la venta #{}",
                folio
            ));
        }
    }
    if vistos.len() != lote.len() {
        return Err(format!(
            "El servidor no devolvió el resultado de {} venta(s) del lote enviado",
            lote.len() - vistos.len()
        ));
    }
    Ok(())
}

/// Verifica que la respuesta de `/api/ops` cubra exactamente el lote enviado:
/// sin `op_id` inválidos, sin duplicados y sin operaciones del lote a las que
/// les falte resultado. Igual que `validar_resultados_envio` para ventas.
fn validar_resultados_ops(resultados: &[Value], lote: &HashSet<String>) -> Result<(), String> {
    if resultados.is_empty() {
        return Err("El servidor no devolvió los resultados de las operaciones".to_string());
    }
    let mut vistos: HashSet<String> = HashSet::new();
    for resultado in resultados {
        let op_id = resultado
            .get("op_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "El servidor devolvió un resultado sin op_id válido".to_string())?;
        if !lote.contains(op_id) {
            return Err(format!(
                "El servidor devolvió un resultado para una operación que no pertenece al lote enviado ({})",
                op_id
            ));
        }
        if !vistos.insert(op_id.to_string()) {
            return Err(format!(
                "El servidor devolvió resultados duplicados para la operación {}",
                op_id
            ));
        }
    }
    if vistos.len() != lote.len() {
        return Err(format!(
            "El servidor no devolvió el resultado de {} operación(es) del lote enviado",
            lote.len() - vistos.len()
        ));
    }
    Ok(())
}

/// Aplica a la cola local los resultados por venta devueltos por la
/// computadora: solo las confirmadas (`ok`) salen de la cola
/// (`subida_lan = 1`). Las fallidas quedan pendientes para reenviar y sus
/// detalles incluyen el código de la API cuando existe.
fn aplicar_resultados_envio(
    conn: &rusqlite::Connection,
    resultados: &[Value],
) -> Result<(usize, usize, usize, Vec<String>), String> {
    let mut enviadas = 0usize;
    let mut fallidas = 0usize;
    let mut ya_importadas = 0usize;
    let mut detalles: Vec<String> = Vec::new();

    for resultado in resultados {
        let folio = resultado
            .get("folio")
            .and_then(|f| f.as_str())
            .and_then(|f| f.parse::<i64>().ok());
        let Some(id) = folio else { continue };
        let ok = resultado
            .get("ok")
            .and_then(|o| o.as_bool())
            .unwrap_or(false);
        if !ok {
            fallidas += 1;
            let error = resultado
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("desconocido");
            match resultado.get("codigo").and_then(|c| c.as_str()) {
                Some(codigo) => {
                    detalles.push(format!("Venta #{} falló [{}]: {}", id, codigo, error))
                }
                None => detalles.push(format!("Venta #{} falló: {}", id, error)),
            }
            continue;
        }
        if resultado
            .get("ya_importada")
            .and_then(|y| y.as_bool())
            .unwrap_or(false)
        {
            ya_importadas += 1;
            detalles.push(format!("Venta #{} ya estaba importada", id));
        } else {
            enviadas += 1;
            if let Some(aviso) = resultado.get("aviso").and_then(|a| a.as_str()) {
                detalles.push(format!("Venta #{}: {}", id, aviso));
            }
        }
        // Solo se marcan las confirmadas por la computadora (y ya_importadas
        // también sale de la cola, su venta ya vive en la computadora).
        conn.execute(
            "UPDATE sales SET subida_lan = 1 WHERE id=?1 AND COALESCE(subida_lan,1) = 0",
            rusqlite::params![id],
        )
        .map_err(|e| e.to_string())?;
    }

    Ok((enviadas, fallidas, ya_importadas, detalles))
}

// ---------------------------------------------------------------------------
// Sincronización PC → teléfono (descarga y aplicación del catálogo)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct CatalogoTienda {
    cantidad: f64,
    precio_venta: f64,
    #[serde(default)]
    stock_minimo: f64,
}

#[derive(Debug, Deserialize)]
struct CatalogoProducto {
    nombre: String,
    #[serde(default)]
    descripcion: String,
    #[serde(default)]
    categoria: String,
    #[serde(default)]
    unidad_medida: String,
    #[serde(default)]
    precio_costo: f64,
    #[serde(default)]
    stock_minimo: f64,
    #[serde(default = "por_defecto_activo")]
    activo: bool,
    tienda: Option<CatalogoTienda>,
}

fn por_defecto_activo() -> bool {
    true
}

#[derive(Debug, Deserialize)]
struct CatalogoConfig {
    limite_transferencia: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct CatalogoRespuesta {
    /// "negocio" o "principal". Los servidores viejos no lo envían.
    #[serde(default)]
    ambito: Option<String>,
    /// Negocio de Mi Cadena de la foto (0/None = tienda principal).
    #[serde(default)]
    negocio_id: Option<i64>,
    /// Nombre del negocio o de la tienda principal.
    #[serde(default)]
    negocio: Option<String>,
    #[serde(default)]
    config: Option<CatalogoConfig>,
    #[serde(default)]
    productos: Vec<CatalogoProducto>,
}

impl CatalogoRespuesta {
    /// `true` si la foto es de un negocio asignado y por lo tanto su
    /// inventario reemplaza de forma autoritativa al local.
    ///
    /// Regla: si el servidor envía `ambito`, ese valor manda
    /// (`"negocio"` = negocio; cualquier otro, `"principal"`). El respaldo por
    /// `negocio_id > 0` se usa SOLO cuando `ambito` falta, para servidores
    /// viejos que aún no lo envían.
    fn es_negocio(&self) -> bool {
        match self.ambito.as_deref() {
            Some(ambito) => ambito == "negocio",
            None => self.negocio_id.unwrap_or(0) > 0,
        }
    }
}

/// Resumen de una sincronización PC → teléfono.
#[derive(Debug, Default, Serialize)]
pub struct SincroResultado {
    pub ventas_enviadas: usize,
    pub ventas_fallidas: usize,
    /// Ámbito del catálogo aplicado: "negocio" o "principal".
    pub ambito: Option<String>,
    /// Negocio de origen de la foto (0 = tienda principal).
    pub negocio_id: Option<i64>,
    /// Nombre del negocio o de la tienda principal.
    pub negocio: Option<String>,
    pub productos_creados: usize,
    pub productos_actualizados: usize,
    pub productos_reactivados: usize,
    pub productos_desactivados: usize,
    pub stock_actualizado: usize,
    pub limite_transferencia: Option<i64>,
    pub detalles: Vec<String>,
}

const MAX_DETALLES_SYNC: usize = 60;

fn agregar_detalle(detalles: &mut Vec<String>, texto: String) {
    let texto = if texto.chars().count() > 140 {
        let recorte: String = texto.chars().take(137).collect();
        format!("{}…", recorte)
    } else {
        texto
    };
    if detalles.len() < MAX_DETALLES_SYNC {
        detalles.push(texto);
    } else if detalles.len() == MAX_DETALLES_SYNC {
        detalles.push("… (más cambios en Movimientos)".to_string());
    }
}

/// Aplica el catálogo de la computadora sobre la base local del teléfono, en
/// una transacción. La computadora es la autoridad sobre la base de productos:
/// después de sincronizar, el teléfono termina con el mismo catálogo que ella
/// (los productos que solo existían en el teléfono se desactivan, no se
/// borran, para conservar el historial de ventas local).
///
/// En ámbito `negocio` la foto del negocio es la única autoridad sobre el
/// inventario de tienda local: se desactivan los productos ausentes y el stock
/// local se reemplaza aunque el negocio no tenga filas (cantidad 0), sin
/// borrar filas ni historial. En ámbito `principal` se conserva el
/// comportamiento histórico (un catálogo vacío no vacía la base local).
fn aplicar_catalogo(
    conn: &rusqlite::Connection,
    catalogo: &CatalogoRespuesta,
    ahora: &str,
) -> Result<SincroResultado, String> {
    crate::commands::history::capturar_inicio_dia(conn)?;
    let ambito_negocio = catalogo.es_negocio();
    // Metadatos del ámbito incluso con catálogo vacío: la UI muestra de qué
    // punto es la foto aplicada. Servidores viejos = principal/0.
    let ambito = if ambito_negocio { "negocio" } else { "principal" };
    let mut res = SincroResultado {
        ambito: Some(ambito.to_string()),
        negocio_id: Some(catalogo.negocio_id.unwrap_or(0)),
        negocio: catalogo.negocio.clone(),
        ..Default::default()
    };
    if let Some(config) = &catalogo.config {
        if let Some(limite) = config.limite_transferencia {
            conn.execute(
                "INSERT OR REPLACE INTO app_config (key, value) VALUES ('transferencia_limite', ?1)",
                rusqlite::params![limite.to_string()],
            )
            .map_err(|e| e.to_string())?;
            res.limite_transferencia = Some(limite);
        }
    }

    // Ids de productos locales realmente alcanzados por el catálogo: el
    // barrido autoritativo de stock usa este conjunto (no el nombre) para no
    // dejar stock viejo en homónimos que el catálogo no procesó.
    let mut procesados: HashSet<i64> = HashSet::new();

    for producto in &catalogo.productos {
        let nombre_normalizado = capitalizar(&producto.nombre);
        if nombre_normalizado.trim().is_empty() {
            continue;
        }
        // Coincidencia igual que en la importación de ventas: por nombre sin
        // distinguir mayúsculas, priorizando primero la fila con `activo = 1`.
        let candidato: Option<(i64, i64, f64)> = conn
            .query_row(
                "SELECT id, activo, precio_unitario FROM products
                 WHERE LOWER(nombre)=LOWER(?1) ORDER BY (activo=1) DESC, id LIMIT 1",
                rusqlite::params![nombre_normalizado],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok();

        match candidato {
            None if !producto.activo => {
                // Producto eliminado en la computadora que nunca existió aquí:
                // no se crea para no inventar productos muertos.
                continue;
            }
            None => {
                let id = crear_producto_sincro(conn, producto, &nombre_normalizado, ahora)?;
                procesados.insert(id);
                res.productos_creados += 1;
                agregar_detalle(
                    &mut res.detalles,
                    format!(
                        "Producto '{}' creado desde la computadora",
                        nombre_normalizado
                    ),
                );
                if let Some(tienda) = &producto.tienda {
                    aplicar_stock_catalogo(
                        conn,
                        id,
                        &nombre_normalizado,
                        producto,
                        Some(tienda),
                        ahora,
                        ambito_negocio,
                        &mut res,
                    )?;
                } else if ambito_negocio {
                    // Defensivo: producto del catálogo del negocio sin fila de
                    // tienda; no se conserva stock local viejo.
                    aplicar_stock_catalogo(
                        conn,
                        id,
                        &nombre_normalizado,
                        producto,
                        None,
                        ahora,
                        true,
                        &mut res,
                    )?;
                }
            }
            Some((id, activo_local, costo_local)) => {
                procesados.insert(id);
                if producto.activo {
                    if activo_local == 0 {
                        conn.execute(
                            "UPDATE products SET activo = 1, updated_at = ?2 WHERE id = ?1",
                            rusqlite::params![id, ahora],
                        )
                        .map_err(|e| e.to_string())?;
                        res.productos_reactivados += 1;
                        agregar_detalle(
                            &mut res.detalles,
                            format!(
                                "Producto '{}' reactivado desde la computadora",
                                nombre_normalizado
                            ),
                        );
                    }
                    actualizar_producto_sincro(
                        conn,
                        id,
                        producto,
                        &nombre_normalizado,
                        costo_local,
                        ahora,
                    )?;
                    res.productos_actualizados += 1;
                    if let Some(tienda) = &producto.tienda {
                        aplicar_stock_catalogo(
                            conn,
                            id,
                            &nombre_normalizado,
                            producto,
                            Some(tienda),
                            ahora,
                            ambito_negocio,
                            &mut res,
                        )?;
                    } else if ambito_negocio {
                        aplicar_stock_catalogo(
                            conn,
                            id,
                            &nombre_normalizado,
                            producto,
                            None,
                            ahora,
                            true,
                            &mut res,
                        )?;
                    }
                } else {
                    // El gerente eliminó el producto en la computadora: se
                    // desactiva aquí (no se borra, para conservar el historial).
                    if activo_local != 0 {
                        conn.execute(
                            "UPDATE products SET activo = 0, updated_at = ?2 WHERE id = ?1",
                            rusqlite::params![id, ahora],
                        )
                        .map_err(|e| e.to_string())?;
                        conn.execute(
                            "INSERT INTO movements (tipo, descripcion, product_id, created_at)
                             VALUES ('delete', ?1, ?2, ?3)",
                            rusqlite::params![
                                format!(
                                    "Producto '{}' desactivado desde la computadora (sincronización WiFi)",
                                    nombre_normalizado
                                ),
                                id, ahora
                            ],
                        )
                        .map_err(|e| e.to_string())?;
                        res.productos_desactivados += 1;
                        agregar_detalle(
                            &mut res.detalles,
                            format!(
                                "Producto '{}' desactivado (eliminado en la computadora)",
                                nombre_normalizado
                            ),
                        );
                    }
                    // En ámbito negocio la respuesta puede incluir productos
                    // inactivos con fila de inventario del punto: su stock
                    // también se alinea con el del negocio.
                    if ambito_negocio {
                        aplicar_stock_catalogo(
                            conn,
                            id,
                            &nombre_normalizado,
                            producto,
                            producto.tienda.as_ref(),
                            ahora,
                            true,
                            &mut res,
                        )?;
                    }
                }
            }
        }
    }

    // La computadora manda su catálogo completo: los productos que aquí sí
    // estaban activos y no aparecen en el catálogo (ni siquiera como
    // eliminados) se desactivan, igual que si el gerente los hubiera borrado
    // en la computadora. No se borran para conservar ventas/movimientos.
    // La coincidencia usa la misma regla LOWER() del nucleo para no desactivar
    // por accidente un producto que sí aparece bajo otra capitalización.
    // En ámbito negocio esto corre incluso con el catálogo vacío: la foto del
    // punto es autoritativa y no debe quedar nada activo que no esté en ella.
    if ambito_negocio || !catalogo.productos.is_empty() {
        // La tabla es TEMP y puede haber quedado de una corrida fallida.
        let _ = conn.execute("DROP TABLE IF EXISTS vb_catalogo_nombres", []);
        conn.execute(
            "CREATE TEMP TABLE vb_catalogo_nombres (nombre TEXT PRIMARY KEY)",
            [],
        )
        .map_err(|e| e.to_string())?;
        {
            let mut insertar = conn
                .prepare("INSERT OR IGNORE INTO vb_catalogo_nombres (nombre) VALUES (?1)")
                .map_err(|e| e.to_string())?;
            for producto in &catalogo.productos {
                let nombre_normalizado = capitalizar(&producto.nombre);
                if nombre_normalizado.trim().is_empty() {
                    continue;
                }
                insertar
                    .execute(rusqlite::params![nombre_normalizado])
                    .map_err(|e| e.to_string())?;
            }
        }

        let locales_a_desactivar: Vec<(i64, String, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT p.id, p.nombre, COALESCE(p.unidad_medida, 'Unidades')
                     FROM products p
                     WHERE p.activo = 1
                       AND NOT EXISTS (
                           SELECT 1 FROM vb_catalogo_nombres c
                           WHERE LOWER(p.nombre) = LOWER(c.nombre)
                       )
                     ORDER BY p.id",
                )
                .map_err(|e| e.to_string())?;
            let filas = stmt
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
                .map_err(|e| e.to_string())?;
            filas.filter_map(|r| r.ok()).collect()
        };

        let _ = conn.execute("DROP TABLE IF EXISTS vb_catalogo_nombres", []);

        for (id, nombre, _unidad) in locales_a_desactivar {
            conn.execute(
                "UPDATE products SET activo = 0, updated_at = ?2 WHERE id = ?1",
                rusqlite::params![id, ahora],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, created_at)
                 VALUES ('delete', ?1, ?2, ?3)",
                rusqlite::params![
                    format!(
                        "Producto '{}' desactivado por sincronización WiFi (solo existía en este dispositivo, no en la computadora)",
                        nombre
                    ),
                    id, ahora
                ],
            )
            .map_err(|e| e.to_string())?;
            res.productos_desactivados += 1;
            agregar_detalle(
                &mut res.detalles,
                format!(
                    "Producto '{}' desactivado (no pertenece a la base de la computadora)",
                    nombre
                ),
            );
        }
    }

    // En ámbito negocio el stock de tienda local debe reflejar exactamente el
    // del punto. Se excluye por product_id REALMENTE procesado (no por
    // nombre): dos productos locales homónimos comparten nombre normalizado,
    // pero solo uno es alcanzado por el catálogo, y el otro no debe conservar
    // stock viejo. La fila se conserva y el cambio queda auditado.
    if ambito_negocio {
        let filas_a_vaciar: Vec<(i64, i64, String, f64, String)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT si.id, si.product_id, p.nombre, si.cantidad,
                            COALESCE(si.unidad_medida, 'Unidades')
                     FROM store_inventory si
                     JOIN products p ON p.id = si.product_id
                     WHERE si.cantidad != 0
                     ORDER BY si.id",
                )
                .map_err(|e| e.to_string())?;
            let filas = stmt
                .query_map([], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })
                .map_err(|e| e.to_string())?;
            filas
                .filter_map(|r| r.ok())
                .filter(|(_, product_id, _, _, _)| !procesados.contains(product_id))
                .collect()
        };

        for (si_id, product_id, nombre, cantidad_antes, unidad) in filas_a_vaciar {
            conn.execute(
                "UPDATE store_inventory SET cantidad = 0, updated_at = ?2 WHERE id = ?1",
                rusqlite::params![si_id, ahora],
            )
            .map_err(|e| e.to_string())?;
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                 VALUES ('stock_adjust', ?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![
                    format!(
                        "Sincronización WiFi: stock de '{}' ajustado {} → 0 (no está en el catálogo del negocio)",
                        nombre, cantidad_antes
                    ),
                    product_id,
                    -cantidad_antes,
                    unidad,
                    ahora
                ],
            )
            .map_err(|e| e.to_string())?;
            res.stock_actualizado += 1;
        }
    }

    Ok(res)
}

/// Crea localmente un producto que existe en la computadora pero no aquí.
fn crear_producto_sincro(
    conn: &rusqlite::Connection,
    producto: &CatalogoProducto,
    nombre_normalizado: &str,
    ahora: &str,
) -> Result<i64, String> {
    let unidad = producto
        .unidad_medida
        .trim()
        .is_empty()
        .then(|| "Unidades".to_string())
        .unwrap_or_else(|| producto.unidad_medida.trim().to_string());
    let costo = r2(producto.precio_costo.max(0.0));
    conn.execute(
        "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, activo, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, 1, ?7, ?7)",
        rusqlite::params![
            nombre_normalizado,
            producto.descripcion,
            producto.categoria,
            costo,
            unidad,
            r2(producto.stock_minimo.max(0.0)),
            ahora
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();

    crate::commands::pricing::registrar_observacion_costo(conn, id, costo, 1.0, ahora)?;
    conn.execute(
        "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
         VALUES ('create', ?1, ?2, 0, ?3, ?4)",
        rusqlite::params![
            format!(
                "Producto '{}' creado por sincronización WiFi desde la computadora",
                nombre_normalizado
            ),
            id,
            unidad,
            ahora
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(id)
}

/// Actualiza los datos de un producto que existe en ambos equipos.
fn actualizar_producto_sincro(
    conn: &rusqlite::Connection,
    id: i64,
    producto: &CatalogoProducto,
    nombre_normalizado: &str,
    costo_local: f64,
    ahora: &str,
) -> Result<(), String> {
    let unidad = producto
        .unidad_medida
        .trim()
        .is_empty()
        .then(|| "Unidades".to_string())
        .unwrap_or_else(|| producto.unidad_medida.trim().to_string());

    // El nombre también se alinea (la computadora manda la escritura oficial).
    conn.execute(
        "UPDATE products SET nombre=?1, descripcion=?2, categoria=?3, unidad_medida=?4, stock_minimo=?5, updated_at=?6 WHERE id=?7",
        rusqlite::params![
            nombre_normalizado,
            producto.descripcion,
            producto.categoria,
            unidad,
            r2(producto.stock_minimo.max(0.0)),
            ahora,
            id
        ],
    )
    .map_err(|e| e.to_string())?;

    // Costo: solo si cambió, queda vigente el de la computadora y se observa
    // en el historial (igual que una edición manual) para futuras ponderaciones.
    let costo_nuevo = r2(producto.precio_costo.max(0.0));
    if costo_nuevo > 0.0 && (costo_nuevo - costo_local).abs() > f64::EPSILON {
        conn.execute(
            "UPDATE products SET precio_unitario=?2, updated_at=?3 WHERE id=?1",
            rusqlite::params![id, costo_nuevo, ahora],
        )
        .map_err(|e| e.to_string())?;
        crate::commands::pricing::registrar_observacion_costo(conn, id, costo_nuevo, 1.0, ahora)?;
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at)
             VALUES ('edit', ?1, ?2, ?3)",
            rusqlite::params![
                format!(
                    "Costo de '{}' actualizado por sincronización WiFi: ${:.2} → ${:.2}",
                    nombre_normalizado, costo_local, costo_nuevo
                ),
                id,
                ahora
            ],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Alinea la fila de tienda de un producto con la fotografía de la computadora.
///
/// Modo principal (`autoritativo = false`): solo aplica cuando la computadora
/// tiene fila de tienda para el producto; si no, se respeta el stock local (la
/// computadora no maneja ese producto en tienda y no es autoridad sobre él).
///
/// Modo autoritativo (ámbito negocio): la foto del negocio manda. La fila se
/// ajusta siempre (aunque la cantidad quede en 0, conservándola), se crea
/// aunque la cantidad sea 0, y si el producto viene sin fila de tienda
/// (`tienda: None`) su stock local queda en 0. El precio de venta cae al costo
/// y luego a 0 cuando el negocio no trae precio confiable.
#[allow(clippy::too_many_arguments)]
fn aplicar_stock_catalogo(
    conn: &rusqlite::Connection,
    product_id: i64,
    nombre_normalizado: &str,
    producto: &CatalogoProducto,
    tienda: Option<&CatalogoTienda>,
    ahora: &str,
    autoritativo: bool,
    res: &mut SincroResultado,
) -> Result<(), String> {
    let costo = r2(producto.precio_costo.max(0.0));

    let existente: Option<(i64, f64, f64, f64)> = conn
        .query_row(
            "SELECT id, cantidad, COALESCE(precio_venta, 0), COALESCE(stock_minimo, 0)
             FROM store_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .ok();

    let Some(tienda) = tienda else {
        if !autoritativo {
            return Ok(());
        }
        // Defensivo: producto del catálogo del negocio sin fila de tienda.
        // No se conserva stock local viejo: queda en 0.
        if let Some((si_id, cantidad_antes, _precio_antes, _minimo_antes)) = existente {
            if cantidad_antes.abs() > f64::EPSILON {
                conn.execute(
                    "UPDATE store_inventory SET cantidad=0, updated_at=?2 WHERE id=?1",
                    rusqlite::params![si_id, ahora],
                )
                .map_err(|e| e.to_string())?;
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('stock_adjust', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        format!(
                            "Sincronización WiFi: stock de '{}' ajustado {} → 0 (sin fila de tienda en el negocio)",
                            nombre_normalizado, cantidad_antes
                        ),
                        product_id,
                        -cantidad_antes,
                        producto.unidad_medida,
                        ahora
                    ],
                )
                .map_err(|e| e.to_string())?;
                res.stock_actualizado += 1;
            }
        }
        return Ok(());
    };

    let cantidad = r2(tienda.cantidad.max(0.0));
    let stock_minimo = r2(tienda.stock_minimo.max(0.0));
    let precio_venta = if tienda.precio_venta > 0.0 {
        r2(tienda.precio_venta)
    } else if costo > 0.0 {
        costo
    } else if autoritativo {
        0.0 // el negocio es la autoridad: precio 0 también se aplica
    } else {
        return Ok(()); // sin precio ni costo confiables: nada que aplicar
    };

    match existente {
        Some((si_id, cantidad_antes, precio_antes, minimo_antes)) => {
            let delta = r2(cantidad - cantidad_antes);
            let precio_cambio = (precio_venta - precio_antes).abs() > f64::EPSILON;
            let cambio = delta.abs() > f64::EPSILON
                || precio_cambio
                || (stock_minimo - minimo_antes).abs() > f64::EPSILON;
            if !cambio {
                return Ok(());
            }
            // La fila se conserva aunque la cantidad quede en 0, igual que
            // tras una venta: no se pierden precio de venta ni stock mínimo.
            conn.execute(
                "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, stock_minimo=?3, updated_at=?4 WHERE id=?5",
                rusqlite::params![cantidad, precio_venta, stock_minimo, ahora, si_id],
            )
            .map_err(|e| e.to_string())?;
            if delta.abs() > f64::EPSILON || precio_cambio {
                let mut desc = format!(
                    "Sincronización WiFi: stock de '{}' ajustado {} → {} ({:+} {})",
                    nombre_normalizado, cantidad_antes, cantidad, delta, producto.unidad_medida
                );
                if precio_cambio {
                    desc.push_str(&format!(
                        " | P.Venta: ${:.2} → ${:.2}",
                        precio_antes, precio_venta
                    ));
                }
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('stock_adjust', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![desc, product_id, delta, producto.unidad_medida, ahora],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        None => {
            if cantidad <= 0.0 && !autoritativo {
                return Ok(()); // sin fila local ni stock en la computadora
            }
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
                rusqlite::params![
                    product_id, cantidad, stock_minimo, precio_venta,
                    producto.unidad_medida, ahora
                ],
            )
            .map_err(|e| e.to_string())?;
            if cantidad.abs() > f64::EPSILON {
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('stock_adjust', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        format!(
                            "Sincronización WiFi: entró {} {} de '{}' desde la computadora",
                            cantidad, producto.unidad_medida, nombre_normalizado
                        ),
                        product_id, cantidad, producto.unidad_medida, ahora
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    res.stock_actualizado += 1;
    Ok(())
}

/// Sincroniza el teléfono con la computadora:
/// 1. Empuja las ventas pendientes (la computadora descuenta ese stock).
/// 2. Descarga `/api/catalogo` con toda la foto del inventario/config.
/// 3. Aplica los cambios en una transacción: crea, actualiza, ajusta stock y
///    desactiva productos desconocidos (eliminados por el gerente o que solo
///    existían en el teléfono).
/// Reutilizado por el comando manual y por el envío automático. Cuando la
/// sincronización cambia el inventario local, emite `lan-catalogo-aplicado`
/// para que las secciones abiertas se refresquen al instante.
fn sincronizar_catalogo_interno(
    db: &Database,
    destino: &ServidorDestino,
    app: Option<&AppHandle>,
) -> Result<SincroResultado, String> {
    validar_destino(destino)?;

    // 1) Primero van las ventas pendientes: así la computadora ya descuntó de
    //    su stock lo vendido en el teléfono y el catálogo que baja no puede
    //    "revivir" mercancía ya vendida.
    let envio = enviar_ventas_interno(db, destino)
        .map_err(|e| format!("No se pudo sincronizar (falló el envío de ventas): {}", e))?;

    // 2) Descarga del catálogo de la computadora.
    let url = url_destino(destino, "/api/catalogo")?;
    let extras = encabezados_dispositivo(db);
    let respuesta = http_post_json(&url, destino.pin.trim(), &json!({}), &extras)?;
    // `http_post_json` ya convierte un 200 con ok:false en error, pero un
    // catálogo puede llegar con ok:false y código (bloqueo, cupo): se informa
    // el código/mensaje del servidor y no se aplica nada.
    if respuesta.get("ok").and_then(|o| o.as_bool()) != Some(true) {
        let codigo = respuesta.get("codigo").and_then(|c| c.as_str());
        let error = respuesta.get("error").and_then(|e| e.as_str());
        return Err(match (codigo, error) {
            (Some(c), Some(m)) => format!("El servidor respondió [{}]: {}", c, m),
            (Some(c), None) => format!("El servidor respondió [{}]", c),
            (None, Some(m)) => format!("El servidor respondió: {}", m),
            (None, None) => "La computadora no respondió con su catálogo".to_string(),
        });
    }
    let catalogo: CatalogoRespuesta = serde_json::from_value(respuesta)
        .map_err(|e| format!("Catálogo recibido inválido: {}", e))?;

    // 3) Aplicación local en una sola transacción.
    let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut res = db.with_transaction(|conn| aplicar_catalogo(conn, &catalogo, &ahora))?;

    res.ventas_enviadas = envio.enviadas;
    res.ventas_fallidas = envio.fallidas;

    let mut detalles: Vec<String> = Vec::new();
    if envio.enviadas + envio.fallidas + envio.ya_importadas > 0 {
        agregar_detalle(
            &mut detalles,
            format!(
                "Ventas: {} nueva(s) enviada(s), {} con error, {} ya estaban en la computadora",
                envio.enviadas, envio.fallidas, envio.ya_importadas
            ),
        );
    }
    // Los errores del envío (si los hubo) viajan en los detalles del envío.
    for det in envio.detalles.iter().filter(|d| d.contains("falló")) {
        agregar_detalle(&mut detalles, det.clone());
    }
    if let Some(limite) = res.limite_transferencia {
        agregar_detalle(
            &mut detalles,
            format!("Límite de transferencia actualizado: {}", limite),
        );
    }
    if res.ventas_fallidas > 0 {
        agregar_detalle(
            &mut detalles,
            format!(
                "Atención: {} venta(s) no pudieron importarse; el stock de la computadora se ajustará cuando se reenvíen",
                res.ventas_fallidas
            ),
        );
    }
    detalles.append(&mut res.detalles);
    res.detalles = detalles;

    if let Some(ap) = app {
        let cambio_productos = res.productos_creados
            + res.productos_actualizados
            + res.productos_reactivados
            + res.productos_desactivados;
        if cambio_productos > 0 || res.stock_actualizado > 0 {
            emitir(
                ap,
                "lan-catalogo-aplicado",
                json!({
                    "ambito": res.ambito.as_deref(),
                    "negocio_id": res.negocio_id,
                    "negocio": res.negocio.as_deref(),
                    "productos_creados": res.productos_creados,
                    "productos_actualizados": res.productos_actualizados,
                    "productos_reactivados": res.productos_reactivados,
                    "productos_desactivados": res.productos_desactivados,
                    "stock_actualizado": res.stock_actualizado,
                }),
            );
        }
    }

    Ok(res)
}

#[tauri::command(async)]
pub fn lan_sincronizar_catalogo(
    app: AppHandle,
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<SincroResultado, String> {
    db.licencia.validar()?;
    sincronizar_catalogo_interno(&db, &destino, Some(&app))
}

// ---------------------------------------------------------------------------
// Descubrimiento de la computadora (emisor): sondea la red WiFi buscando el
// servidor de transferencia; devuelve la lista de equipos que respondieron.
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone)]
pub struct ServidorDescubierto {
    pub ip: String,
    pub puerto: u16,
    pub pin: String,
    pub negocio: String,
}

/// Convierte una respuesta UDP de descubrimiento en un servidor utilizable.
/// Descarta puertos fuera de rango (sin truncar a `u16`), IP/PIN inválidos y
/// avisos que no sean `ok: true`.
fn interpretar_aviso_descubrimiento(ip: IpAddr, aviso: &Value) -> Option<ServidorDescubierto> {
    if aviso.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return None;
    }
    let puerto_u64 = aviso.get("puerto").and_then(|p| p.as_u64())?;
    let puerto = u16::try_from(puerto_u64).ok()?;
    let pin = aviso
        .get("pin")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let ip = ip.to_string();
    validar_destino(&ServidorDestino {
        ip: ip.clone(),
        puerto,
        pin: pin.clone(),
    })
    .ok()?;
    let negocio = aviso
        .get("negocio")
        .and_then(|v| v.as_str())
        .unwrap_or("VentaBox")
        .to_string();
    Some(ServidorDescubierto {
        ip,
        puerto,
        pin,
        negocio,
    })
}

fn descubrir_servidores(duracion_ms: u64) -> Vec<ServidorDescubierto> {
    let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
        return Vec::new();
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(400)));
    for dir in [
        format!("255.255.255.255:{}", PUERTO_DISCOVERY),
        format!("127.0.0.1:{}", PUERTO_DISCOVERY),
    ] {
        let _ = socket.send_to(SONDA_DISCOVERY, dir.as_str());
    }

    let mut encontrados: Vec<ServidorDescubierto> = Vec::new();
    let mut buf = [0u8; 1024];
    let inicio = Instant::now();
    while inicio.elapsed() < Duration::from_millis(duracion_ms.max(300)) {
        match socket.recv_from(&mut buf) {
            Ok((n, src)) => {
                let Ok(aviso) = serde_json::from_slice::<Value>(&buf[..n]) else {
                    continue;
                };
                let Some(servidor) = interpretar_aviso_descubrimiento(src.ip(), &aviso) else {
                    continue;
                };
                if encontrados
                    .iter()
                    .any(|s| s.ip == servidor.ip && s.puerto == servidor.puerto)
                {
                    continue;
                }
                encontrados.push(servidor);
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => break,
        }
    }
    encontrados
}

#[tauri::command(async)]
pub fn lan_descubrir_servidor(
    db: State<Database>,
    duracion_ms: Option<u64>,
) -> Result<Vec<ServidorDescubierto>, String> {
    db.licencia.validar()?;
    Ok(descubrir_servidores(duracion_ms.unwrap_or(1500)))
}

// ---------------------------------------------------------------------------
// Configuración del envío automático
// ---------------------------------------------------------------------------

/// Ajustes de la actualización automática: al detectar la conexión con la
/// computadora (o cada periodo fijo) se empuja la cola y se baja el catálogo.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AutoEnvioConfig {
    pub activo: bool,
    /// Minutos entre actualizaciones automáticas (1–1440).
    pub intervalo: u64,
}

fn leer_auto(conn: &rusqlite::Connection) -> AutoEnvioConfig {
    let activo: Option<String> = conn
        .query_row(
            "SELECT value FROM app_config WHERE key='lan_auto'",
            [],
            |row| row.get(0),
        )
        .ok();
    let intervalo: Option<String> = conn
        .query_row(
            "SELECT value FROM app_config WHERE key='lan_auto_intervalo'",
            [],
            |row| row.get(0),
        )
        .ok();
    AutoEnvioConfig {
        activo: activo.map(|v| v == "true").unwrap_or(false),
        intervalo: intervalo
            .and_then(|v| v.parse().ok())
            .unwrap_or(5)
            .clamp(1, 1440),
    }
}

#[tauri::command]
pub fn lan_obtener_auto(db: State<Database>) -> Result<AutoEnvioConfig, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(leer_auto(&conn))
}

#[tauri::command]
pub fn lan_guardar_auto(db: State<Database>, config: AutoEnvioConfig) -> Result<(), String> {
    db.licencia.validar()?;
    if !(1..=1440).contains(&config.intervalo) {
        return Err("El intervalo debe estar entre 1 y 1440 minutos".to_string());
    }
    db.with_transaction(|conn| {
        conn.execute(
            "INSERT OR REPLACE INTO app_config (key, value) VALUES ('lan_auto', ?1)",
            rusqlite::params![if config.activo { "true" } else { "false" }],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO app_config (key, value) VALUES ('lan_auto_intervalo', ?1)",
            rusqlite::params![config.intervalo.to_string()],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })
}

// ---------------------------------------------------------------------------
// Envío automático (motor en segundo plano)
// ---------------------------------------------------------------------------
//
// Cada 30 segundos revisa:
//   1. Si la actualización automática está activada (app_config).
//   2. La respuesta del servidor guardado (ping); si no hay ninguno guardado,
//      sondea la red por UDP para encontrarlo y lo guarda al encontrarlo.
//   3. Sincroniza cuando acaba de (re)conectar (ventas + catálogo) o cuando
//      toca el intervalo y hay ventas pendientes.
//

fn contar_pendientes(db: &Database) -> usize {
    let Ok(conn) = db.conn.lock() else {
        return 0;
    };
    conn.query_row(
        "SELECT COUNT(*) FROM sales WHERE COALESCE(subida_lan, 1) = 0",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n.max(0) as usize)
    .unwrap_or(0)
}

pub fn spawn_auto_envio(app: AppHandle) {
    std::thread::spawn(move || bucle_auto_envio(app));
}

pub fn bucle_auto_envio(app: AppHandle) {
    let mut conectado: Option<bool> = None;
    let mut ultimo_envio: Option<Instant> = None;

    loop {
        std::thread::sleep(Duration::from_secs(30));

        // Gate de licencia en cada ciclo, antes de cualquier red o
        // sincronización automática.
        {
            let db = app.state::<Database>();
            if db.licencia.validar().is_err() {
                continue;
            }
        }

        // Config + destino guardado, bloqueando la BD el mínimo tiempo.
        let (cfg, destino_guardado) = {
            let db = app.state::<Database>();
            let Ok(conn) = db.conn.lock() else { continue };
            (leer_auto(&conn), leer_destino_guardado(&conn))
        };

        if !cfg.activo {
            if conectado.is_some() {
                conectado = None;
                emitir(
                    &app,
                    "lan-conexion-cambiada",
                    json!({ "conectado": false, "motivo": "auto_desactivado" }),
                );
            }
            continue;
        }

        let destino = match destino_guardado {
            Some(d) if validar_destino(&d).is_ok() => d,
            _ => {
                // Sin destino guardado: sondea la red al momento de conexión.
                let servidores = descubrir_servidores(1500);
                if servidores.is_empty() {
                    if conectado != Some(false) {
                        conectado = Some(false);
                        emitir(
                            &app,
                            "lan-conexion-cambiada",
                            json!({ "conectado": false, "motivo": "sin_servidor" }),
                        );
                    }
                    continue;
                }
                // El descubrimiento automático solo usa el servidor para este
                // ciclo: NO se autoguarda el destino ni se emite un evento que
                // afirme que quedó guardado (guardarlo es decisión explícita
                // del usuario desde la UI).
                let aviso = &servidores[0];
                ServidorDestino {
                    ip: aviso.ip.clone(),
                    puerto: aviso.puerto,
                    pin: aviso.pin.clone(),
                }
            }
        };

        // No hablarse a sí mismo: si el destino apunta a una IP de este mismo
        // equipo, el envío manual sigue siendo posible pero el automático se
        // salta este ciclo.
        if ips_locales().into_iter().any(|ip| ip == destino.ip.trim()) {
            continue;
        }

        // Ping para vigilar si la computadora sigue conectada.
        let db = app.state::<Database>();
        let extras = encabezados_dispositivo(&db);
        let resultado_ping = ping_destino(&destino, &extras);

        match resultado_ping {
            Ok(_) => {
                let periodo = Duration::from_secs(cfg.intervalo.clamp(1, 1440).saturating_mul(60));
                let por_conexion = conectado != Some(true);
                let toca_periodo = !por_conexion
                    && ultimo_envio
                        .map(|u| u.elapsed() >= periodo)
                        .unwrap_or(false);
                if por_conexion {
                    conectado = Some(true);
                }
                if por_conexion || toca_periodo {
                    let motivo = if por_conexion { "conexion" } else { "periodo" };
                    if contar_pendientes(&db) == 0 && !por_conexion {
                        // Nada por mandar: no bajar el catálogo en cada tick
                        // para no gastar datos/batería de más.
                        ultimo_envio.get_or_insert(Instant::now());
                        continue;
                    }
                    match sincronizar_catalogo_interno(&db, &destino, Some(&app)) {
                        Ok(res) => {
                            ultimo_envio = Some(Instant::now());
                            emitir(
                                &app,
                                "lan-envio-auto",
                                json!({
                                    "motivo": motivo,
                                    "enviadas": res.ventas_enviadas,
                                    "fallidas": res.ventas_fallidas,
                                    "ya_importadas": 0,
                                    "productos_actualizados": res.productos_creados + res.productos_actualizados + res.productos_reactivados + res.productos_desactivados,
                                    "stock_actualizado": res.stock_actualizado,
                                    "detalles": res.detalles,
                                }),
                            );
                        }
                        Err(e) => {
                            emitir(
                                &app,
                                "lan-envio-auto",
                                json!({ "motivo": motivo, "error": e }),
                            );
                        }
                    }
                }
            }
            Err(e) => {
                if conectado != Some(false) {
                    conectado = Some(false);
                    emitir(
                        &app,
                        "lan-conexion-cambiada",
                        json!({
                            "conectado": false,
                            "destino": { "ip": destino.ip.trim(), "puerto": destino.puerto },
                            "error": e,
                            "motivo": "desconectado",
                        }),
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Fase 3: estado y ops (AÑADIDO del mini app; no existe en el lan.rs original)
// ---------------------------------------------------------------------------

/// Resultado por operación devuelto por `POST /api/ops`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultadoOp {
    pub op_id: String,
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub codigo: Option<String>,
    #[serde(default)]
    pub referencia: Option<String>,
}

/// Resumen del envío de la cola de operaciones.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EnvioOpsResultado {
    pub enviadas: usize,
    pub fallidas: usize,
    pub pendientes: usize,
}

fn nombre_negocio_local(db: &Database) -> String {
    let Ok(conn) = db.conn.lock() else {
        return "VentaBox".to_string();
    };
    conn.query_row(
        "SELECT value FROM app_config WHERE key='business_name'",
        [],
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "VentaBox".to_string())
}

/// Descarga la foto del estado de la PC (`/api/estado`) y la aplica al espejo
/// local (`config`, `caja`, `creditos`, `ventas_hoy`) y a la tabla `clientes`.
#[tauri::command(async)]
pub fn lan_sincronizar_estado(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<sync_ops::ResumenEspejo, String> {
    db.licencia.validar()?;
    let url = url_destino(&destino, "/api/estado")?;
    let extras = encabezados_dispositivo(&db);
    let respuesta = http_post_json(&url, destino.pin.trim(), &json!({}), &extras)?;
    sync_ops::aplicar_estado_valor(&db, &respuesta)
}

/// Marca en la cola local el resultado que devolvió la PC para cada op, en
/// una transacción. Solo cuenta las filas que realmente se actualizaron
/// (estado pendiente/error); resultados de ops ya enviadas o inexistentes se
/// ignoran.
fn aplicar_resultados_ops(
    db: &Database,
    resultados: &[Value],
) -> Result<(usize, usize), String> {
    let cuando = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let mut enviadas = 0usize;
        let mut fallidas = 0usize;
        for resultado in resultados {
            let Some(op_id) = resultado.get("op_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let ok = resultado
                .get("ok")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let filas = if ok {
                sync_ops::marcar_resultado(conn, op_id, true, None, &cuando)
                    .map_err(|e| e.to_string())?
            } else {
                let error = resultado
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("desconocido");
                let mensaje = match resultado.get("codigo").and_then(|c| c.as_str()) {
                    Some(codigo) => format!("[{}]: {}", codigo, error),
                    None => error.to_string(),
                };
                sync_ops::marcar_resultado(conn, op_id, false, Some(&mensaje), &cuando)
                    .map_err(|e| e.to_string())?
            };
            if filas > 0 {
                if ok {
                    enviadas += 1;
                } else {
                    fallidas += 1;
                }
            }
        }
        Ok((enviadas, fallidas))
    })
}

/// Serializa un envío de ops a la vez: evita que dos invocaciones concurrentes
/// manden el mismo lote y apliquen resultados dos veces.
static ENVIO_OPS_EN_CURSO: AtomicBool = AtomicBool::new(false);

struct GuardEnvioOps;

impl GuardEnvioOps {
    fn tomar() -> Result<Self, String> {
        ENVIO_OPS_EN_CURSO
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| GuardEnvioOps)
            .map_err(|_| "Ya hay un envío de operaciones en curso".to_string())
    }
}

impl Drop for GuardEnvioOps {
    fn drop(&mut self) {
        ENVIO_OPS_EN_CURSO.store(false, Ordering::Release);
    }
}

/// Serializa el envío de ventas pendientes a la vez: evita que dos
/// invocaciones concurrentes manden el mismo lote y apliquen los resultados
/// dos veces.
static ENVIO_VENTAS_EN_CURSO: AtomicBool = AtomicBool::new(false);

struct GuardEnvioVentas;

impl GuardEnvioVentas {
    fn tomar() -> Result<Self, String> {
        ENVIO_VENTAS_EN_CURSO
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| GuardEnvioVentas)
            .map_err(|_| "Ya hay un envío de ventas en curso".to_string())
    }
}

impl Drop for GuardEnvioVentas {
    fn drop(&mut self) {
        ENVIO_VENTAS_EN_CURSO.store(false, Ordering::Release);
    }
}

/// Envía la cola de operaciones pendientes/fallidas a la PC (`/api/ops`).
#[tauri::command(async)]
pub fn lan_enviar_ops(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<EnvioOpsResultado, String> {
    db.licencia.validar()?;
    validar_destino(&destino)?;
    let _guard = GuardEnvioOps::tomar()?;
    let ops = sync_ops::listar_ops_para_envio(&db, sync_ops::MAX_OPS_POR_ENVIO)?;
    if ops.is_empty() {
        return Ok(EnvioOpsResultado::default());
    }

    let mut lote: Vec<Value> = Vec::with_capacity(ops.len());
    let mut lote_ids: HashSet<String> = HashSet::new();
    let mut corruptas: Vec<(String, String)> = Vec::new();
    for op in &ops {
        match serde_json::from_str::<Value>(&op.datos) {
            Ok(datos) if datos.is_object() => {
                lote_ids.insert(op.op_id.clone());
                lote.push(json!({
                    "op_id": op.op_id,
                    "tipo": op.tipo,
                    "fecha": op.created_at,
                    "datos": datos,
                }))
            }
            Ok(_) => corruptas.push((
                op.op_id.clone(),
                "Los datos de la operación no son un objeto JSON".to_string(),
            )),
            Err(e) => corruptas.push((
                op.op_id.clone(),
                format!("Datos JSON inválidos: {}", e),
            )),
        }
    }

    // Una fila con `datos` corrupto se marca como error y no bloquea al resto
    // del lote.
    let mut fallidas_corruptas = 0usize;
    if !corruptas.is_empty() {
        let cuando = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        fallidas_corruptas = db.with_transaction(|conn| {
            let mut n = 0usize;
            for (op_id, mensaje) in &corruptas {
                let filas = sync_ops::marcar_resultado(conn, op_id, false, Some(mensaje), &cuando)
                    .map_err(|e| e.to_string())?;
                if filas > 0 {
                    n += 1;
                }
            }
            Ok(n)
        })?;
    }

    if lote.is_empty() {
        let pendientes = {
            let conn = db.conn.lock().map_err(|e| e.to_string())?;
            sync_ops::contar_pendientes(&conn).map_err(|e| e.to_string())?
        };
        return Ok(EnvioOpsResultado {
            enviadas: 0,
            fallidas: fallidas_corruptas,
            pendientes: pendientes.max(0) as usize,
        });
    }

    let dispositivo_local = dispositivo_id(&db)?;
    let negocio = nombre_negocio_local(&db);
    let extras = vec![
        ("X-Vb-Device", dispositivo_local.clone()),
        ("X-Vb-Nombre", negocio.clone()),
    ];
    let payload = json!({
        "dispositivo": negocio,
        "dispositivo_id": dispositivo_local,
        "ops": lote,
    });
    let url = url_destino(&destino, "/api/ops")?;
    let respuesta = http_post_json(&url, destino.pin.trim(), &payload, &extras)?;
    let resultados = respuesta
        .get("resultados")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "El servidor no devolvió los resultados de las operaciones".to_string())?;
    validar_resultados_ops(resultados, &lote_ids)?;
    let (enviadas, fallidas) = aplicar_resultados_ops(&db, resultados)?;
    let pendientes = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        sync_ops::contar_pendientes(&conn).map_err(|e| e.to_string())?
    };
    Ok(EnvioOpsResultado {
        enviadas,
        fallidas: fallidas + fallidas_corruptas,
        pendientes: pendientes.max(0) as usize,
    })
}

/// Envía UNA operación de caja en vivo (apertura/cierre), sin encolarla.
///
/// `op_id` es opcional (en JS: `opId`): si el cliente lo envía se reutiliza
/// tal cual (para reintentos idempotentes); si falta se genera uno nuevo. El
/// `ResultadoOp` devuelto siempre lleva el `op_id` efectivamente usado.
#[tauri::command(async)]
pub fn lan_operar_caja(
    db: State<Database>,
    destino: ServidorDestino,
    tipo: String,
    datos: String,
    op_id: Option<String>,
) -> Result<ResultadoOp, String> {
    db.licencia.validar()?;
    validar_destino(&destino)?;
    if !matches!(tipo.as_str(), "caja_apertura" | "caja_cierre") {
        return Err("Tipo de operación no permitido en vivo".to_string());
    }
    let datos_valor: Value = serde_json::from_str(&datos)
        .map_err(|_| "Los datos deben ser un objeto JSON válido".to_string())?;
    if !datos_valor.is_object() {
        return Err("Los datos deben ser un objeto JSON".to_string());
    }
    let op_id = resolver_op_id(op_id)?;
    let dispositivo_local = dispositivo_id(&db)?;
    let negocio = nombre_negocio_local(&db);
    let extras = vec![
        ("X-Vb-Device", dispositivo_local.clone()),
        ("X-Vb-Nombre", negocio.clone()),
    ];
    let payload = json!({
        "dispositivo": negocio,
        "dispositivo_id": dispositivo_local,
        "ops": [{
            "op_id": op_id.clone(),
            "tipo": tipo,
            "fecha": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            "datos": datos_valor,
        }],
    });
    let url = url_destino(&destino, "/api/ops")?;
    let respuesta = http_post_json(&url, destino.pin.trim(), &payload, &extras)?;
    let resultados = respuesta
        .get("resultados")
        .and_then(|r| r.as_array())
        .ok_or_else(|| "El servidor no devolvió los resultados de la operación".to_string())?;
    let resultado = resultados
        .iter()
        .find(|r| r.get("op_id").and_then(|v| v.as_str()) == Some(op_id.as_str()))
        .cloned()
        .ok_or_else(|| "El servidor no devolvió el resultado de la operación".to_string())?;
    let mut resultado: ResultadoOp = serde_json::from_value(resultado)
        .map_err(|e| format!("Resultado inválido del servidor: {}", e))?;
    resultado.op_id = op_id;
    if !resultado.ok {
        let mensaje = match (&resultado.codigo, &resultado.error) {
            (Some(codigo), Some(error)) => format!("El servidor respondió [{}]: {}", codigo, error),
            (Some(codigo), None) => format!("El servidor respondió [{}]", codigo),
            (None, Some(error)) => format!("El servidor respondió: {}", error),
            (None, None) => "El servidor rechazó la operación".to_string(),
        };
        return Err(mensaje);
    }
    Ok(resultado)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use std::fs;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vb_lan_t03_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    /// Inserta un producto activo con fila de tienda y devuelve (producto, fila).
    fn producto_con_stock(
        conn: &rusqlite::Connection,
        nombre: &str,
        cantidad: f64,
        precio_venta: f64,
    ) -> (i64, i64) {
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
             VALUES (?1, 4.0, 0, 'Unidades', 1, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
            rusqlite::params![nombre],
        )
        .unwrap();
        let pid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
             VALUES (?1, ?2, 0, ?3, 'Unidades', '2026-10-01 09:00:00', '')",
            rusqlite::params![pid, cantidad, precio_venta],
        )
        .unwrap();
        let sid = conn.last_insert_rowid();
        (pid, sid)
    }

    fn contar(conn: &rusqlite::Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn sincroniza_catalogo_crea_actualiza_y_desactiva() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "s", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        let ahora = "2026-10-24 10:00:00";

        // Producto existente con fila de tienda (costo 10, tienda: 5, PV 15).
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, stock_minimo, activo, created_at, updated_at)
                 VALUES ('Frijol 1kg', 10.0, 0, 'Kg', 1.0, 1, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
                [],
            ).unwrap();
            let pid = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 5, 1.0, 15.0, 'Kg', '2026-10-01 09:00:00', '')",
                rusqlite::params![pid],
            ).unwrap();
            // Producto que el gerente eliminó en la computadora.
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Dulce Viejo', 5.0, 0, 'Unidades', 1, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
                [],
            ).unwrap();
        }

        let catalogo = CatalogoRespuesta {
            ambito: None,
            negocio_id: None,
            negocio: None,
            config: Some(CatalogoConfig {
                limite_transferencia: Some(2000),
            }),
            productos: vec![
                CatalogoProducto {
                    nombre: "Frijol 1kg".to_string(),
                    descripcion: String::new(),
                    categoria: "Básicos".to_string(),
                    unidad_medida: "Kg".to_string(),
                    precio_costo: 12.0,
                    stock_minimo: 2.0,
                    activo: true,
                    tienda: Some(CatalogoTienda {
                        cantidad: 8.0,
                        precio_venta: 16.0,
                        stock_minimo: 1.5,
                    }),
                },
                CatalogoProducto {
                    nombre: "Cacahuates 100g".to_string(),
                    descripcion: String::new(),
                    categoria: "Dulces".to_string(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 6.0,
                    stock_minimo: 0.0,
                    activo: true,
                    tienda: Some(CatalogoTienda {
                        cantidad: 6.0,
                        precio_venta: 9.5,
                        stock_minimo: 0.0,
                    }),
                },
                CatalogoProducto {
                    nombre: "Dulce Viejo".to_string(),
                    descripcion: String::new(),
                    categoria: "".to_string(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 5.0,
                    stock_minimo: 0.0,
                    activo: false,
                    tienda: None,
                },
                CatalogoProducto {
                    nombre: "Fantasma Eliminado".to_string(),
                    descripcion: String::new(),
                    categoria: "".to_string(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 1.0,
                    stock_minimo: 0.0,
                    activo: false,
                    tienda: None,
                },
            ],
        };

        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(res.productos_creados, 1, "solo Cacahuates debe crearse");
        assert_eq!(
            res.productos_actualizados, 1,
            "solo Frijol 1kg se actualiza"
        );
        assert_eq!(res.productos_desactivados, 1, "Dulce Viejo se desactiva");
        assert_eq!(res.limite_transferencia, Some(2000));
        assert_eq!(
            res.stock_actualizado, 2,
            "Frijol (ajuste) y Cacahuates (entró)"
        );

        {
            let conn = db.conn.lock().unwrap();
            let (costo, categoria, p_minimo, activo): (f64, String, f64, i64) = conn
                .query_row(
                    "SELECT precio_unitario, categoria, stock_minimo, activo FROM products WHERE nombre='Frijol 1kg'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                ).unwrap();
            assert!((costo - 12.0).abs() < 0.01, "costo: {}", costo);
            assert_eq!(categoria, "Básicos");
            assert!((p_minimo - 2.0).abs() < 0.01);
            assert_eq!(activo, 1);

            let (cantidad, pv, sm): (f64, f64, f64) = conn
                .query_row(
                    "SELECT si.cantidad, si.precio_venta, COALESCE(si.stock_minimo,0) FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Frijol 1kg'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                ).unwrap();
            assert!((cantidad - 8.0).abs() < 0.01, "cantidad: {}", cantidad);
            assert!((pv - 16.0).abs() < 0.01, "pv: {}", pv);
            assert!((sm - 1.5).abs() < 0.01, "sm: {}", sm);

            let cacahuate_activo: i64 = conn
                .query_row(
                    "SELECT activo FROM products WHERE nombre='Cacahuates 100g'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cacahuate_activo, 1);
            let ccantidad: f64 = conn
                .query_row(
                    "SELECT si.cantidad FROM store_inventory si JOIN products p ON p.id = si.product_id
                     WHERE p.nombre='Cacahuates 100g'", [], |r| r.get(0),
                ).unwrap();
            assert!((ccantidad - 6.0).abs() < 0.01);

            let viejo_activo: i64 = conn
                .query_row(
                    "SELECT activo FROM products WHERE nombre='Dulce Viejo'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                viejo_activo, 0,
                "el producto eliminado en la PC queda desactivado"
            );

            let fantasma: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM products WHERE nombre='Fantasma Eliminado'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(fantasma, 0, "productos muertos desconocidos no se crean");

            let limite: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='transferencia_limite'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(limite, "2000");

            let ajustes: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo='stock_adjust' AND descripcion LIKE 'Sincronización WiFi%'",
                    [], |r| r.get(0),
                ).unwrap();
            assert!(
                ajustes >= 2,
                "deben quedar movimientos de ajuste: {}",
                ajustes
            );

            // Reaplicar el mismo catálogo es idempotente: no cambia el stock.
            // Se reutiliza el guard actual: volver a bloquear el mismo Mutex
            // no reentrante colgaría el test (y el proceso de pruebas).
            let res2 = aplicar_catalogo(&conn, &catalogo, ahora).unwrap();
            assert_eq!(res2.productos_creados, 0);
            assert_eq!(res2.stock_actualizado, 0);
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sincroniza_desactiva_productos_s_del_telefono() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "t", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        let ahora = "2026-10-25 10:00:00";

        // Contenido del teléfono: un producto con la MISMA base (aunque aquí
        // con otra capitalización) y uno que solo existe en el teléfono.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('harina 1kg', 4.0, 0, 'Kg', 1, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
                [],
            ).unwrap();
            let pid_propio = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 3, 0, 7.0, 'Kg', '2026-10-01 09:00:00', '')",
                rusqlite::params![pid_propio],
            ).unwrap();
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Solo Del Telefono', 2.0, 0, 'Unidades', 1, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
                [],
            ).unwrap();
            let pid_solo = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 2, 0, 5.0, 'Unidades', '2026-10-01 09:00:00', '')",
                rusqlite::params![pid_solo],
            ).unwrap();
        }

        // El catálogo de la computadora trae 'Harina 1kg' (misma base, otra
        // capitalización) pero no 'Solo Del Telefono'.
        let catalogo = CatalogoRespuesta {
            ambito: None,
            negocio_id: None,
            negocio: None,
            config: None,
            productos: vec![CatalogoProducto {
                nombre: "Harina 1kg".to_string(),
                descripcion: String::new(),
                categoria: "Básicos".to_string(),
                unidad_medida: "Kg".to_string(),
                precio_costo: 4.0,
                stock_minimo: 0.0,
                activo: true,
                tienda: Some(CatalogoTienda {
                    cantidad: 3.0,
                    precio_venta: 7.0,
                    stock_minimo: 0.0,
                }),
            }],
        };

        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(
            res.productos_desactivados, 1,
            "solo el producto ajeno se desactiva"
        );
        assert_eq!(
            res.stock_actualizado, 0,
            "la harina ya coincide (3 == 3, sin ajuste)"
        );

        {
            let conn = db.conn.lock().unwrap();
            let harina_activo: i64 = conn
                .query_row(
                    "SELECT activo FROM products WHERE nombre='Harina 1kg'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                harina_activo, 1,
                "la harina sigue activa (coincidencia sin mayúsculas)"
            );

            let solo_activo: i64 = conn
                .query_row(
                    "SELECT activo FROM products WHERE nombre='Solo Del Telefono'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                solo_activo, 0,
                "el producto ajeno queda desactivado (no borrado)"
            );
            let historial: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo='delete' AND product_id=(SELECT id FROM products WHERE nombre='Solo Del Telefono')",
                    [], |r| r.get(0),
                ).unwrap();
            assert_eq!(historial, 1, "queda movimiento de auditoría");

            // Un catálogo vacío (PC nueva/sin productos) no debe vaciar la base local.
            let res_vacio = aplicar_catalogo(
                &conn,
                &CatalogoRespuesta {
                    ambito: None,
                    negocio_id: None,
                    negocio: None,
                    config: None,
                    productos: vec![],
                },
                ahora,
            )
            .unwrap();
            assert_eq!(
                res_vacio.productos_desactivados, 0,
                "catálogo vacío no desactiva nada"
            );
            let activos: i64 = conn
                .query_row("SELECT COUNT(*) FROM products WHERE activo=1", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(activos, 1);
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mensaje_error_http_incluye_codigo_y_error() {
        let con_codigo = json!({"ok": false, "codigo": "CAJAS_LIMITE", "error": "No hay cupo"});
        assert_eq!(
            mensaje_error_http(400, Some(&con_codigo)),
            "El servidor respondió 400 [CAJAS_LIMITE]: No hay cupo"
        );

        let solo_error = json!({"ok": false, "error": "PIN incorrecto"});
        assert_eq!(
            mensaje_error_http(401, Some(&solo_error)),
            "El servidor respondió 401: PIN incorrecto"
        );

        assert_eq!(
            mensaje_error_http(500, None),
            "El servidor respondió con error 500"
        );
        let sin_datos = json!({"ok": false});
        assert_eq!(
            mensaje_error_http(404, Some(&sin_datos)),
            "El servidor respondió con error 404"
        );
    }

    #[test]
    fn respuesta_ok_false_se_convierte_en_error_con_codigo() {
        let con_codigo = json!({"ok": false, "codigo": "CAJAS_LIMITE", "error": "No hay cupo"});
        assert_eq!(
            error_de_respuesta(&con_codigo).unwrap(),
            "El servidor respondió [CAJAS_LIMITE]: No hay cupo"
        );

        let sin_codigo = json!({"ok": false, "error": "PIN incorrecto"});
        assert_eq!(
            error_de_respuesta(&sin_codigo).unwrap(),
            "El servidor respondió: PIN incorrecto"
        );

        let sin_mensaje = json!({"ok": false});
        assert_eq!(
            error_de_respuesta(&sin_mensaje).unwrap(),
            "El servidor respondió: error desconocido"
        );

        assert!(error_de_respuesta(&json!({"ok": true})).is_none());
        assert!(error_de_respuesta(&json!({"resultados": []})).is_none());
    }

    #[test]
    fn resultados_fallidos_no_marcan_subida_lan_y_conservan_el_codigo() {
        let (db, dir) = db_temp("resultados_envio");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sales (id, total, created_at, subida_lan)
                 VALUES (1, 10.0, '2026-01-01 10:00:00', 0),
                        (2, 20.0, '2026-01-02 10:00:00', 0),
                        (3, 30.0, '2026-01-03 10:00:00', 0)",
                [],
            )
            .unwrap();

            let resultados = vec![
                json!({"folio": "1", "ok": true, "ya_importada": false}),
                json!({"folio": "2", "ok": false, "codigo": "CAJA_BLOQUEADA_LICENCIA", "error": "bloqueada"}),
                json!({"folio": "3", "ok": true, "ya_importada": true}),
                json!({"folio": "99", "ok": false, "error": "sin fila local"}),
            ];
            let (enviadas, fallidas, ya_importadas, detalles) =
                aplicar_resultados_envio(&conn, &resultados).unwrap();

            assert_eq!((enviadas, fallidas, ya_importadas), (1, 2, 1));
            assert!(
                detalles
                    .iter()
                    .any(|d| d == "Venta #2 falló [CAJA_BLOQUEADA_LICENCIA]: bloqueada"),
                "detalles: {:?}",
                detalles
            );
            assert!(
                detalles.iter().any(|d| d == "Venta #3 ya estaba importada"),
                "detalles: {:?}",
                detalles
            );

            let pendiente: i64 = conn
                .query_row("SELECT subida_lan FROM sales WHERE id=2", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(pendiente, 0, "la venta fallida queda pendiente para reenviar");
            let marcadas: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales WHERE subida_lan=1", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(marcadas, 2, "solo las confirmadas salen de la cola");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn recoger_pendientes_trae_solo_ventas_con_subida_lan_pendiente() {
        let (db, dir) = db_temp("pendientes");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sales (id, total, created_at, subida_lan)
                 VALUES (1, 10.0, '2026-01-01 10:00:00', 0),
                        (2, 20.0, '2026-01-02 10:00:00', 1),
                        (3, 30.0, '2026-01-03 10:00:00', 0)",
                [],
            )
            .unwrap();
        }

        let pendientes = recoger_pendientes(&db).unwrap();
        assert_eq!(pendientes.cantidad, 2, "solo subida_lan=0 está pendiente");
        assert_eq!(
            pendientes.ventas.iter().map(|v| v.id).collect::<Vec<_>>(),
            vec![1, 3]
        );
        assert!((pendientes.total - 40.0).abs() < 0.01);
        assert!(!pendientes.dispositivo_id.is_empty());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dispositivo_id_es_estable_y_respeta_el_guardado() {
        let (db, dir) = db_temp("dispositivo_id");
        let primero = dispositivo_id(&db).unwrap();
        assert!(!primero.trim().is_empty());
        assert_eq!(
            dispositivo_id(&db).unwrap(),
            primero,
            "el id del dispositivo no debe regenerarse en cada envío"
        );
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_config (key, value)
                 VALUES ('lan_dispositivo_id', 'dev-fijo')",
                [],
            )
            .unwrap();
        }
        assert_eq!(dispositivo_id(&db).unwrap(), "dev-fijo");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn negocio_vacio_reemplaza_inventario_local_sin_borrar() {
        let (db, dir) = db_temp("negocio_vacio");
        let ahora = "2026-11-01 09:00:00";
        {
            let conn = db.conn.lock().unwrap();
            // Inventario local simulando la tienda principal.
            let (pid, _) = producto_con_stock(&conn, "Arroz 1kg", 5.0, 12.0);
            producto_con_stock(&conn, "Aceite 1L", 2.0, 20.0);
            // Historial que no debe borrarse.
            conn.execute(
                "INSERT INTO sales (total, created_at) VALUES (10.0, '2026-10-02 10:00:00')",
                [],
            )
            .unwrap();
            let sale_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal)
                 VALUES (?1, ?2, 1, 10, 10)",
                rusqlite::params![sale_id, pid],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, created_at)
                 VALUES ('venta', 'previa', '2026-10-02 10:00:00')",
                [],
            )
            .unwrap();
        }

        let catalogo = CatalogoRespuesta {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(7),
            negocio: Some("Punto Bandera".to_string()),
            config: None,
            productos: vec![],
        };
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(res.ambito.as_deref(), Some("negocio"));
        assert_eq!(res.negocio_id, Some(7));
        assert_eq!(res.negocio.as_deref(), Some("Punto Bandera"));
        assert_eq!(res.productos_desactivados, 2, "todos los activos quedan inactivos");
        assert_eq!(res.stock_actualizado, 2, "las dos filas de tienda quedan en 0");

        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(contar(&conn, "SELECT COUNT(*) FROM products"), 2);
            assert_eq!(contar(&conn, "SELECT COUNT(*) FROM products WHERE activo=1"), 0);
            assert_eq!(
                contar(&conn, "SELECT COUNT(*) FROM store_inventory"),
                2,
                "las filas de stock se conservan"
            );
            assert_eq!(
                contar(&conn, "SELECT COUNT(*) FROM store_inventory WHERE cantidad != 0"),
                0
            );
            assert_eq!(contar(&conn, "SELECT COUNT(*) FROM sales"), 1);
            assert_eq!(contar(&conn, "SELECT COUNT(*) FROM sale_items"), 1);
            assert_eq!(
                contar(&conn, "SELECT COUNT(*) FROM movements WHERE tipo='delete'"),
                2,
                "una desactivación auditada por producto"
            );
            assert_eq!(
                contar(&conn, "SELECT COUNT(*) FROM movements WHERE tipo='stock_adjust'"),
                2,
                "un ajuste auditado por fila vaciada"
            );
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn negocio_con_stock_no_conserva_inventario_de_la_principal() {
        let (db, dir) = db_temp("negocio_stock");
        let ahora = "2026-11-01 09:00:00";
        {
            let conn = db.conn.lock().unwrap();
            producto_con_stock(&conn, "Jabón 1kg", 10.0, 12.5);
            producto_con_stock(&conn, "Aceite 1L", 5.0, 9.0);
            // Producto ya inactivo local con stock viejo: el catálogo del punto
            // también manda sobre él.
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Viejo Inactivo', 1.0, 0, 'Unidades', 0, '2026-10-01 09:00:00', '2026-10-01 09:00:00')",
                [],
            )
            .unwrap();
            let pid = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 4, 0, 2.0, 'Unidades', '2026-10-01 09:00:00', '')",
                rusqlite::params![pid],
            )
            .unwrap();
        }

        let catalogo = CatalogoRespuesta {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(3),
            negocio: Some("Punto Centro".to_string()),
            config: None,
            productos: vec![
                CatalogoProducto {
                    nombre: "Jabón 1kg".to_string(),
                    descripcion: String::new(),
                    categoria: String::new(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 2.0,
                    stock_minimo: 0.0,
                    activo: true,
                    tienda: Some(CatalogoTienda {
                        cantidad: 0.0,
                        precio_venta: 0.0,
                        stock_minimo: 0.0,
                    }),
                },
                CatalogoProducto {
                    nombre: "Nuevo Del Punto".to_string(),
                    descripcion: String::new(),
                    categoria: String::new(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 0.0,
                    stock_minimo: 0.0,
                    activo: true,
                    tienda: Some(CatalogoTienda {
                        cantidad: 0.0,
                        precio_venta: 0.0,
                        stock_minimo: 0.0,
                    }),
                },
                CatalogoProducto {
                    nombre: "Viejo Inactivo".to_string(),
                    descripcion: String::new(),
                    categoria: String::new(),
                    unidad_medida: "Unidades".to_string(),
                    precio_costo: 1.0,
                    stock_minimo: 0.0,
                    activo: false,
                    tienda: Some(CatalogoTienda {
                        cantidad: 7.0,
                        precio_venta: 3.0,
                        stock_minimo: 0.0,
                    }),
                },
            ],
        };
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(res.productos_creados, 1, "solo Nuevo Del Punto");
        assert_eq!(res.productos_desactivados, 1, "solo Aceite 1L");
        assert_eq!(
            res.stock_actualizado, 4,
            "Jabón (0), Nuevo (fila en 0), Viejo Inactivo (7) y Aceite (vaciado)"
        );

        {
            let conn = db.conn.lock().unwrap();
            // Coincidente: cantidad 0 del negocio, precio cae al costo.
            let (cantidad, precio): (f64, f64) = conn
                .query_row(
                    "SELECT si.cantidad, si.precio_venta FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Jabón 1kg'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(cantidad, 0.0);
            assert!((precio - 2.0).abs() < 0.01, "precio: {}", precio);

            // Nuevo: se inserta la fila aunque la cantidad sea 0.
            let (cantidad, precio): (f64, f64) = conn
                .query_row(
                    "SELECT si.cantidad, si.precio_venta FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Nuevo Del Punto'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(cantidad, 0.0);
            assert_eq!(precio, 0.0);

            // Inactivo en el catálogo: también se aplica su stock del negocio.
            let (activo, cantidad, precio): (i64, f64, f64) = conn
                .query_row(
                    "SELECT p.activo, si.cantidad, si.precio_venta FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Viejo Inactivo'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(activo, 0);
            assert!((cantidad - 7.0).abs() < 0.01);
            assert!((precio - 3.0).abs() < 0.01);

            // Ausente de la foto: inactivo y stock en 0, sin borrar la fila.
            let (activo, cantidad): (i64, f64) = conn
                .query_row(
                    "SELECT p.activo, si.cantidad FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Aceite 1L'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(activo, 0);
            assert_eq!(cantidad, 0.0);
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn catalogo_sin_ambito_se_infiere_por_negocio_id() {
        // Servidores viejos: sin ambito/negocio_id = principal.
        let principal: CatalogoRespuesta =
            serde_json::from_value(json!({"ok": true, "productos": []})).unwrap();
        assert!(!principal.es_negocio());
        // Compatibilidad: negocio_id > 0 ya indica negocio aunque falte ambito.
        let negocio: CatalogoRespuesta =
            serde_json::from_value(json!({"ok": true, "negocio_id": 4, "productos": []})).unwrap();
        assert!(negocio.es_negocio());
        // ambito explícito.
        let explicito: CatalogoRespuesta =
            serde_json::from_value(json!({"ok": true, "ambito": "negocio", "productos": []})).unwrap();
        assert!(explicito.es_negocio());
        // Si ambito viene informado, manda aunque negocio_id > 0.
        let principal_explicito: CatalogoRespuesta = serde_json::from_value(
            json!({"ok": true, "ambito": "principal", "negocio_id": 4, "productos": []}),
        )
        .unwrap();
        assert!(
            !principal_explicito.es_negocio(),
            "ambito informado manda sobre negocio_id"
        );

        // Aplicado a una base con inventario: sin ámbito se comporta como
        // principal y no desactiva ni vacía nada.
        let (db, dir) = db_temp("compat_principal");
        let ahora = "2026-11-01 09:00:00";
        {
            let conn = db.conn.lock().unwrap();
            producto_con_stock(&conn, "Harina 1kg", 3.0, 7.0);
        }
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &principal, ahora).unwrap()
        };
        assert_eq!(res.ambito.as_deref(), Some("principal"));
        assert_eq!(res.negocio_id, Some(0));
        assert_eq!(res.negocio, None);
        assert_eq!(res.productos_desactivados, 0);
        assert_eq!(res.stock_actualizado, 0);
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(contar(&conn, "SELECT COUNT(*) FROM products WHERE activo=1"), 1);
            let cantidad: f64 = conn
                .query_row("SELECT cantidad FROM store_inventory", [], |r| r.get(0))
                .unwrap();
            assert!((cantidad - 3.0).abs() < 0.01, "stock intacto: {}", cantidad);
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sincro_resultado_serializa_ambito_y_negocio() {
        let res = SincroResultado {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(3),
            negocio: Some("Punto Bandera".to_string()),
            ..Default::default()
        };
        let v = serde_json::to_value(&res).unwrap();
        assert_eq!(v["ambito"], "negocio");
        assert_eq!(v["negocio_id"], 3);
        assert_eq!(v["negocio"], "Punto Bandera");
        // Los campos previos siguen presentes para la UI.
        assert_eq!(v["productos_creados"], 0);
        assert_eq!(v["stock_actualizado"], 0);
        assert_eq!(v["detalles"], json!([]));

        // Servidor viejo: los metadatos ausentes no rompen la serialización.
        let v2 = serde_json::to_value(SincroResultado::default()).unwrap();
        assert!(v2["ambito"].is_null());
        assert!(v2["negocio_id"].is_null());
        assert!(v2["negocio"].is_null());
    }

    #[test]
    fn tienda_none_en_negocio_deja_stock_local_en_cero() {
        let (db, dir) = db_temp("tienda_none");
        let ahora = "2026-11-02 09:00:00";
        {
            let conn = db.conn.lock().unwrap();
            producto_con_stock(&conn, "Sin Tienda", 6.0, 8.0);
        }

        let catalogo = CatalogoRespuesta {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(2),
            negocio: None,
            config: None,
            productos: vec![CatalogoProducto {
                nombre: "Sin Tienda".to_string(),
                descripcion: String::new(),
                categoria: String::new(),
                unidad_medida: "Unidades".to_string(),
                precio_costo: 2.0,
                stock_minimo: 0.0,
                activo: true,
                tienda: None,
            }],
        };
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(res.stock_actualizado, 1);
        {
            let conn = db.conn.lock().unwrap();
            let (cantidad, precio): (f64, f64) = conn
                .query_row(
                    "SELECT si.cantidad, si.precio_venta FROM store_inventory si
                     JOIN products p ON p.id = si.product_id WHERE p.nombre='Sin Tienda'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(
                cantidad, 0.0,
                "sin fila de tienda en el negocio no se conserva stock viejo"
            );
            assert!(
                (precio - 8.0).abs() < 0.01,
                "sin datos del negocio no se toca el precio local: {}",
                precio
            );
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn negocio_inactivo_ausente_del_catalogo_queda_en_cero_conservando_fila() {
        let (db, dir) = db_temp("inactivo_ausente");
        let ahora = "2026-11-02 09:00:00";
        let pid;
        {
            let conn = db.conn.lock().unwrap();
            (pid, _) = producto_con_stock(&conn, "Inactivo Viejo", 4.0, 5.0);
            conn.execute(
                "UPDATE products SET activo=0 WHERE id=?1",
                rusqlite::params![pid],
            )
            .unwrap();
        }

        let catalogo = CatalogoRespuesta {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(1),
            negocio: None,
            config: None,
            productos: vec![],
        };
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        assert_eq!(res.productos_desactivados, 0, "ya estaba inactivo");
        assert_eq!(res.stock_actualizado, 1, "su stock se vacía igual");
        {
            let conn = db.conn.lock().unwrap();
            let filas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(filas, 1, "la fila se conserva");
            let cantidad: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cantidad, 0.0);
            let ajustes: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo='stock_adjust' AND product_id=?1",
                    rusqlite::params![pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ajustes, 1, "queda el movimiento de auditoría");
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn homonimos_no_conservan_stock_viejo() {
        let (db, dir) = db_temp("homonimos");
        let ahora = "2026-11-02 09:00:00";
        let primero;
        let segundo;
        {
            let conn = db.conn.lock().unwrap();
            (primero, _) = producto_con_stock(&conn, "Harina 1kg", 5.0, 7.0);
            // Segundo producto local con el mismo nombre normalizado.
            (segundo, _) = producto_con_stock(&conn, "harina 1kg", 9.0, 6.0);
        }

        let catalogo = CatalogoRespuesta {
            ambito: Some("negocio".to_string()),
            negocio_id: Some(1),
            negocio: None,
            config: None,
            productos: vec![CatalogoProducto {
                nombre: "Harina 1kg".to_string(),
                descripcion: String::new(),
                categoria: String::new(),
                unidad_medida: "Unidades".to_string(),
                precio_costo: 1.0,
                stock_minimo: 0.0,
                activo: true,
                tienda: Some(CatalogoTienda {
                    cantidad: 2.0,
                    precio_venta: 3.0,
                    stock_minimo: 0.0,
                }),
            }],
        };
        let res = {
            let conn = db.conn.lock().unwrap();
            aplicar_catalogo(&conn, &catalogo, ahora).unwrap()
        };

        // El catálogo solo alcanza al primer homónimo; el segundo se vacía.
        assert_eq!(res.stock_actualizado, 2);
        {
            let conn = db.conn.lock().unwrap();
            let cantidad_primero: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![primero],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((cantidad_primero - 2.0).abs() < 0.01);
            let cantidad_segundo: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![segundo],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                cantidad_segundo, 0.0,
                "el homónimo no procesado no conserva stock viejo"
            );
            let filas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM store_inventory WHERE product_id IN (?1, ?2)",
                    rusqlite::params![primero, segundo],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(filas, 2, "ambas filas se conservan");
        }

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resultados_de_ops_marcan_enviada_o_error() {
        let (db, dir) = db_temp("ops_resultados");
        {
            let conn = db.conn.lock().unwrap();
            crate::sync_ops::asegurar_tablas(&conn).unwrap();
            conn.execute(
                "INSERT INTO sync_ops (op_id, tipo, datos, estado, created_at)
                 VALUES ('op-1','abono','{}','pendiente','t'),
                        ('op-2','cliente','{}','pendiente','t'),
                        ('op-3','caja_movimiento','{}','pendiente','t')",
                [],
            )
            .unwrap();
        }
        let resultados = vec![
            json!({"op_id": "op-1", "ok": true}),
            json!({"op_id": "op-2", "ok": false, "codigo": "SIN_VENTA", "error": "no existe"}),
            // op-3 sin resultado: sigue pendiente para reintentar.
        ];
        let (enviadas, fallidas) = aplicar_resultados_ops(&db, &resultados).unwrap();
        assert_eq!((enviadas, fallidas), (1, 1));
        {
            let conn = db.conn.lock().unwrap();
            let estado_1: String = conn
                .query_row("SELECT estado FROM sync_ops WHERE op_id='op-1'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(estado_1, "enviada");
            let (estado_2, error_2): (String, String) = conn
                .query_row(
                    "SELECT estado, error FROM sync_ops WHERE op_id='op-2'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(estado_2, "error");
            assert!(error_2.contains("SIN_VENTA"), "error: {}", error_2);
            let estado_3: String = conn
                .query_row("SELECT estado FROM sync_ops WHERE op_id='op-3'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(estado_3, "pendiente");
            assert_eq!(crate::sync_ops::contar_pendientes(&conn).unwrap(), 2);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    fn destino_de(ip: &str, puerto: u16, pin: &str) -> ServidorDestino {
        ServidorDestino {
            ip: ip.to_string(),
            puerto,
            pin: pin.to_string(),
        }
    }

    #[test]
    fn validar_destino_acepta_privadas_y_localhost_y_rechaza_invalidas() {
        for (ip, puerto, pin) in [
            ("192.168.1.10", 8080, "1234"),
            ("127.0.0.1", 14553, "ABC-123"),
            ("10.0.0.5", 80, "clave"),
            ("172.16.0.1", 65535, "9999"),
            ("::1", 8080, "1234"),
            ("fe80::1", 8080, "1234"),
        ] {
            assert!(
                validar_destino(&destino_de(ip, puerto, pin)).is_ok(),
                "debe aceptar {}:{}",
                ip,
                puerto
            );
        }

        for ip in [
            "",
            "   ",
            "192.168.1.999",
            "192.168.1.1/evil",
            "http://192.168.1.1",
            "192.168.1.1:80",
            "192.168.1.1\r\nX-Evil: 1",
            "localhost",
            "no-es-ip",
        ] {
            assert!(
                validar_destino(&destino_de(ip, 8080, "1234")).is_err(),
                "debe rechazar IP {:?}",
                ip
            );
        }

        assert!(validar_destino(&destino_de("192.168.1.10", 0, "1234")).is_err());
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, "")).is_err());
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, "   ")).is_err());
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, "12\n34")).is_err());
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, "12\r\nX: 1")).is_err());
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, "12\u{7}34")).is_err());
        let pin_largo = "9".repeat(MAX_PIN_CHARS + 1);
        assert!(validar_destino(&destino_de("192.168.1.10", 8080, &pin_largo)).is_err());
    }

    #[test]
    fn url_destino_normaliza_ip_y_rechaza_inyeccion() {
        let ok = url_destino(&destino_de(" 192.168.1.10 ", 8080, "1234"), "/api/ping").unwrap();
        assert_eq!(ok, "http://192.168.1.10:8080/api/ping");

        let ipv6 = url_destino(&destino_de("::1", 9000, "1234"), "/api/estado").unwrap();
        assert_eq!(ipv6, "http://[::1]:9000/api/estado");

        assert!(url_destino(&destino_de("192.168.1.10/api", 8080, "1234"), "/api/ping").is_err());
        assert!(url_destino(&destino_de("127.0.0.1", 8080, "1234"), "/api/x\r\ny").is_err());
        assert!(url_destino(&destino_de("127.0.0.1", 8080, "1234"), "api/sin-slash").is_err());
    }

    #[test]
    fn descubrimiento_rechaza_puerto_fuera_de_u16_y_pin_invalido() {
        let ip: IpAddr = "192.168.1.50".parse().unwrap();
        let valido = json!({"ok": true, "puerto": 14553, "pin": "1234", "negocio": "Tienda"});
        let servidor = interpretar_aviso_descubrimiento(ip, &valido).unwrap();
        assert_eq!(servidor.puerto, 14553);
        assert_eq!(servidor.ip, "192.168.1.50");
        assert_eq!(servidor.pin, "1234");
        assert_eq!(servidor.negocio, "Tienda");

        // Antes `as u16` truncaba 70000 a 4464.
        for puerto in [0u64, 65536, 70000, 1 << 40] {
            let aviso = json!({"ok": true, "puerto": puerto, "pin": "1234"});
            assert!(
                interpretar_aviso_descubrimiento(ip, &aviso).is_none(),
                "puerto {} debe descartarse",
                puerto
            );
        }
        assert!(interpretar_aviso_descubrimiento(
            ip,
            &json!({"ok": false, "puerto": 14553, "pin": "1234"})
        )
        .is_none());
        assert!(interpretar_aviso_descubrimiento(
            ip,
            &json!({"ok": true, "puerto": 14553, "pin": ""})
        )
        .is_none());
        assert!(interpretar_aviso_descubrimiento(
            ip,
            &json!({"ok": true, "puerto": 14553, "pin": "12\n34"})
        )
        .is_none());
        assert!(interpretar_aviso_descubrimiento(
            ip,
            &json!({"ok": true, "puerto": 14553})
        )
        .is_none());
    }

    #[test]
    fn leer_cuerpo_respeta_el_tope_y_no_trunca() {
        use std::io::Cursor;
        let exacto = leer_cuerpo_con_tope(Cursor::new(b"12345".to_vec()), 5).unwrap();
        assert_eq!(exacto, "12345");
        let excedido = leer_cuerpo_con_tope(Cursor::new(b"123456".to_vec()), 5).unwrap_err();
        assert!(excedido.contains("excede"), "error: {}", excedido);
    }

    #[test]
    fn guardar_destino_escribe_las_tres_claves_en_transaccion() {
        let (db, dir) = db_temp("guardar_destino");
        guardar_destino(&db, &destino_de(" 192.168.1.20 ", 8080, " 4321 ")).unwrap();
        {
            let conn = db.conn.lock().unwrap();
            let valores: Vec<(String, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT key, value FROM app_config
                         WHERE key IN ('lan_cliente_ip','lan_cliente_puerto','lan_cliente_pin')
                         ORDER BY key",
                    )
                    .unwrap();
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect()
            };
            assert_eq!(
                valores,
                vec![
                    ("lan_cliente_ip".to_string(), "192.168.1.20".to_string()),
                    ("lan_cliente_pin".to_string(), "4321".to_string()),
                    ("lan_cliente_puerto".to_string(), "8080".to_string()),
                ]
            );
        }

        assert!(guardar_destino(&db, &destino_de("invalida", 8080, "4321")).is_err());
        {
            let conn = db.conn.lock().unwrap();
            let ip: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='lan_cliente_ip'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ip, "192.168.1.20", "un destino inválido no pisa el guardado");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn validar_resultados_envio_exige_cubrir_el_lote_enviado() {
        let lote: HashSet<i64> = [1i64, 2].into_iter().collect();
        assert!(validar_resultados_envio(&[], &lote).is_err());
        assert!(validar_resultados_envio(
            &[json!({"folio": "1", "ok": true})],
            &lote
        )
        .is_err());
        assert!(validar_resultados_envio(
            &[
                json!({"folio": "1", "ok": true}),
                json!({"folio": "3", "ok": false})
            ],
            &lote
        )
        .is_err());
        assert!(validar_resultados_envio(
            &[
                json!({"folio": "1", "ok": true}),
                json!({"folio": "1", "ok": true})
            ],
            &lote
        )
        .is_err());
        assert!(validar_resultados_envio(
            &[
                json!({"folio": "1", "ok": true}),
                json!({"folio": "2", "ok": false, "error": "x"})
            ],
            &lote
        )
        .is_ok());
    }

    #[test]
    fn resultados_de_ops_cuentan_solo_filas_realmente_actualizadas() {
        let (db, dir) = db_temp("ops_actualizadas");
        {
            let conn = db.conn.lock().unwrap();
            crate::sync_ops::asegurar_tablas(&conn).unwrap();
            conn.execute(
                "INSERT INTO sync_ops (op_id, tipo, datos, estado, error, created_at, enviada_at)
                 VALUES ('op-p','abono','{}','pendiente',NULL,'t',NULL),
                        ('op-e','abono','{}','enviada',NULL,'t','viejo'),
                        ('op-x','abono','{}','error','previo','t',NULL)",
                [],
            )
            .unwrap();
        }
        let resultados = vec![
            json!({"op_id": "op-p", "ok": true}),
            json!({"op_id": "op-e", "ok": true}),
            json!({"op_id": "op-x", "ok": false, "error": "nuevo fallo"}),
            json!({"op_id": "op-inexistente", "ok": true}),
        ];
        let (enviadas, fallidas) = aplicar_resultados_ops(&db, &resultados).unwrap();
        assert_eq!((enviadas, fallidas), (1, 1));
        {
            let conn = db.conn.lock().unwrap();
            let (estado_p, _): (String, Option<String>) = conn
                .query_row(
                    "SELECT estado, error FROM sync_ops WHERE op_id='op-p'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(estado_p, "enviada");
            let (estado_e, enviada_at_e): (String, String) = conn
                .query_row(
                    "SELECT estado, enviada_at FROM sync_ops WHERE op_id='op-e'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(estado_e, "enviada");
            assert_eq!(enviada_at_e, "viejo", "una fila ya enviada no se reescribe");
            let (estado_x, error_x): (String, String) = conn
                .query_row(
                    "SELECT estado, error FROM sync_ops WHERE op_id='op-x'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(estado_x, "error");
            assert_eq!(error_x, "nuevo fallo");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn validar_op_id_rechaza_vacios_y_caracteres_raros() {
        assert!(validar_op_id("550e8400-e29b-41d4-a716-446655440000").is_ok());
        assert!(validar_op_id("op_manual-1").is_ok());
        assert!(validar_op_id("").is_err());
        assert!(validar_op_id("  ").is_err());
        assert!(validar_op_id("abc/def").is_err());
        assert!(validar_op_id("abc\ndef").is_err());
        assert!(validar_op_id(&"a".repeat(MAX_OP_ID_CHARS + 1)).is_err());
    }

    #[test]
    fn resolver_op_id_genera_o_reutiliza() {
        // Sin op_id se genera uno nuevo (y distinto en llamadas sucesivas).
        let a = resolver_op_id(None).unwrap();
        let b = resolver_op_id(None).unwrap();
        assert!(!a.is_empty());
        assert_ne!(a, b);
        // Con op_id se reutiliza tal cual (trimado).
        assert_eq!(resolver_op_id(Some("op-1".to_string())).unwrap(), "op-1");
        assert_eq!(
            resolver_op_id(Some("  op-1  ".to_string())).unwrap(),
            "op-1"
        );
        // Op_id inválido se rechaza.
        assert!(resolver_op_id(Some("".to_string())).is_err());
        assert!(resolver_op_id(Some("   ".to_string())).is_err());
        assert!(resolver_op_id(Some("bad/id".to_string())).is_err());
        assert!(resolver_op_id(Some("a".repeat(MAX_OP_ID_CHARS + 1))).is_err());
    }

    #[test]
    fn validar_resultados_ops_exige_cubrir_el_lote() {
        let lote: HashSet<String> = ["op-1", "op-2"].into_iter().map(|s| s.to_string()).collect();
        assert!(validar_resultados_ops(&[], &lote).is_err());
        assert!(validar_resultados_ops(&[json!({"ok": true})], &lote).is_err());
        assert!(validar_resultados_ops(
            &[json!({"op_id": "op-1", "ok": true})],
            &lote
        )
        .is_err());
        assert!(validar_resultados_ops(
            &[
                json!({"op_id": "op-1", "ok": true}),
                json!({"op_id": "op-1", "ok": true}),
                json!({"op_id": "op-2", "ok": true})
            ],
            &lote
        )
        .is_err());
        assert!(validar_resultados_ops(
            &[json!({"op_id": "op-1", "ok": true})],
            &lote
        )
        .is_err());
        // Lote completo y sin duplicados: ok.
        assert!(validar_resultados_ops(
            &[
                json!({"op_id": "op-1", "ok": true}),
                json!({"op_id": "op-2", "ok": false, "error": "x"})
            ],
            &lote
        )
        .is_ok());
    }

    #[test]
    fn enviar_ventas_interno_rechaza_envio_concurrente() {
        let (db, dir) = db_temp("guard_ventas");
        let destino = destino_de("192.168.1.10", 8080, "1234");
        // Mientras el guard está tomado, cualquier envío de ventas falla sin
        // llegar a tocar red ni BD.
        let _guard = GuardEnvioVentas::tomar().unwrap();
        let err = enviar_ventas_interno(&db, &destino).unwrap_err();
        assert!(
            err.contains("Ya hay un envío de ventas en curso"),
            "error: {}",
            err
        );
        drop(_guard);
        // Sin ventas pendientes el envío es Ok (el guard quedó liberado).
        match enviar_ventas_interno(&db, &destino) {
            Ok(r) => assert_eq!(r.enviadas, 0),
            Err(e) => panic!("error: {}", e),
        }
        fs::remove_dir_all(&dir).ok();
    }
}
