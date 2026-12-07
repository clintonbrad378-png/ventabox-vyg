//! Transferencia de datos por WiFi (red local), en ambas direcciones.
//!
//! Cada dispositivo (móvil del dependiente o computadora del gerente) ejecuta esta
//! misma app. Dos roles posibles:
//!
//! - **Receptor (computadora del gerente)**: expone un pequeño servidor HTTP
//!   en la red local (`std::net::TcpListener`), protegido con PIN de sesión.
//!   Los móviles le envían sus ventas (`POST /api/ventas`) y la computadora las
//!   importa con la misma lógica del negocio: coincidencia de productos por
//!   nombre (crea los que falten), descuento de stock de tienda, caja,
//!   historial y movimientos. Además responde `POST /api/catalogo` con la
//!   fotografía completa de su inventario y configuración.
//! - **Emisor (móvil del dependiente)**: guarda en cola las ventas locales
//!   (`sales.subida_lan = 0`, solo en builds móviles) y, al final del turno,
//!   las envía HTTP POST al servidor de la computadora. Solo se marcan como
//!   enviadas las ventas que la computadora confirmó; la idempotencia vive en
//!   `wifi_imports(origen, folio)` así que los reintentos no duplican ventas.
//!
//! **Sincronización bidireccional (PC → teléfono):** los cambios que el gerente
//! hace en la computadora (productos nuevos o editados, precios, stock de
//! tienda, stock mínimo, categorías, products eliminados y el límite de
//! transferencia) llegan al teléfono con el comando `lan_sincronizar_catalogo`:
//! el teléfono primero empuja sus ventas pendientes (para que la computadora
//! descunte ese stock) y después descarga `/api/catalogo` y lo aplica en una
//! transacción: crea lo que falte, actualiza precios/datos, ajusta la cantidad
//! de tienda a la de la computadora y desactiva los productos que no aparecen
//! en el catálogo de la computadora (eliminados por el gerente o que solo
//! existían en el teléfono): tras sincronizar, ambos comparten la misma base
//! de productos y esta es la que vive en la computadora.
//! Los movimientos de ajuste quedan registrados en `movements` con la marca
//! "sincronización WiFi" para trazabilidad.
//!
//! El punto de acceso WiFi se activa en el teléfono (Android: *Hotspot* /
//! *Zona Wi-Fi*) y la computadora se conecta a esa red; el servidor sigue
//! corriendo en la computadora del gerente. La app solo necesita que ambos
//! equipos compartan red.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager, State};

use crate::database::Database;
use crate::util::r2;

const PUERTO_PREFERIDO: u16 = 14551;
const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_HEADER: usize = 64 * 1024;
const PUERTO_DISCOVERY: u16 = 14552;
const SONDA_DISCOVERY: &[u8] = b"ventabox-descubrir";

// ---------------------------------------------------------------------------
// Estado del servidor en la app
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct LanServerState {
    servidor: Mutex<Option<ServidorActivo>>,
    dispositivos: Mutex<HashMap<String, DispositivoVisto>>,
}

struct ServidorActivo {
    puerto: u16,
    pin: String,
    detener: Arc<AtomicBool>,
}

#[derive(Debug, Serialize)]
pub struct EstadoServidor {
    pub activo: bool,
    pub puerto: u16,
    pub pin: String,
    pub ips: Vec<String>,
}

/// Dispositivo que contactó al servidor LAN de esta app (teléfono o equipo).
#[derive(Debug, Clone, Serialize)]
pub struct DispositivoVisto {
    pub id: String,
    pub nombre: String,
    pub ip: String,
    pub ultima_conexion: String,
    pub veces: u64,
    pub primera: bool,
    // Información del punto WiFi (negocio de Mi Cadena asignado).
    pub negocio_id: Option<i64>,
    pub negocio_nombre: Option<String>,
    /// Segundos desde el último contacto (None si la fecha no se pudo leer).
    pub segundos_sin_contacto: Option<i64>,
}

impl EstadoServidor {
    fn inactivo() -> Self {
        Self {
            activo: false,
            puerto: 0,
            pin: String::new(),
            ips: Vec::new(),
        }
    }
}

impl LanServerState {
    /// Registra un contacto (ping, envío o sincronización) de un dispositivo.
    /// Devuelve el registro actualizado; `primera` es `true` la primera vez
    /// que se ve ese dispositivo (útil para notificar al gerente).
    fn registrar_contacto(
        &self,
        id: Option<String>,
        nombre: String,
        ip: Option<String>,
    ) -> Option<DispositivoVisto> {
        let clave = id
            .or_else(|| ip.clone())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let ip_texto = ip.filter(|s| !s.trim().is_empty()).unwrap_or_default();
        let mut guard = self.dispositivos.lock().ok()?;
        let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let visto = match guard.get_mut(&clave) {
            Some(d) => {
                d.veces += 1;
                d.ultima_conexion.clone_from(&ahora);
                if !nombre.trim().is_empty() {
                    d.nombre.clone_from(&nombre);
                }
                if !ip_texto.trim().is_empty() {
                    d.ip.clone_from(&ip_texto);
                }
                d.clone()
            }
            None => {
                let d = DispositivoVisto {
                    id: clave.clone(),
                    nombre: if nombre.trim().is_empty() {
                        "Dispositivo".to_string()
                    } else {
                        nombre.clone()
                    },
                    ip: ip_texto,
                    ultima_conexion: ahora.clone(),
                    veces: 1,
                    primera: true,
                    negocio_id: None,
                    negocio_nombre: None,
                    segundos_sin_contacto: Some(0),
                };
                guard.insert(clave.clone(), d.clone());
                d
            }
        };
        Some(visto)
    }

    /// Elimina un dispositivo del registro de la sesión (p. ej. al "olvidar"
    /// un punto WiFi). Devuelve `true` si existía.
    fn quitar_dispositivo(&self, id: &str) -> bool {
        if let Ok(mut guard) = self.dispositivos.lock() {
            guard.remove(id).is_some()
        } else {
            false
        }
    }
}

/// Segundos transcurridos desde `fecha` ("YYYY-MM-DD HH:MM:SS" local).
fn segundos_desde(fecha: &str) -> Option<i64> {
    let entonces = NaiveDateTime::parse_from_str(fecha, "%Y-%m-%d %H:%M:%S").ok()?;
    let ahora = Local::now().naive_local();
    Some((ahora - entonces).num_seconds().max(0))
}

/// Se considera en línea un dispositivo contactado en los últimos 2 minutos
/// (el teléfono con envío automático hace ping cada 30 s).
const EN_LINEA_SEGUNDOS: i64 = 120;

/// Negocio de Mi Cadena asignado a un dispositivo WiFi.
/// `0` = sin asignación (la venta va a la tienda principal).
fn negocio_id_de_dispositivo(conn: &rusqlite::Connection, dispositivo_id: &str) -> i64 {
    if dispositivo_id.trim().is_empty() {
        return 0;
    }
    conn.query_row(
        "SELECT negocio_id FROM wifi_puntos WHERE dispositivo_id=?1",
        rusqlite::params![dispositivo_id.trim()],
        |row| row.get::<_, Option<i64>>(0),
    )
    .ok()
    .flatten()
    .unwrap_or(0)
}

/// Nombre visible de un negocio de Mi Cadena (id 0 = tienda principal).
fn nombre_negocio(conn: &rusqlite::Connection, negocio_id: i64) -> Option<String> {
    if negocio_id == 0 {
        return None;
    }
    conn.query_row(
        "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
        rusqlite::params![negocio_id],
        |row| row.get(0),
    )
    .ok()
}

/// Resuelve (negocio_id, nombre del negocio) asignado a un dispositivo.
fn negocio_y_nombre(
    conn: &rusqlite::Connection,
    dispositivo_id: &str,
) -> (i64, Option<String>) {
    let id = negocio_id_de_dispositivo(conn, dispositivo_id);
    (id, nombre_negocio(conn, id))
}

/// Emite un evento a la webview (silencioso: la UI debe arreglárselas sin él).
fn emitir(app: &AppHandle, evento: &str, payload: impl Serialize + Clone) {
    use tauri::Emitter;
    let _ = app.emit(evento, payload);
}

fn generar_pin() -> String {
    let n: u32 = rand::thread_rng().gen_range(0..1_000_000);
    format!("{:06}", n)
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

fn estado_actual(state: &State<LanServerState>) -> EstadoServidor {
    match state.servidor.lock() {
        Ok(guard) => match guard.as_ref() {
            Some(s) => EstadoServidor {
                activo: true,
                puerto: s.puerto,
                pin: s.pin.clone(),
                ips: ips_locales(),
            },
            None => EstadoServidor::inactivo(),
        },
        Err(_) => EstadoServidor::inactivo(),
    }
}

#[tauri::command]
pub fn lan_servidor_estado(state: State<LanServerState>) -> Result<EstadoServidor, String> {
    Ok(estado_actual(&state))
}

#[tauri::command]
pub fn lan_servidor_iniciar(
    app: AppHandle,
    state: State<LanServerState>,
) -> Result<EstadoServidor, String> {
    {
        let guard = state.servidor.lock().map_err(|e| e.to_string())?;
        if guard.is_some() {
            return Ok(estado_actual(&state));
        }
    }

    let pin = generar_pin();
    let listener = TcpListener::bind(("0.0.0.0", PUERTO_PREFERIDO))
        .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
        .map_err(|e| format!("No se pudo abrir el puerto de transferencia: {}", e))?;
    let puerto = listener.local_addr().map_err(|e| e.to_string())?.port();

    let detener = Arc::new(AtomicBool::new(false));
    let app_para_conexiones = app.clone();
    std::thread::spawn({
        let pin = pin.clone();
        let detener = detener.clone();
        move || atender_conexiones(app_para_conexiones, listener, pin, detener)
    });
    std::thread::spawn({
        let pin = pin.clone();
        let detener = detener.clone();
        move || responder_descubrimiento(app, puerto, pin, detener)
    });

    *state.servidor.lock().map_err(|e| e.to_string())? = Some(ServidorActivo {
        puerto,
        pin,
        detener,
    });
    Ok(estado_actual(&state))
}

#[tauri::command]
pub fn lan_servidor_detener(state: State<LanServerState>) -> Result<(), String> {
    if let Ok(guard) = state.servidor.lock() {
        if let Some(activo) = guard.as_ref() {
            activo.detener.store(true, Ordering::Relaxed);
        }
        drop(guard);
    }
    *state.servidor.lock().map_err(|e| e.to_string())? = None;
    Ok(())
}

// ---------------------------------------------------------------------------

/// Bucle de aceptación no bloqueante: observar `detener` permite cerrar el
/// servidor de forma portable (Linux, Windows, Android) sin depender del
/// comportamiento de accept tras cerrar el socket.
fn atender_conexiones(
    app: AppHandle,
    listener: TcpListener,
    pin: String,
    detener: Arc<AtomicBool>,
) {
    listener
        .set_nonblocking(true)
        .expect("no blocking listener");
    while !detener.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let pin = pin.clone();
                let app = app.clone();
                std::thread::spawn(move || atender(app, stream, &pin));
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(_) => break,
        }
    }
}

// ---------------------------------------------------------------------------
// Descubrimiento por UDP: los móviles sondean esta red y aquí se responde con
// ip/puerto/PIN para que encuentren el servidor sin teclearlo a mano
// ---------------------------------------------------------------------------

fn negocio_de_db(app: &AppHandle) -> String {
    let db = app.state::<Database>();
    let Ok(conn) = db.conn.lock() else {
        return "VentaBox".to_string();
    };
    conn.query_row(
        "SELECT value FROM app_config WHERE key='business_name'",
        [],
        |row| row.get::<_, String>(0),
    )
    .ok()
    .filter(|s| !s.trim().is_empty())
    .unwrap_or_else(|| "VentaBox".to_string())
}

/// Guarda el contacto en `wifi_puntos` para que el registro (alias, IP,
/// último contacto y datos del punto) sobreviva al reinicio de la app. La
/// asignación (`negocio_id`) y el alias del gerente (`nombre`) NO se tocan
/// aquí: la sobrescribe quien guarda la asignación, y el nombre reportado
/// por el dispositivo vive en `nombre_equipo`.
fn persistir_contacto_db(app: &AppHandle, id: &str, nombre_equipo: &str, ip: &str) {
    let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let db = app.state::<Database>();
    let _ = db.with_transaction(|conn| {
        conn.execute(
            "INSERT INTO wifi_puntos (dispositivo_id, nombre, nombre_equipo, ip, ultima_conexion, veces, created_at)
             VALUES (?1, '', ?2, ?3, ?4, 1, ?5)
             ON CONFLICT(dispositivo_id) DO UPDATE SET
                nombre_equipo = CASE WHEN ?2 != '' THEN ?2 ELSE nombre_equipo END,
                ip = CASE WHEN ?3 != '' THEN ?3 ELSE ip END,
                ultima_conexion = ?4,
                veces = veces + 1",
            rusqlite::params![id, nombre_equipo.trim(), ip.trim(), ahora, ahora],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    });
}

/// Transfiere los datos frescos de la sesión (memoria) sobre las filas
/// persistentes: la última conexión es la más nueva de las dos.
fn refrescar_contacto_db(app: &AppHandle, id: &str, ultima_conexion: &str) {
    let db = app.state::<Database>();
    let _ = db.with_transaction(|conn| {
        conn.execute(
            "UPDATE wifi_puntos SET ultima_conexion = MAX(ultima_conexion, ?1) WHERE dispositivo_id = ?2",
            rusqlite::params![ultima_conexion, id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    });
}

fn registrar_visita(app: &AppHandle, id: Option<&str>, nombre: Option<&str>, ip: Option<String>) {
    let id = id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if id.is_none() && ip.is_none() {
        return;
    }
    let estado = app.state::<LanServerState>();
    let visto = estado.registrar_contacto(id, nombre.unwrap_or("").to_string(), ip);
    if let Some(v) = visto {
        // Persistencia del registro + eventos en vivo: la laptop del gerente
        // refresca el estado de conexión de los puntos con cada contacto.
        persistir_contacto_db(app, &v.id, &v.nombre, &v.ip);
        refrescar_contacto_db(app, &v.id, &v.ultima_conexion);
        emitir(app, "lan-dispositivo-conectado", v);
    }
}

fn responder_descubrimiento(
    app: AppHandle,
    puerto_tcp: u16,
    pin: String,
    detener: Arc<AtomicBool>,
) {
    let Ok(socket) = UdpSocket::bind(("0.0.0.0", PUERTO_DISCOVERY)) else {
        return;
    };
    let _ = socket.set_read_timeout(Some(Duration::from_millis(400)));
    let mut buf = [0u8; 256];
    while !detener.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buf) {
            Ok((n, dst)) => {
                if &buf[..n] != SONDA_DISCOVERY {
                    continue;
                }
                let negocio = negocio_de_db(&app);
                let aviso = json!({
                    "ok": true,
                    "puerto": puerto_tcp,
                    "pin": pin,
                    "negocio": negocio,
                    "ips": ips_locales(),
                });
                let _ = socket.send_to(aviso.to_string().as_bytes(), dst);
            }
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(400)),
        }
    }
}

// ---------------------------------------------------------------------------
// Servidor HTTP minimalista (endpoints propios, JSON, una petición por
// conexión con `Connection: close`)
// ---------------------------------------------------------------------------

struct Peticion {
    metodo: String,
    ruta: String,
    pin: Option<String>,
    device: Option<String>,
    nombre: Option<String>,
    body: Vec<u8>,
}

fn buscar_fin_cabecera(buf: &[u8]) -> Option<usize> {
    if buf.len() < 4 {
        return None;
    }
    for i in 0..=buf.len() - 4 {
        if &buf[i..i + 4] == b"\r\n\r\n" {
            return Some(i);
        }
    }
    None
}

fn leer_peticion(mut stream: &TcpStream) -> Result<Peticion, String> {
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .map_err(|e| e.to_string())?;
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let fin_cabecera;

    loop {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("lectura de cabecera: {}", e))?;
        if n == 0 {
            if buffer.is_empty() {
                return Err("conexión cerrada sin petición".to_string());
            }
            return Err("petición incompleta".to_string());
        }
        buffer.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buscar_fin_cabecera(&buffer) {
            fin_cabecera = pos;
            break;
        }
        if buffer.len() > MAX_HEADER {
            return Err("cabecera demasiado grande".to_string());
        }
    }

    let texto = String::from_utf8_lossy(&buffer[..fin_cabecera]);
    let mut lineas = texto.split("\r\n");
    let primera = lineas.next().unwrap_or("");
    let mut partes = primera.split_whitespace();
    let metodo = partes.next().unwrap_or("").to_ascii_uppercase();
    let ruta = partes
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .to_string();

    let mut pin = None;
    let mut device = None;
    let mut nombre = None;
    let mut content_length = 0usize;
    for linea in lineas {
        if let Some((k, v)) = linea.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().to_string();
            if k == "x-vb-pin" {
                pin = Some(v);
            } else if k == "x-vb-device" {
                device = Some(v);
            } else if k == "x-vb-nombre" {
                nombre = Some(v);
            } else if k == "content-length" {
                content_length = v.parse().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_BODY {
        return Err("cuerpo demasiado grande".to_string());
    }

    let inicio_body = fin_cabecera + 4;
    while buffer.len() < inicio_body + content_length {
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("lectura de cuerpo: {}", e))?;
        if n == 0 {
            return Err("cuerpo incompleto".to_string());
        }
        buffer.extend_from_slice(&chunk[..n]);
    }
    let body = buffer[inicio_body..inicio_body + content_length].to_vec();

    Ok(Peticion {
        metodo,
        ruta,
        pin,
        device,
        nombre,
        body,
    })
}

fn responder(mut stream: &TcpStream, status: u16, cuerpo: &Value) {
    let (status, nombre) = match status {
        401 => (401, "Unauthorized"),
        404 => (404, "Not Found"),
        405 => (405, "Method Not Allowed"),
        500 => (500, "Internal Server Error"),
        400 => (400, "Bad Request"),
        _ => (200, "OK"),
    };
    let body = cuerpo.to_string();
    let respuesta = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        status,
        nombre,
        body.len(),
        body
    );
    let _ = stream.write_all(respuesta.as_bytes());
    let _ = stream.flush();
}

fn atender(app: AppHandle, stream: TcpStream, pin: &str) {
    let peer_ip = stream.peer_addr().ok().map(|a| a.ip().to_string());
    let resultado = (|| -> Result<(), String> {
        let peticion = leer_peticion(&stream)?;
        if peticion.pin.as_deref().unwrap_or("") != pin {
            responder(
                &stream,
                401,
                &json!({"ok": false, "error": "PIN incorrecto"}),
            );
            return Ok(());
        }
        match (peticion.metodo.as_str(), peticion.ruta.as_str()) {
            ("POST", "/api/ping") => {
                registrar_visita(
                    &app,
                    peticion.device.as_deref(),
                    peticion.nombre.as_deref(),
                    peer_ip.clone(),
                );
                let (negocio, punto, punto_id) = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| e.to_string())?;
                    let negocio: String = conn
                        .query_row(
                            "SELECT value FROM app_config WHERE key='business_name'",
                            [],
                            |row| row.get(0),
                        )
                        .unwrap_or_else(|_| "VentaBox Inventario".to_string());
                    let (nid, nombre_punto) = negocio_y_nombre(
                        &conn,
                        peticion.device.as_deref().unwrap_or(""),
                    );
                    (negocio, nombre_punto, nid)
                };
                responder(
                    &stream,
                    200,
                    &json!({
                        "ok": true,
                        "negocio": negocio,
                        "version": env!("CARGO_PKG_VERSION"),
                        // Identidad de punto WiFi de este dispositivo: si el
                        // gerente lo asignó a Mi Cadena, el teléfono lo sabe
                        // inmediatamente tras el ping.
                        "punto": punto,
                        "negocio_id": punto_id,
                    }),
                );
                Ok(())
            }
            ("POST", "/api/ventas") => {
                let lote: LoteWifi = serde_json::from_slice(&peticion.body)
                    .map_err(|e| format!("JSON inválido: {}", e))?;
                // El cuerpo del lote trae la identidad más fiable del emisor.
                let id_lote = lote.dispositivo_id.clone().unwrap_or_default();
                let nombre_lote = lote.dispositivo.clone().unwrap_or_default();
                registrar_visita(
                    &app,
                    Some(if id_lote.trim().is_empty() {
                        "sin-id"
                    } else {
                        id_lote.as_str()
                    }),
                    Some(nombre_lote.as_str()),
                    peer_ip.clone(),
                );
                let resultados = procesar_lote(&app, &lote);
                responder(
                    &stream,
                    200,
                    &json!({
                        "ok": true,
                        "resultados": resultados,
                    }),
                );
                Ok(())
            }
            // El teléfono pide la fotografía completa del inventario/config de
            // la computadora para sincronizar los cambios que hizo el gerente.
            // Si el dispositivo es un punto de venta asignado, la foto es la
            // del inventario de SU negocio (stock, precios y límite propios).
            ("POST", "/api/catalogo") => {
                registrar_visita(
                    &app,
                    peticion.device.as_deref(),
                    peticion.nombre.as_deref(),
                    peer_ip.clone(),
                );
                let (negocio_id, _) = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| e.to_string())?;
                    negocio_y_nombre(&conn, peticion.device.as_deref().unwrap_or(""))
                };
                let catalogo = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| e.to_string())?;
                    construir_catalogo_db(&conn, negocio_id)?
                };
                responder(&stream, 200, &catalogo);
                Ok(())
            }
            _ => {
                responder(
                    &stream,
                    404,
                    &json!({"ok": false, "error": "Endpoint no encontrado"}),
                );
                Ok(())
            }
        }
    })();

    if let Err(e) = resultado {
        responder(&stream, 400, &json!({"ok": false, "error": e}));
    }
}

// ---------------------------------------------------------------------------
// Importación de ventas (computadora)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ItemWifi {
    pub nombre: String,
    pub categoria: Option<String>,
    pub unidad_medida: Option<String>,
    pub cantidad: f64,
    pub precio_unitario: Option<f64>,
    pub precio_costo: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct VentaWifi {
    pub folio: String,
    pub fecha: Option<String>,
    pub dependiente: Option<String>,
    pub modo_pago: Option<String>,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
    pub cliente: Option<String>,
    pub items: Vec<ItemWifi>,
}

#[derive(Debug, Deserialize)]
struct LoteWifi {
    pub dispositivo: Option<String>,
    pub dispositivo_id: Option<String>,
    pub ventas: Vec<VentaWifi>,
}

#[derive(Debug, Serialize)]
struct ResultadoVenta {
    pub folio: String,
    pub ok: bool,
    pub venta_id: Option<i64>,
    pub ya_importada: bool,
    pub aviso: Option<String>,
    pub error: Option<String>,
}

fn procesar_lote(app: &AppHandle, lote: &LoteWifi) -> Vec<ResultadoVenta> {
    let db = app.state::<Database>();
    let dispositivo_id = lote
        .dispositivo_id
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "sin-id".to_string());
    let origen = format!("d:{}", dispositivo_id);
    let dispositivo = lote
        .dispositivo
        .clone()
        .unwrap_or_else(|| dispositivo_id.clone());
    // Punto WiFi: si el dispositivo fue asignado a un negocio de Mi
    // Cadena, sus ventas se importan a ESE negocio (inventario y caja
    // propios) y no a la tienda principal.
    let negocio_id = {
        match db.conn.lock() {
            Ok(conn) => negocio_id_de_dispositivo(&conn, &dispositivo_id),
            Err(_) => 0,
        }
    };

    let mut resultados = Vec::with_capacity(lote.ventas.len());
    for venta in &lote.ventas {
        let resultado = db.with_transaction(|conn| {
            if negocio_id > 0 {
                importar_venta_negocio(conn, &origen, &dispositivo, negocio_id, venta)
            } else {
                importar_venta(conn, &origen, &dispositivo, venta)
            }
        });
        match resultado {
            Ok((id, ya, aviso)) => resultados.push(ResultadoVenta {
                folio: venta.folio.clone(),
                ok: true,
                venta_id: Some(id),
                ya_importada: ya,
                aviso,
                error: None,
            }),
            Err(e) => resultados.push(ResultadoVenta {
                folio: venta.folio.clone(),
                ok: false,
                venta_id: None,
                ya_importada: false,
                aviso: None,
                error: Some(e),
            }),
        }
    }

    // Aviso a la interfaz local: llegó una actualización de ventas por WiFi y
    // el inventario/la caja ya cambiaron, así que las secciones abiertas (punto
    // de venta, caja, historial…) pueden refrescarse al instante sin esperar a
    // que el usuario cambie de sección y vuelva.
    let fallidas = resultados.iter().filter(|r| !r.ok).count();
    let nuevas = resultados
        .iter()
        .filter(|r| r.ok && !r.ya_importada)
        .count();
    let ya_importadas = resultados.iter().filter(|r| r.ok && r.ya_importada).count();
    if nuevas > 0 || ya_importadas > 0 || fallidas > 0 {
        let negocio_nombre = if negocio_id > 0 {
            match db.conn.lock() {
                Ok(conn) => nombre_negocio(&conn, negocio_id),
                Err(_) => None,
            }
        } else {
            None
        };
        emitir(
            app,
            "lan-ventas-recibidas",
            json!({
                "nuevas": nuevas,
                "ya_importadas": ya_importadas,
                "fallidas": fallidas,
                "negocio_id": if negocio_id > 0 { Some(negocio_id) } else { None },
                "negocio": negocio_nombre,
            }),
        );
    }

    resultados
}

fn capitalizar(s: &str) -> String {
    let trimmed = s.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn fecha_valida(fecha: &str) -> Option<String> {
    NaiveDateTime::parse_from_str(fecha, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|_| fecha.to_string())
}

/// Importa una venta del móvil dentro de una transacción; devuelve
/// `(sale_id, ya_importada, aviso)`.
fn importar_venta(
    conn: &rusqlite::Connection,
    origen: &str,
    dispositivo: &str,
    venta: &VentaWifi,
) -> Result<(i64, bool, Option<String>), String> {
    if venta.items.is_empty() {
        return Err("La venta no tiene productos".to_string());
    }
    let folio = venta.folio.trim().to_string();
    if folio.is_empty() {
        return Err("El folio de la venta está vacío".to_string());
    }

    // Idempotencia: si el dispositivo ya envió este folio, no se duplica.
    let ya_importada: Option<i64> = conn
        .query_row(
            "SELECT sale_id FROM wifi_imports WHERE origen=?1 AND folio=?2",
            rusqlite::params![origen, folio],
            |row| row.get(0),
        )
        .ok();
    if let Some(sale_id) = ya_importada {
        return Ok((sale_id, true, None));
    }

    let modo_pago = venta
        .modo_pago
        .clone()
        .unwrap_or_else(|| "efectivo".to_string())
        .trim()
        .to_lowercase();
    let modos_validos = ["efectivo", "transferencia", "mixto", "credito"];
    if !modos_validos.contains(&modo_pago.as_str()) {
        return Err(format!("Modo de pago inválido: {}", modo_pago));
    }
    let cliente = venta.cliente.clone().unwrap_or_default();
    if modo_pago == "credito" && cliente.trim().is_empty() {
        return Err("El cliente es obligatorio para ventas a crédito".to_string());
    }
    let fecha = venta
        .fecha
        .as_deref()
        .and_then(fecha_valida)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d %H:%M:%S").to_string());

    // Resolver productos por nombre; crea los que no existan en la computadora.
    // (product_id, nombre, cantidad, precio_venta, precio_costo, aviso)
    let mut filas: Vec<(i64, String, f64, f64, f64, Option<String>)> = Vec::new();
    for item in &venta.items {
        let cantidad = r2(item.cantidad);
        if !(cantidad > 0.0) {
            return Err(format!("Cantidad inválida para '{}'", item.nombre));
        }
        let nombre_normalizado = capitalizar(&item.nombre);
        if nombre_normalizado.is_empty() {
            return Err("Un ítem de la venta no tiene nombre".to_string());
        }

        let existente: Option<(i64, f64)> = conn
            .query_row(
                "SELECT id, precio_unitario FROM products
                 WHERE LOWER(nombre)=LOWER(?1) AND activo=1 ORDER BY id LIMIT 1",
                rusqlite::params![nombre_normalizado],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();

        let (product_id, costo, mut aviso) = match existente {
            Some((id, costo)) => (id, costo, None),
            None => {
                let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                let categoria = item.categoria.clone().unwrap_or_default();
                let unidad = item
                    .unidad_medida
                    .clone()
                    .filter(|u| !u.trim().is_empty())
                    .unwrap_or_else(|| "Unidades".to_string());
                let costo_item = item.precio_costo.unwrap_or(0.0).max(0.0);
                conn.execute(
                    "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
                     VALUES (?1, '', ?2, ?3, 0, ?4, 0, ?5, ?5)",
                    rusqlite::params![nombre_normalizado, categoria, costo_item, unidad, now],
                )
                .map_err(|e| e.to_string())?;
                let id = conn.last_insert_rowid();
                crate::commands::pricing::registrar_observacion_costo(
                    conn, id, costo_item, cantidad, &now,
                )?;
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        format!(
                            "Producto '{}' creado al importar venta WiFi desde '{}'",
                            nombre_normalizado, dispositivo
                        ),
                        id, cantidad, unidad, now
                    ],
                )
                .map_err(|e| e.to_string())?;
                (
                    id,
                    costo_item,
                    Some(format!(
                        "Producto '{}' creado (no existía)",
                        nombre_normalizado
                    )),
                )
            }
        };

        let (nombre, tiene_stock, precio_tienda): (String, i64, f64) = conn
            .query_row(
                "SELECT p.nombre,
                        (CASE WHEN si.product_id IS NULL THEN 0 ELSE 1 END),
                        COALESCE(si.precio_venta, p.precio_unitario)
                 FROM products p
                 LEFT JOIN store_inventory si ON si.product_id = p.id
                 WHERE p.id=?1",
                rusqlite::params![product_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|e| e.to_string())?;

        let precio_venta = {
            let enviado = item.precio_unitario.unwrap_or(0.0);
            if enviado > 0.0 {
                r2(enviado)
            } else if precio_tienda > 0.0 {
                r2(precio_tienda)
            } else {
                r2(costo)
            }
        };
        let precio_costo = r2(item.precio_costo.unwrap_or(costo).max(0.0));

        if tiene_stock == 0 {
            // Extra: producto nuevo o sin fila de tienda en la computadora; no hay
            // stock que descontar, se avisa para que el gerente lo repase.
            let base = format!("'{}' no tenía stock en la tienda de la computadora", nombre);
            aviso = match aviso {
                Some(previo) if previo != base => Some(format!("{}; {}", previo, base)),
                _ => Some(base),
            };
        } else {
            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id=?3",
                rusqlite::params![cantidad, fecha, product_id],
            )
            .map_err(|e| e.to_string())?;
            // La fila se conserva en 0 para no perder precio/mínimo/unidad.
        }

        filas.push((
            product_id,
            nombre,
            cantidad,
            precio_venta,
            precio_costo,
            aviso,
        ));
    }

    // Totales (recalculados aquí para que computadora y teléfono coincidan).
    let mut total = 0.0;
    for (_, _, cantidad, precio_venta, _, _) in &filas {
        total = r2(total + r2(precio_venta * cantidad));
    }

    let mut monto_transferencia = r2(venta.monto_transferencia.unwrap_or(0.0).max(0.0));
    let mut monto_efectivo = r2(venta.monto_efectivo.unwrap_or(0.0).max(0.0));
    if venta.monto_transferencia.is_some_and(|v| v < 0.0)
        || venta.monto_efectivo.is_some_and(|v| v < 0.0)
    {
        return Err("Los montos de pago no pueden ser negativos".to_string());
    }
    if modo_pago != "credito" && monto_transferencia + monto_efectivo <= 0.005 {
        // Dispositivos viejos enviaban 0/0 aunque el modo sí estaba definido.
        match modo_pago.as_str() {
            "efectivo" => monto_efectivo = total,
            "transferencia" => monto_transferencia = total,
            _ => {}
        }
    }
    if modo_pago != "credito" && (monto_transferencia + monto_efectivo - total).abs() > 0.01 {
        return Err(format!(
            "Los montos de pago ({:.2}) no coinciden con el total ({:.2})",
            monto_transferencia + monto_efectivo,
            total
        ));
    }
    let (estado, monto_t, monto_e) = if modo_pago == "credito" {
        ("pendiente", 0.0, 0.0)
    } else {
        ("completada", monto_transferencia, monto_efectivo)
    };

    let dependiente = venta.dependiente.clone().unwrap_or_default();
    conn.execute(
        "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, created_at, subida_lan)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)",
        rusqlite::params![total, dependiente, modo_pago, monto_t, monto_e, estado, cliente, fecha],
    )
    .map_err(|e| e.to_string())?;
    let sale_id = conn.last_insert_rowid();

    let mut avisos: Vec<String> = Vec::new();
    for (product_id, nombre, cantidad, precio_venta, precio_costo, aviso) in &filas {
        let subtotal = r2(precio_venta * cantidad);
        let ganancia = r2((precio_venta - precio_costo) * cantidad);
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![sale_id, product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia],
        )
        .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('sale', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!(
                    "Venta #{} por WiFi desde '{}': se vendió {}x '{}' (ganancia: ${:.2})",
                    sale_id, dispositivo, cantidad, nombre, ganancia
                ),
                product_id, cantidad, sale_id, fecha
            ],
        )
        .map_err(|e| e.to_string())?;

        if let Some(a) = aviso {
            if !avisos.contains(a) {
                avisos.push(a.clone());
            }
        }
    }

    conn.execute(
        "INSERT INTO wifi_imports (origen, folio, sale_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![origen, folio, sale_id, fecha],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at)
         VALUES ('wifi_import', ?1, ?2)",
        rusqlite::params![
            format!(
                "Importada venta WiFi #{} desde '{}' ({} productos, ${:.2})",
                sale_id,
                dispositivo,
                filas.len(),
                total
            ),
            fecha
        ],
    )
    .map_err(|e| e.to_string())?;

    let aviso = if avisos.is_empty() {
        None
    } else {
        Some(avisos.join("; "))
    };
    Ok((sale_id, false, aviso))
}

/// Importa una venta WiFi a un negocio de Mi Cadena (punto de venta asignado).
///
/// Igual que `importar_venta`, pero el inventario que se descuenta es
/// `negocio_inventory` del punto y la venta queda en `negocio_sales`/_items,
/// así que caja, historial y analítica del punto (y del consolidado de
/// Mi Cadena) la ven de inmediato. La idempotencia vive en
/// `wifi_imports_negocio(origen, folio)` y solo el punto tiene registro:
/// un reenvío no duplica ventas.
fn importar_venta_negocio(
    conn: &rusqlite::Connection,
    origen: &str,
    dispositivo: &str,
    negocio_id: i64,
    venta: &VentaWifi,
) -> Result<(i64, bool, Option<String>), String> {
    let nombre_neg: String = conn
        .query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![negocio_id],
            |row| row.get(0),
        )
        .map_err(|_| format!("El negocio {} no existe o está inactivo", negocio_id))?;
    let punto = format!("punto '{}'", nombre_neg);

    if venta.items.is_empty() {
        return Err("La venta no tiene productos".to_string());
    }
    let folio = venta.folio.trim().to_string();
    if folio.is_empty() {
        return Err("El folio de la venta está vacío".to_string());
    }

    // Idempotencia: si el dispositivo ya envió este folio, no se duplica.
    let ya_importada: Option<i64> = conn
        .query_row(
            "SELECT negocio_sale_id FROM wifi_imports_negocio WHERE origen=?1 AND folio=?2",
            rusqlite::params![origen, folio],
            |row| row.get(0),
        )
        .ok();
    if let Some(sale_id) = ya_importada {
        return Ok((sale_id, true, None));
    }

    let modo_pago = venta
        .modo_pago
        .clone()
        .unwrap_or_else(|| "efectivo".to_string())
        .trim()
        .to_lowercase();
    if !["efectivo", "transferencia", "mixto"].contains(&modo_pago.as_str()) {
        return Err(format!(
            "El punto '{}' no registra ventas a crédito: usa efectivo, transferencia o mixto",
            nombre_neg
        ));
    }
    let fecha = venta
        .fecha
        .as_deref()
        .and_then(fecha_valida)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d %H:%M:%S").to_string());

    // Resolver productos por nombre; crea los que no existan en la computadora.
    // (product_id, nombre, cantidad, precio_venta, precio_costo, aviso)
    let mut filas: Vec<(i64, String, f64, f64, f64, Option<String>)> = Vec::new();
    for item in &venta.items {
        let cantidad = r2(item.cantidad);
        if !(cantidad > 0.0) {
            return Err(format!("Cantidad inválida para '{}'", item.nombre));
        }
        let nombre_normalizado = capitalizar(&item.nombre);
        if nombre_normalizado.is_empty() {
            return Err("Un ítem de la venta no tiene nombre".to_string());
        }

        let existente: Option<(i64, f64)> = conn
            .query_row(
                "SELECT id, precio_unitario FROM products
                 WHERE LOWER(nombre)=LOWER(?1) AND activo=1 ORDER BY id LIMIT 1",
                rusqlite::params![nombre_normalizado],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .ok();

        let (product_id, costo, mut aviso) = match existente {
            Some((id, costo)) => (id, costo, None),
            None => {
                let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                let categoria = item.categoria.clone().unwrap_or_default();
                let unidad = item
                    .unidad_medida
                    .clone()
                    .filter(|u| !u.trim().is_empty())
                    .unwrap_or_else(|| "Unidades".to_string());
                let costo_item = item.precio_costo.unwrap_or(0.0).max(0.0);
                conn.execute(
                    "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
                     VALUES (?1, '', ?2, ?3, 0, ?4, 0, ?5, ?5)",
                    rusqlite::params![nombre_normalizado, categoria, costo_item, unidad, now],
                )
                .map_err(|e| e.to_string())?;
                let id = conn.last_insert_rowid();
                crate::commands::pricing::registrar_observacion_costo(
                    conn, id, costo_item, cantidad, &now,
                )?;
                conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![
                        format!(
                            "Producto '{}' creado al importar venta WiFi desde '{}' ({})",
                            nombre_normalizado, dispositivo, punto
                        ),
                        id, cantidad, unidad, now
                    ],
                )
                .map_err(|e| e.to_string())?;
                (
                    id,
                    costo_item,
                    Some(format!(
                        "Producto '{}' creado (no existía)",
                        nombre_normalizado
                    )),
                )
            }
        };

        // Fila del producto en el inventario del punto (puede no existir).
        let (nombre, tiene_fila, precio_punto, cantidad_punto): (String, i64, f64, f64) = conn
            .query_row(
                "SELECT p.nombre,
                        (CASE WHEN ni.id IS NULL THEN 0 ELSE 1 END),
                        COALESCE(ni.precio_venta, 0),
                        COALESCE(ni.cantidad, 0)
                 FROM products p
                 LEFT JOIN negocio_inventory ni
                        ON ni.product_id = p.id AND ni.negocio_id = ?2
                 WHERE p.id=?1",
                rusqlite::params![product_id, negocio_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(|e| e.to_string())?;

        let precio_venta = {
            let enviado = item.precio_unitario.unwrap_or(0.0);
            if enviado > 0.0 {
                r2(enviado)
            } else if precio_punto > 0.0 {
                r2(precio_punto)
            } else {
                r2(costo)
            }
        };
        let precio_costo = r2(item.precio_costo.unwrap_or(costo).max(0.0));

        if tiene_fila == 0 {
            // Producto sin fila en el punto (nuevo, o nunca transferido).
            // Se crea con stock 0 y se avisa: el gerente repasa la fila.
            conn.execute(
                "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
                 VALUES (?1, ?2, 0, ?3, 0, ?4, ?5)",
                rusqlite::params![
                    negocio_id,
                    product_id,
                    precio_venta,
                    item.unidad_medida
                        .clone()
                        .filter(|u| !u.trim().is_empty())
                        .unwrap_or_else(|| "Unidades".to_string()),
                    fecha
                ],
            )
            .map_err(|e| e.to_string())?;
            let base = format!(
                "'{}' no tenía stock en el {}",
                nombre, punto
            );
            aviso = match aviso {
                Some(previo) if previo != base => Some(format!("{}; {}", previo, base)),
                _ => Some(base),
            };
        } else {
            conn.execute(
                "UPDATE negocio_inventory SET cantidad = cantidad - ?1, updated_at = ?2
                 WHERE negocio_id=?3 AND product_id=?4",
                rusqlite::params![cantidad, fecha, negocio_id, product_id],
            )
            .map_err(|e| e.to_string())?;
            // La fila se conserva (aunque quede 0) para no perder precio/mínimo/unidad.
            let _ = cantidad_punto;
        }

        filas.push((
            product_id,
            nombre,
            cantidad,
            precio_venta,
            precio_costo,
            aviso,
        ));
    }

    // Totales (recalculados aquí para que computadora y teléfono coincidan).
    let mut total = 0.0;
    for (_, _, cantidad, precio_venta, _, _) in &filas {
        total = r2(total + r2(precio_venta * cantidad));
    }

    let mut monto_transferencia = r2(venta.monto_transferencia.unwrap_or(0.0).max(0.0));
    let mut monto_efectivo = r2(venta.monto_efectivo.unwrap_or(0.0).max(0.0));
    if venta.monto_transferencia.is_some_and(|v| v < 0.0)
        || venta.monto_efectivo.is_some_and(|v| v < 0.0)
    {
        return Err("Los montos de pago no pueden ser negativos".to_string());
    }
    if monto_transferencia + monto_efectivo <= 0.005 {
        // Dispositivos viejos enviaban 0/0 aunque el modo sí estaba definido.
        match modo_pago.as_str() {
            "efectivo" => monto_efectivo = total,
            "transferencia" => monto_transferencia = total,
            _ => {}
        }
    }
    if (monto_transferencia + monto_efectivo - total).abs() > 0.01 {
        return Err(format!(
            "Los montos de pago ({:.2}) no coinciden con el total ({:.2})",
            monto_transferencia + monto_efectivo,
            total
        ));
    }

    let dependiente = venta.dependiente.clone().unwrap_or_default();
    let notas = format!("WiFi: {}", dispositivo);
    conn.execute(
        "INSERT INTO negocio_sales (negocio_id, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![negocio_id, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, fecha],
    )
    .map_err(|e| e.to_string())?;
    let sale_id = conn.last_insert_rowid();

    let mut avisos: Vec<String> = Vec::new();
    for (product_id, nombre, cantidad, precio_venta, precio_costo, aviso) in &filas {
        let subtotal = r2(precio_venta * cantidad);
        let ganancia = r2((precio_venta - precio_costo) * cantidad);
        conn.execute(
            "INSERT INTO negocio_sale_items (negocio_sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![sale_id, product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia],
        )
        .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('sale', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!(
                    "Venta #{} por WiFi desde '{}' al {}: se vendió {}x '{}' (ganancia: ${:.2})",
                    sale_id, dispositivo, punto, cantidad, nombre, ganancia
                ),
                product_id, cantidad, sale_id, fecha
            ],
        )
        .map_err(|e| e.to_string())?;

        if let Some(a) = aviso {
            if !avisos.contains(a) {
                avisos.push(a.clone());
            }
        }
    }

    conn.execute(
        "INSERT INTO wifi_imports_negocio (origen, folio, negocio_sale_id, created_at) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![origen, folio, sale_id, fecha],
    )
    .map_err(|e| e.to_string())?;

    conn.execute(
        "INSERT INTO movements (tipo, descripcion, created_at)
         VALUES ('wifi_import', ?1, ?2)",
        rusqlite::params![
            format!(
                "Importada venta WiFi #{} desde '{}' al {} ({} productos, ${:.2})",
                sale_id,
                dispositivo,
                punto,
                filas.len(),
                total
            ),
            fecha
        ],
    )
    .map_err(|e| e.to_string())?;

    let aviso = if avisos.is_empty() {
        None
    } else {
        Some(avisos.join("; "))
    };
    Ok((sale_id, false, aviso))
}

// ---------------------------------------------------------------------------
// Catálogo de la computadora (PC → teléfono)
// ---------------------------------------------------------------------------

/// Fotografía completa del inventario y la configuración de la computadora
/// para un dispositivo.
///
/// - `negocio_id = 0` (tienda principal): incluye los productos activos con su
///   fila de tienda (cantidad, precio de venta y stock mínimo) y los productos
///   eliminados (para que el teléfono los desactive). Los productos eliminados
///   que el teléfono no conoce simplemente se ignoran: no se crean productos
///   muertos a partir de esta foto.
/// - `negocio_id > 0` (punto de venta asignado): la foto es la del INVENTARIO
///   de ese negocio en Mi Cadena (cantidad, precio de venta y stock mínimo de
///   `negocio_inventory`), y el límite de transferencia es el del punto
///   (`negocio_config`), con el nombre del punto como encabezado.
///
/// El teléfono aplica la foto igual en ambos casos sobre su base local; de
/// este modo cada punto queda con el catálogo que le corresponde y el
/// teléfono no ve inventario ajeno.
fn construir_catalogo_db(conn: &rusqlite::Connection, negocio_id: i64) -> Result<Value, String> {
    let (nombre_punto, limite_transferencia, sql_inventario): (String, i64, String) =
        if negocio_id == 0 {
            let nombre: String = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='business_name'",
                    [],
                    |row| row.get(0),
                )
                .unwrap_or_else(|_| "VentaBox".to_string());
            let limite: i64 = conn
                .query_row(
                    "SELECT value FROM app_config WHERE key='transferencia_limite'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .ok()
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            (
                nombre,
                limite,
                "SELECT p.nombre, COALESCE(p.descripcion,''), COALESCE(p.categoria,''),
                        COALESCE(p.unidad_medida,'Unidades'), p.precio_unitario,
                        COALESCE(p.stock_minimo,0), p.activo,
                        si.cantidad, COALESCE(si.precio_venta, 0), COALESCE(si.stock_minimo,0)
                 FROM products p
                 LEFT JOIN store_inventory si ON si.product_id = p.id
                 WHERE p.activo = 1
                    OR (p.activo = 0 AND si.id IS NOT NULL)
                    OR (p.activo = 0 AND p.updated_at >= datetime('now', 'localtime', '-365 days'))
                 ORDER BY p.nombre COLLATE NOCASE"
                    .to_string(),
            )
        } else {
            // Punto de venta: sólo los productos con fila en ese negocio y
            // productos eliminados de la central que el teléfono pudiese tener.
            let nombre: String = conn
                .query_row(
                    "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
                    rusqlite::params![negocio_id],
                    |row| row.get(0),
                )
                .map_err(|_| format!("El negocio {} no existe o está inactivo", negocio_id))?;
            let limite: f64 = conn
                .query_row(
                    "SELECT COALESCE(limite_transferencia,0) FROM negocio_config WHERE negocio_id=?1",
                    rusqlite::params![negocio_id],
                    |row| row.get(0),
                )
                .unwrap_or(0.0);
            (
                nombre,
                r2(limite) as i64,
                "SELECT p.nombre, COALESCE(p.descripcion,''), COALESCE(p.categoria,''),
                        COALESCE(p.unidad_medida,'Unidades'), p.precio_unitario,
                        COALESCE(p.stock_minimo,0), p.activo,
                        ni.cantidad, COALESCE(ni.precio_venta, 0), COALESCE(ni.stock_minimo,0)
                 FROM negocio_inventory ni
                 JOIN products p ON p.id = ni.product_id
                 WHERE ni.negocio_id = ?1
                    AND (p.activo = 1 OR ni.id IS NOT NULL)
                 ORDER BY p.nombre COLLATE NOCASE"
                    .to_string(),
            )
        };

    let mut stmt = conn.prepare(&sql_inventario).map_err(|e| e.to_string())?;
    let mut productos: Vec<Value> = Vec::new();
    // (nombre, descripcion, categoria, unidad_medida, costo, stock_minimo,
    //  activo, inventario_cantidad, inventario_precio_venta, inventario_minimo)
    let leer_fila = |row: &rusqlite::Row<'_>| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, f64>(4)?,
            row.get::<_, f64>(5)?,
            row.get::<_, i64>(6)?,
            row.get::<_, Option<f64>>(7)?,
            row.get::<_, f64>(8)?,
            row.get::<_, f64>(9)?,
        ))
    };
    let filas = if negocio_id == 0 {
        stmt.query_map([], leer_fila)
            .map_err(|e| e.to_string())?
    } else {
        stmt.query_map(rusqlite::params![negocio_id], leer_fila)
            .map_err(|e| e.to_string())?
    };
    for f in filas.filter_map(|f| f.ok()) {
        let inventario = f.7.map(|cantidad| {
            json!({
                "cantidad": r2(cantidad),
                "precio_venta": r2(f.8),
                "stock_minimo": r2(f.9),
            })
        });
        productos.push(json!({
            "nombre": f.0,
            "descripcion": f.1,
            "categoria": f.2,
            "unidad_medida": f.3,
            "precio_costo": r2(f.4),
            "stock_minimo": r2(f.5),
            "activo": f.6 != 0,
            "tienda": inventario,
        }));
    }

    Ok(json!({
        "ok": true,
        "negocio": nombre_punto,
        "version": env!("CARGO_PKG_VERSION"),
        "generado": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "config": { "limite_transferencia": limite_transferencia },
        "productos": productos,
    }))
}

// ---------------------------------------------------------------------------
// Cliente HTTP (móvil o cualquier equipo emisor)
// ---------------------------------------------------------------------------

const TIMEOUT_CONEXION: Duration = Duration::from_secs(6);
const TIMEOUT_ENVIO: Duration = Duration::from_secs(90);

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
            let cuerpo = resp.into_string().unwrap_or_default();
            if let Ok(v) = serde_json::from_str::<Value>(&cuerpo) {
                if let Some(err) = v.get("error").and_then(|e| e.as_str()) {
                    return format!("El servidor respondió {} : {}", code, err);
                }
            }
            format!("El servidor respondió con error {}", code)
        }
        otro => format!("No se pudo conectar: {}", otro),
    })?;
    let texto = response
        .into_string()
        .map_err(|e| format!("Respuesta ilegible: {}", e))?;
    serde_json::from_str::<Value>(&texto)
        .map_err(|e| format!("La respuesta no es JSON válido: {}", e))
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ServidorDestino {
    pub ip: String,
    pub puerto: u16,
    pub pin: String,
}

fn validar_destino(destino: &ServidorDestino) -> Result<(), String> {
    if destino.ip.trim().is_empty() {
        return Err("La IP del servidor está vacía".to_string());
    }
    if destino.puerto == 0 {
        return Err("El puerto es inválido".to_string());
    }
    if destino.pin.trim().is_empty() {
        return Err("El PIN está vacío".to_string());
    }
    Ok(())
}

fn guardar_destino(conn: &rusqlite::Connection, destino: &ServidorDestino) -> Result<(), String> {
    let destino = ServidorDestino {
        ip: destino.ip.trim().to_string(),
        puerto: destino.puerto,
        pin: destino.pin.trim().to_string(),
    };
    validar_destino(&destino)?;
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
}

#[tauri::command]
pub fn lan_guardar_servidor(db: State<Database>, destino: ServidorDestino) -> Result<(), String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    guardar_destino(&conn, &destino)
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
    validar_destino(destino)?;
    let url = format!("http://{}:{}/api/ping", destino.ip.trim(), destino.puerto);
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

#[tauri::command]
pub fn lan_probar_conexion(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<PingResultado, String> {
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
    recoger_pendientes(&db)
}

#[derive(Debug, Serialize)]
pub struct EnvioResultado {
    pub enviadas: usize,
    pub fallidas: usize,
    pub ya_importadas: usize,
    pub detalles: Vec<String>,
}

#[tauri::command]
pub fn lan_enviar_ventas(
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<EnvioResultado, String> {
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
    validar_destino(&destino)?;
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

    let url = format!("http://{}:{}/api/ventas", destino.ip.trim(), destino.puerto);
    let respuesta = http_post_json(&url, destino.pin.trim(), &payload, &extras)?;
    let resultados = respuesta
        .get("resultados")
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();

    let mut enviadas = 0usize;
    let mut fallidas = 0usize;
    let mut ya_importadas = 0usize;
    let mut detalles: Vec<String> = Vec::new();

    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        for resultado in &resultados {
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
                detalles.push(format!("Venta #{} falló: {}", id, error));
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
    }

    Ok(EnvioResultado {
        enviadas,
        fallidas,
        ya_importadas,
        detalles,
    })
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
    #[serde(default)]
    config: Option<CatalogoConfig>,
    #[serde(default)]
    productos: Vec<CatalogoProducto>,
}

/// Resumen de una sincronización PC → teléfono.
#[derive(Debug, Default, Serialize)]
pub struct SincroResultado {
    pub ventas_enviadas: usize,
    pub ventas_fallidas: usize,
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
fn aplicar_catalogo(
    conn: &rusqlite::Connection,
    catalogo: &CatalogoRespuesta,
    ahora: &str,
) -> Result<SincroResultado, String> {
    crate::commands::history::capturar_inicio_dia(conn)?;
    let mut res = SincroResultado::default();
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
                        tienda,
                        ahora,
                        &mut res,
                    )?;
                }
            }
            Some((id, activo_local, costo_local)) => {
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
                            tienda,
                            ahora,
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
    if !catalogo.productos.is_empty() {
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
/// Solo aplica cuando la computadora tiene fila de tienda para el producto;
/// si no, se respeta el stock local (la computadora no maneja ese producto en
/// tienda y no es autoridad sobre él).
fn aplicar_stock_catalogo(
    conn: &rusqlite::Connection,
    product_id: i64,
    nombre_normalizado: &str,
    producto: &CatalogoProducto,
    tienda: &CatalogoTienda,
    ahora: &str,
    res: &mut SincroResultado,
) -> Result<(), String> {
    let cantidad = r2(tienda.cantidad.max(0.0));
    let stock_minimo = r2(tienda.stock_minimo.max(0.0));
    let costo = r2(producto.precio_costo.max(0.0));
    let precio_venta = if tienda.precio_venta > 0.0 {
        r2(tienda.precio_venta)
    } else if costo > 0.0 {
        costo
    } else {
        return Ok(()); // sin precio ni costo confiables: nada que aplicar
    };

    let existente: Option<(i64, f64, f64, f64)> = conn
        .query_row(
            "SELECT id, cantidad, COALESCE(precio_venta, 0), COALESCE(stock_minimo, 0)
             FROM store_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .ok();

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
            if cantidad <= 0.0 {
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
    validar_destino(&destino)?;

    // 1) Primero van las ventas pendientes: así la computadora ya descuntó de
    //    su stock lo vendido en el teléfono y el catálogo que baja no puede
    //    "revivir" mercancía ya vendida.
    let envio = enviar_ventas_interno(db, &destino)
        .map_err(|e| format!("No se pudo sincronizar (falló el envío de ventas): {}", e))?;

    // 2) Descarga del catálogo de la computadora.
    let url = format!(
        "http://{}:{}/api/catalogo",
        destino.ip.trim(),
        destino.puerto
    );
    let extras = encabezados_dispositivo(db);
    let respuesta = http_post_json(&url, destino.pin.trim(), &json!({}), &extras)?;
    if !respuesta
        .get("ok")
        .and_then(|o| o.as_bool())
        .unwrap_or(false)
    {
        return Err("La computadora no respondió con su catálogo".to_string());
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

#[tauri::command]
pub fn lan_sincronizar_catalogo(
    app: AppHandle,
    db: State<Database>,
    destino: ServidorDestino,
) -> Result<SincroResultado, String> {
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
                if aviso.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                    continue;
                }
                let puerto = aviso.get("puerto").and_then(|p| p.as_u64()).unwrap_or(0) as u16;
                if puerto == 0 {
                    continue;
                }
                let ip = src.ip().to_string();
                if encontrados.iter().any(|s| s.ip == ip && s.puerto == puerto) {
                    continue;
                }
                encontrados.push(ServidorDescubierto {
                    ip,
                    puerto,
                    pin: aviso
                        .get("pin")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    negocio: aviso
                        .get("negocio")
                        .and_then(|v| v.as_str())
                        .unwrap_or("VentaBox")
                        .to_string(),
                });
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

#[tauri::command]
pub fn lan_descubrir_servidor(
    duracion_ms: Option<u64>,
) -> Result<Vec<ServidorDescubierto>, String> {
    Ok(descubrir_servidores(duracion_ms.unwrap_or(1500)))
}

#[tauri::command]
pub fn lan_dispositivos_conectados(
    db: State<Database>,
    state: State<LanServerState>,
) -> Result<Vec<DispositivoVisto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let memoria = state
        .dispositivos
        .lock()
        .map(|g| {
            g.iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<MemoriaDispositivos>()
        })
        .unwrap_or_default();
    Ok(listar_puntos_interno(&conn, &memoria))
}

// ---------------------------------------------------------------------------
// Puntos de venta WiFi (asignación a negocios de Mi Cadena)
// ---------------------------------------------------------------------------

pub type MemoriaDispositivos = HashMap<String, DispositivoVisto>;

/// Lista de puntos WiFi = union de `wifi_puntos` (persistente, sobrevive al
/// reinicio) y de los dispositivos vistos en esta sesión. Se entrega en la
/// misma forma que los dispositivos (`DispositivoVisto`) para no duplicar
/// tipos en la UI; los campos añadidos traen negocio/segundos.
///
/// Orden: primero los en línea (contacto < `EN_LINEA_SEGUNDOS` s), luego por
/// último contacto descendente.
fn listar_puntos_interno(
    conn: &rusqlite::Connection,
    memoria: &MemoriaDispositivos,
) -> Vec<DispositivoVisto> {
    use std::collections::BTreeMap;
    let mut por_id: BTreeMap<String, DispositivoVisto> = BTreeMap::new();

    // 1. Base persistente (con la asignación ya resuelta por el JOIN).
    if let Ok(mut stmt) = conn.prepare(
        "SELECT wp.dispositivo_id, wp.nombre, wp.nombre_equipo, wp.ip,
                wp.ultima_conexion, wp.veces, wp.negocio_id, n.nombre
         FROM wifi_puntos wp
         LEFT JOIN negocios n ON n.id = wp.negocio_id",
    ) {
        if let Ok(rows) = stmt.query_map([], |row| {
            let alias: String = row.get(1)?;
            let reportado: String = row.get(2)?;
            let nombre_neg: Option<String> = row.get::<_, Option<String>>(7)?;
            Ok(DispositivoVisto {
                id: row.get(0)?,
                nombre: if alias.trim().is_empty() { reportado } else { alias },
                ip: row.get(3)?,
                ultima_conexion: row.get(4)?,
                veces: row.get::<_, i64>(5).unwrap_or(0).max(0) as u64,
                primera: false,
                negocio_id: row.get::<_, Option<i64>>(6)?,
                negocio_nombre: nombre_neg.filter(|n| !n.trim().is_empty()),
                segundos_sin_contacto: None,
            })
        }) {
            for d in rows.filter_map(|r| r.ok()) {
                por_id.insert(d.id.clone(), d);
            }
        }
    }

    // 2. Sesión en curso: mezcla IP/último contacto/veces/nombre reportado.
    for (clave, d) in memoria {
        let entrada = por_id
            .entry(clave.clone())
            .or_insert_with(|| DispositivoVisto {
                id: clave.clone(),
                nombre: String::new(),
                ip: String::new(),
                ultima_conexion: String::new(),
                veces: 0,
                primera: false,
                negocio_id: None,
                negocio_nombre: None,
                segundos_sin_contacto: None,
            });
        if d.ultima_conexion >= entrada.ultima_conexion {
            entrada.ultima_conexion = d.ultima_conexion.clone();
            entrada.segundos_sin_contacto = d.segundos_sin_contacto.clone();
        }
        entrada.veces = entrada.veces.max(d.veces);
        if !d.ip.trim().is_empty() {
            entrada.ip = d.ip.clone();
        }
        // Si la fila persistente no tiene nombre (ni alias ni equipo), la
        // sesión lo aporta ahora.
        if entrada.nombre.trim().is_empty() && !d.nombre.trim().is_empty() {
            entrada.nombre = d.nombre.clone();
        }
        entrada.primera = d.primera;
    }

    // 3. Resolución de asignación (para los que entraron sólo de memoria) y
    //    cálculo de la frescura del contacto.
    let mut lista: Vec<DispositivoVisto> = por_id.into_values().collect();
    for d in &mut lista {
        let (nid, nn) = negocio_y_nombre(conn, &d.id);
        d.negocio_id = if nid > 0 { Some(nid) } else { None };
        d.negocio_nombre = nn;
        d.segundos_sin_contacto = segundos_desde(&d.ultima_conexion);
    }

    lista.sort_by(|a, b| {
        let en_a = a
            .segundos_sin_contacto
            .map(|s| s <= EN_LINEA_SEGUNDOS)
            .unwrap_or(false);
        let en_b = b
            .segundos_sin_contacto
            .map(|s| s <= EN_LINEA_SEGUNDOS)
            .unwrap_or(false);
        match (en_b, en_a) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => b.ultima_conexion.cmp(&a.ultima_conexion),
        }
    });
    // La marca `primera` es efímera de la sesión; la UI ya la consumió al
    // recibirse el evento y aquí no debe repetir toasts.
    for d in &mut lista {
        d.primera = false;
    }
    lista
}

#[tauri::command]
pub fn lan_listar_puntos(
    db: State<Database>,
    state: State<LanServerState>,
) -> Result<Vec<DispositivoVisto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let memoria = state
        .dispositivos
        .lock()
        .map(|g| {
            g.iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<MemoriaDispositivos>()
        })
        .unwrap_or_default();
    Ok(listar_puntos_interno(&conn, &memoria))
}

/// Asigna (o reasigna) un dispositivo WiFi a un negocio de Mi Cadena, con
/// alias opcional. `negocio_id: None` o `0` = tienda principal (se quita la
/// asignación). Idempotente.
#[tauri::command]
pub fn lan_asignar_punto(
    app: AppHandle,
    db: State<Database>,
    dispositivo_id: String,
    negocio_id: Option<i64>,
    alias: Option<String>,
) -> Result<(), String> {
    let device = dispositivo_id.trim().to_string();
    if device.is_empty() || device == "sin-id" {
        return Err("El dispositivo no envió su identificador".to_string());
    }
    // Sanitizar negocio: 0/None = tienda principal; un negocio inexistente o
    // inactivo se rechaza (evita asignaciones muertas).
    let nid = negocio_id.filter(|n| *n > 0);
    if let Some(n) = nid {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let existe: Option<i64> = conn
            .query_row(
                "SELECT id FROM negocios WHERE id=?1 AND activo=1",
                rusqlite::params![n],
                |row| row.get(0),
            )
            .ok();
        if existe.is_none() {
            return Err(format!("El negocio {} no existe o está inactivo", n));
        }
    }

    let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let alias_limpio = alias.map(|a| a.trim().to_string()).unwrap_or_default();
    let bandera_negocio = if nid.is_some() { "si" } else { "no" };

    {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO wifi_puntos
                (dispositivo_id, negocio_id, nombre, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(dispositivo_id) DO UPDATE SET
                negocio_id = CASE WHEN ?5 = 'si' THEN ?6 ELSE NULL END,
                nombre = CASE WHEN ?7 != '' THEN ?7 ELSE nombre END",
            rusqlite::params![
                device,
                nid,
                alias_limpio,
                ahora,
                bandera_negocio,
                nid,
                alias_limpio,
            ],
        )
        .map_err(|e| e.to_string())?;
    }

    let negocio_final: Option<i64> = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        conn.query_row(
            "SELECT negocio_id FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
            |row| row.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten()
        .filter(|n| *n > 0)
    };
    emitir(
        &app,
        "lan-punto-asignado",
        json!({ "dispositivo_id": device, "negocio_id": negocio_final }),
    );
    Ok(())
}

/// Olvida un punto WiFi: borra su registro (y su asignación) de la computadora.
#[tauri::command]
pub fn lan_eliminar_punto(
    app: AppHandle,
    db: State<Database>,
    state: State<LanServerState>,
    dispositivo_id: String,
) -> Result<bool, String> {
    let device = dispositivo_id.trim().to_string();
    if device.is_empty() {
        return Err("Falta el identificador del dispositivo".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let n = conn
        .execute(
            "DELETE FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
        )
        .map_err(|e| e.to_string())?;
    drop(conn);
    state.quitar_dispositivo(&device);
    emitir(
        &app,
        "lan-punto-asignado",
        json!({ "dispositivo_id": device, "negocio_id": null }),
    );
    Ok(n > 0)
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
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    Ok(leer_auto(&conn))
}

#[tauri::command]
pub fn lan_guardar_auto(db: State<Database>, config: AutoEnvioConfig) -> Result<(), String> {
    if !(1..=1440).contains(&config.intervalo) {
        return Err("El intervalo debe estar entre 1 y 1440 minutos".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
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
                let aviso = servidores[0].clone();
                let destino = ServidorDestino {
                    ip: aviso.ip.clone(),
                    puerto: aviso.puerto,
                    pin: aviso.pin.clone(),
                };
                {
                    let db = app.state::<Database>();
                    if let Ok(conn) = db.conn.lock() {
                        let _ = guardar_destino(&conn, &destino);
                    };
                }
                emitir(
                    &app,
                    "lan-servidor-encontrado",
                    json!({
                        "ip": aviso.ip,
                        "puerto": aviso.puerto,
                        "pin": aviso.pin,
                        "negocio": aviso.negocio,
                    }),
                );
                destino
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use std::fs;

    fn venta_wifi(folio: &str, items: Vec<(&str, f64, f64, f64)>) -> VentaWifi {
        VentaWifi {
            folio: folio.to_string(),
            fecha: Some("2026-10-20 14:30:00".to_string()),
            dependiente: Some("Ana".to_string()),
            modo_pago: Some("efectivo".to_string()),
            monto_transferencia: Some(0.0),
            monto_efectivo: None,
            cliente: None,
            items: items
                .into_iter()
                .map(|(nombre, cantidad, precio, costo)| ItemWifi {
                    nombre: nombre.to_string(),
                    categoria: None,
                    unidad_medida: Some("Unidades".to_string()),
                    cantidad,
                    precio_unitario: Some(precio),
                    precio_costo: Some(costo),
                })
                .collect(),
        }
    }

    #[test]
    fn importa_venta_descuenta_stock_y_es_idempotente() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "p", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        // Producto con stock en tienda (costo 10, venta 15, stock 5).
        {
            let conn = db.conn.lock().unwrap();
            let now = "2026-10-20 10:00:00";
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, created_at, updated_at)
                 VALUES ('Arroz 5kg', 10.0, 3, 'Unidades', ?1, ?1)",
                [now],
            )
            .unwrap();
            let pid = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 5, 0, 15.0, 'Unidades', ?2, '')",
                rusqlite::params![pid, now],
            )
            .unwrap();
        }

        // Importa la venta del teléfono: 2x Arroz 5kg.
        let venta = venta_wifi("7", vec![("Arroz 5kg", 2.0, 15.0, 10.0)]);
        let resultado = {
            let conn = db.conn.lock().unwrap();
            importar_venta(&conn, "d:test-device", "Mi Teléfono", &venta)
        };
        let (sale_id, ya, _aviso) = resultado.unwrap();
        assert!(!ya);
        assert!(sale_id > 0);

        {
            let conn = db.conn.lock().unwrap();
            let sale_items: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sale_items WHERE sale_id=?1",
                    [sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(sale_items, 1);
            let movs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo='sale' AND referencia_id=?1",
                    [sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movs, 1);
            let stock: f64 = conn
                .query_row(
                    "SELECT si.cantidad FROM store_inventory si JOIN sale_items s2
                     ON s2.product_id = si.product_id WHERE s2.sale_id=?1",
                    [sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((stock - 3.0).abs() < 0.01, "stock tras venta: {}", stock);
        }

        // Reintentar el mismo folio no duplica la venta.
        let venta_reintento = venta_wifi("7", vec![("Arroz 5kg", 2.0, 15.0, 10.0)]);
        let resultado2 = {
            let conn = db.conn.lock().unwrap();
            importar_venta(&conn, "d:test-device", "Mi Teléfono", &venta_reintento)
        };
        let (sale_id2, ya2, _) = resultado2.unwrap();
        assert!(ya2);
        assert_eq!(sale_id, sale_id2);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn importa_producto_desconocido_y_lo_crea() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "n", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let venta = venta_wifi(
            "9",
            vec![
                ("Producto Solo En El Celular", 1.0, 25.0, 12.0),
                ("Pan Dulce", 3.0, 8.0, 4.5),
            ],
        );
        let resultado = {
            let conn = db.conn.lock().unwrap();
            importar_venta(&conn, "d:device2", "Celular 2", &venta)
        };
        let (sale_id, ya, aviso) = resultado.unwrap();
        assert!(!ya);
        assert!(aviso.is_some(), "debe avisar productos creados/sin stock");

        {
            let conn = db.conn.lock().unwrap();
            let creados: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM products WHERE nombre IN ('Producto Solo En El Celular', 'Pan Dulce')",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(creados, 2);
            let total: f64 = conn
                .query_row("SELECT total FROM sales WHERE id=?1", [sale_id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert!((total - 49.0).abs() < 0.01, "total: {}", total);
        }

        fs::remove_dir_all(&dir).ok();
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

    fn negocio_hijo(conn: &rusqlite::Connection, nombre: &str) -> i64 {
        let now = "2026-10-20 10:00:00";
        conn.execute(
            "INSERT INTO negocios (nombre, descripcion, activo, created_at) VALUES (?1, '', 1, ?2)",
            rusqlite::params![nombre, now],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn producto_negocio(
        conn: &rusqlite::Connection,
        negocio_id: i64,
        nombre: &str,
        costo: f64,
        cantidad: f64,
        precio_venta: f64,
    ) -> i64 {
        let now = "2026-10-20 10:00:00";
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, created_at, updated_at)
             VALUES (?1, ?2, 0, 'Unidades', ?3, ?3)",
            rusqlite::params![nombre, costo, now],
        )
        .unwrap();
        let pid = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, 'Unidades', ?5)",
            rusqlite::params![negocio_id, pid, cantidad, precio_venta, now],
        )
        .unwrap();
        pid
    }

    #[test]
    fn importa_venta_al_negocio_asignado_y_es_idempotente() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "q", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let negocio_id;
        let pid;
        {
            let conn = db.conn.lock().unwrap();
            negocio_id = negocio_hijo(&conn, "Punto Céntrico");
            pid = producto_negocio(&conn, negocio_id, "Refresco 600ml", 10.0, 5.0, 15.0);
        }

        let venta = venta_wifi("11", vec![("Refresco 600ml", 2.0, 15.0, 10.0)]);
        let (sale_id, ya, aviso) = {
            let conn = db.conn.lock().unwrap();
            importar_venta_negocio(&conn, "d:punto1", "Teléfono Punto", negocio_id, &venta)
        }
        .unwrap();
        assert!(!ya);
        assert!(aviso.is_none(), "sin avisos: {}", aviso.unwrap_or_default());

        {
            let conn = db.conn.lock().unwrap();

            // La venta vive en negocio_sales, NO en sales.
            let (total, negocio, notas): (f64, i64, String) = conn
                .query_row(
                    "SELECT total, negocio_id, notas FROM negocio_sales WHERE id=?1",
                    [sale_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert!((total - 30.0).abs() < 0.01, "total: {}", total);
            assert_eq!(negocio, negocio_id);
            assert!(notas.contains("WiFi"), "notas: {}", notas);

            let en_sales: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales WHERE id=?1", [sale_id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(en_sales, 0, "no debe tocar sales de la tienda central");

            // El stock del punto queda en 3; la tienda central no cambia.
            let stock: f64 = conn
                .query_row(
                    "SELECT cantidad FROM negocio_inventory WHERE negocio_id=?1 AND product_id=?2",
                    rusqlite::params![negocio_id, pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((stock - 3.0).abs() < 0.01, "stock punto: {}", stock);
        }

        // Idempotencia propia del punto.
        let (sale_id2, ya2, _) = {
            let conn = db.conn.lock().unwrap();
            importar_venta_negocio(&conn, "d:punto1", "Teléfono Punto", negocio_id, &venta)
        }
        .unwrap();
        assert!(ya2);
        assert_eq!(sale_id, sale_id2);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn importa_venta_clasica_no_afecta_negocio() {
        // La tienda central (id 0) sigue en sales/store_inventory aunque otra
        // venta del mismo origen vaya al punto.
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "r", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let negocio_id;
        let pid;
        {
            let conn = db.conn.lock().unwrap();
            negocio_id = negocio_hijo(&conn, "Punto A");
            pid = producto_negocio(&conn, negocio_id, "Manzanas 1kg", 5.0, 10.0, 8.0);
            // También stock central del mismo producto.
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 4, 0, 8.0, 'Unidades', '2026-10-20 10:00:00', '')",
                rusqlite::params![pid],
            )
            .unwrap();
        }

        let venta = venta_wifi("12", vec![("Manzanas 1kg", 1.0, 8.0, 5.0)]);
        let (sale_central, _, _) = {
            let conn = db.conn.lock().unwrap();
            importar_venta(&conn, "d:otra", "Tel. Central", &venta)
        }
        .unwrap();
        let (sale_negocio, _, _) = {
            let conn = db.conn.lock().unwrap();
            importar_venta_negocio(&conn, "d:otra", "Tel. Central", negocio_id, &venta)
        }
        .unwrap();

        {
            let conn = db.conn.lock().unwrap();
            let (stock_central, stock_negocio): (f64, f64) = conn
                .query_row(
                    "SELECT (SELECT cantidad FROM store_inventory WHERE product_id=?1),
                            (SELECT cantidad FROM negocio_inventory WHERE negocio_id=?2 AND product_id=?1)",
                    rusqlite::params![pid, negocio_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert!((stock_central - 3.0).abs() < 0.01, "central: {}", stock_central);
            assert!(
                (stock_negocio - 9.0).abs() < 0.01,
                "negocio: {}",
                stock_negocio
            );
            let _ = sale_central;
        }
        let _ = sale_negocio;

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn importar_credito_al_negocio_se_rechaza() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "c", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let negocio_id;
        {
            let conn = db.conn.lock().unwrap();
            negocio_id = negocio_hijo(&conn, "Punto B");
            producto_negocio(&conn, negocio_id, "Galletas 100g", 3.0, 20.0, 6.0);
        }

        let mut venta = venta_wifi("13", vec![("Galletas 100g", 1.0, 6.0, 3.0)]);
        venta.modo_pago = Some("credito".to_string());
        venta.cliente = Some("Luis".to_string());
        let res = {
            let conn = db.conn.lock().unwrap();
            importar_venta_negocio(&conn, "d:punto2", "Tel. B", negocio_id, &venta)
        };
        assert!(res.is_err(), "crédito debe rechazarse en negocios");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn catalogo_del_punto_trae_solo_su_negocio() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "k", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let negocio_id;
        let otro;
        {
            let conn = db.conn.lock().unwrap();
            negocio_id = negocio_hijo(&conn, "Punto Bandera");
            let _ = producto_negocio(&conn, negocio_id, "Sopa 250g", 4.0, 12.0, 7.0);
            otro = negocio_hijo(&conn, "Otro Punto");
            let _ = producto_negocio(&conn, otro, "Solo De Otro Punto", 1.0, 3.0, 5.0);
            // Límite de transferencia propio del punto.
            conn.execute(
                "INSERT INTO negocio_config (negocio_id, limite_transferencia, updated_at)
                 VALUES (?1, 500.0, '2026-10-20 10:00:00')",
                rusqlite::params![negocio_id],
            )
            .unwrap();
        }

        let catalogo = {
            let conn = db.conn.lock().unwrap();
            construir_catalogo_db(&conn, negocio_id).unwrap()
        };
        assert_eq!(catalogo.get("negocio").and_then(|n| n.as_str()), Some("Punto Bandera"));
        assert_eq!(
            catalogo
                .get("config")
                .and_then(|c| c.get("limite_transferencia"))
                .and_then(|l| l.as_i64()),
            Some(500)
        );
        let productos = catalogo.get("productos").and_then(|p| p.as_array()).unwrap();
        assert_eq!(productos.len(), 1, "solo el producto del punto");
        assert_eq!(productos[0].get("nombre").and_then(|n| n.as_str()), Some("Sopa 250g"));
        let tienda = productos[0].get("tienda").unwrap();
        assert!(
            (tienda.get("cantidad").and_then(|c| c.as_f64()).unwrap() - 12.0).abs() < 0.01,
            "stock del punto en la foto: {:?}",
            tienda
        );

        // Catálogo de la principal sigue intacto por negocio 0.
        let central = {
            let conn = db.conn.lock().unwrap();
            construir_catalogo_db(&conn, 0).unwrap()
        };
        assert_eq!(
            central.get("negocio").and_then(|n| n.as_str()),
            Some("VentaBox")
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn asignacion_y_listado_de_puntos() {
        let dir = std::env::temp_dir().join(format!("vb_lan_{}_{}", "a", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();

        let negocio_id;
        {
            let conn = db.conn.lock().unwrap();
            negocio_id = negocio_hijo(&conn, "Punto Vanguardia");

            // Asignación guardada (simulando lan_asignar_punto sobre la BD).
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, negocio_id, nombre, nombre_equipo, ip, ultima_conexion, veces, created_at)
                 VALUES ('dev-1', ?1, 'Cachuelo', 'VentaBox', '192.168.43.10', '2026-10-01 09:00:00', 5, '2026-10-01 09:00:00')",
                rusqlite::params![negocio_id],
            )
            .unwrap();

            // Resolución directa.
            assert_eq!(negocio_id_de_dispositivo(&conn, "dev-1"), negocio_id);
            assert_eq!(negocio_id_de_dispositivo(&conn, "dev-x"), 0);
            assert_eq!(negocio_id_de_dispositivo(&conn, ""), 0);

            // Punto sólo de sesión (sin fila persistente): entra por memoria.
            let mut memoria = MemoriaDispositivos::new();
            memoria.insert(
                "dev-1".to_string(),
                DispositivoVisto {
                    id: "dev-1".to_string(),
                    nombre: "Cachuelo".to_string(),
                    ip: "192.168.43.10".to_string(),
                    ultima_conexion: "2026-10-26 12:00:00".to_string(),
                    veces: 9,
                    primera: false,
                    negocio_id: None,
                    negocio_nombre: None,
                    segundos_sin_contacto: None,
                },
            );
            memoria.insert(
                "dev-2".to_string(),
                DispositivoVisto {
                    id: "dev-2".to_string(),
                    nombre: "Tel Centro".to_string(),
                    ip: "192.168.43.11".to_string(),
                    ultima_conexion: "2026-10-26 11:59:00".to_string(),
                    veces: 1,
                    primera: false,
                    negocio_id: None,
                    negocio_nombre: None,
                    segundos_sin_contacto: None,
                },
            );

            let lista = listar_puntos_interno(&conn, &memoria);
            assert_eq!(lista.len(), 2, "persistente + sesión");

            let dev1 = lista.iter().find(|d| d.id == "dev-1").unwrap();
            assert_eq!(dev1.negocio_id, Some(negocio_id));
            assert!(dev1.nombre == "Cachuelo");
            assert!(dev1.veces >= 9, "veces máx entre BD y sesión: {}", dev1.veces);

            let dev2 = lista.iter().find(|d| d.id == "dev-2").unwrap();
            assert_eq!(dev2.negocio_id, None, "sin asignación = tienda principal");
            assert_eq!(dev2.nombre, "Tel Centro");

            // Los frescos primero.
            assert!(lista[0].ultima_conexion >= lista[1].ultima_conexion);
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
}
