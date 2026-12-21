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

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime};
use rand::Rng;
use rusqlite::OptionalExtension;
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
    /// Contacto dentro del umbral `EN_LINEA_SEGUNDOS` (2 minutos).
    pub en_linea: bool,
    /// Bloqueado por cualquier motivo: plan/negocio (`bloqueado_plan`) o
    /// cupo de la licencia (`bloqueado_licencia`). Es el OR de ambos; usa los
    /// campos específicos para conocer el motivo.
    pub bloqueado: bool,
    /// Bloqueado por el cupo de cajas de la licencia.
    pub bloqueado_licencia: bool,
    /// Bloqueado por plan/negocio (negocio asignado inexistente, inactivo o
    /// bloqueado). Los puntos de tienda principal siempre quedan en `false`.
    pub bloqueado_plan: bool,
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
                d.segundos_sin_contacto = Some(0);
                d.en_linea = true;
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
                    en_linea: true,
                    bloqueado: false,
                    bloqueado_licencia: false,
                    bloqueado_plan: false,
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

/// ¿El contacto está dentro del umbral de "en línea"?
fn esta_en_linea(segundos_sin_contacto: Option<i64>) -> bool {
    segundos_sin_contacto
        .map(|s| s <= EN_LINEA_SEGUNDOS)
        .unwrap_or(false)
}

/// Estado de un punto WiFi persistido en `wifi_puntos`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct PuntoInfo {
    /// Negocio asignado (`0` = tienda principal o dispositivo sin fila). Se
    /// conserva aunque el punto esté bloqueado para que la UI lo muestre.
    negocio_id: i64,
    /// Bloqueo por plan/negocio (negocio asignado inexistente, inactivo o
    /// bloqueado). Los puntos de tienda principal siempre quedan sin este
    /// bloqueo.
    bloqueado_plan: bool,
    /// Bloqueo por cupo de cajas de la licencia (puede afectar también a la
    /// tienda principal).
    bloqueado_licencia: bool,
}

impl PuntoInfo {
    fn bloqueado(&self) -> bool {
        self.bloqueado_plan || self.bloqueado_licencia
    }

    /// Código de error para la API. Si ambos bloqueos aplican se prioriza el
    /// de licencia: es el que el usuario puede resolver con «Mantener activa».
    fn codigo(&self) -> Option<&'static str> {
        if self.bloqueado_licencia {
            Some(crate::plan::CODIGO_CAJA_BLOQUEADA_LICENCIA)
        } else if self.bloqueado_plan {
            Some(crate::plan::CODIGO_WIFI_BLOQUEADO)
        } else {
            None
        }
    }

    /// Mensaje en español del bloqueo (misma prioridad que `codigo`).
    fn mensaje(&self) -> Option<String> {
        if self.bloqueado_licencia {
            Some(crate::plan::MSG_CAJA_BLOQUEADA_LICENCIA.to_string())
        } else if self.bloqueado_plan {
            Some(crate::plan::MSG_WIFI_BLOQUEADO.to_string())
        } else {
            None
        }
    }
}

/// Resuelve el estado de un punto WiFi por `dispositivo_id`.
///
/// - `bloqueado_plan`: flag `wifi_puntos.bloqueado` o negocio asignado
///   inexistente/inactivo/bloqueado (regla de siempre; la tienda principal
///   siempre queda desbloqueada por plan).
/// - `bloqueado_licencia`: flag `wifi_puntos.bloqueado_licencia` (cupo).
fn info_punto(conn: &rusqlite::Connection, dispositivo_id: &str) -> PuntoInfo {
    let device = dispositivo_id.trim();
    if device.is_empty() {
        return PuntoInfo::default();
    }
    let fila: Option<(Option<i64>, i64, i64)> = conn
        .query_row(
            "SELECT negocio_id, COALESCE(bloqueado,0), COALESCE(bloqueado_licencia,0)
             FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((negocio_id_opt, bloqueado_fila, bloqueado_licencia)) = fila else {
        return PuntoInfo::default();
    };
    let negocio_id = negocio_id_opt.unwrap_or(0);
    let bloqueado_plan = if negocio_id <= 0 {
        // Tienda principal/sin asignar: nunca bloqueada por plan.
        false
    } else {
        let estado_negocio: Option<i64> = conn
            .query_row(
                "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
                rusqlite::params![negocio_id],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();
        bloqueado_fila != 0 || estado_negocio != Some(0)
    };
    PuntoInfo {
        negocio_id,
        bloqueado_plan,
        bloqueado_licencia: bloqueado_licencia != 0,
    }
}

/// Resuelve el punto WiFi para operar (ventas/catálogo): devuelve el negocio
/// efectivo (`0` = tienda principal) y el estado del punto.
///
/// Si el punto está bloqueado por cualquier motivo el negocio efectivo es
/// `0`, pero el llamador DEBE consultar `info.bloqueado()` para rechazar la
/// operación: un punto bloqueado nunca debe caer a la tienda principal.
fn resolver_punto_operativo(conn: &rusqlite::Connection, dispositivo_id: &str) -> (i64, PuntoInfo) {
    let info = info_punto(conn, dispositivo_id);
    let efectivo = if info.bloqueado() { 0 } else { info.negocio_id };
    (efectivo, info)
}

/// Negocio de Mi Cadena asignado a un dispositivo WiFi.
/// `0` = sin asignación (la venta va a la tienda principal) o punto bloqueado.
#[cfg(test)]
fn negocio_id_de_dispositivo(conn: &rusqlite::Connection, dispositivo_id: &str) -> i64 {
    resolver_punto_operativo(conn, dispositivo_id).0
}

/// Nombre visible de un negocio de Mi Cadena (id 0 = tienda principal).
/// Conserva el nombre aunque esté bloqueado por plan (para mostrarlo en la UI).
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

/// Guarda el contacto en `wifi_puntos` dentro de una transacción ya abierta.
///
/// - Si el dispositivo NO existe: valida el cupo de cajas con
///   `plan::validar_registro_punto` ANTES de insertar. Si no hay cupo
///   devuelve `ErrorLan::Codificado` con `CAJAS_LIMITE` y no inserta nada.
/// - Si ya existe: actualiza equipo/IP/último contacto/veces como siempre
///   (un punto bloqueado puede seguir reportando contacto).
/// - Al insertar, los flags de bloqueo quedan por defecto (0): el cupo ya fue
///   validado y una sincronización posterior respeta la elección manual.
///
/// La asignación (`negocio_id`) y el alias del gerente (`nombre`) NO se tocan
/// aquí: los sobrescribe quien guarda la asignación.
fn persistir_contacto_db_tx(
    conn: &rusqlite::Connection,
    id: &str,
    nombre_equipo: &str,
    ip: &str,
    ahora: &str,
    cajas_extra: Option<u32>,
) -> Result<(), ErrorLan> {
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
    if existe == 0 {
        crate::plan::validar_registro_punto(conn, id, cajas_extra)
            .map_err(|e| ErrorLan::codificado(crate::plan::CODIGO_CAJAS_LIMITE, e))?;
        conn.execute(
            "INSERT INTO wifi_puntos
                (dispositivo_id, nombre, nombre_equipo, ip, ultima_conexion, veces, created_at)
             VALUES (?1, '', ?2, ?3, ?4, 1, ?4)",
            rusqlite::params![id, nombre_equipo.trim(), ip.trim(), ahora],
        )
        .map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
    } else {
        conn.execute(
            "UPDATE wifi_puntos SET
                nombre_equipo = CASE WHEN ?2 != '' THEN ?2 ELSE nombre_equipo END,
                ip = CASE WHEN ?3 != '' THEN ?3 ELSE ip END,
                ultima_conexion = ?4,
                veces = veces + 1
             WHERE dispositivo_id = ?1",
            rusqlite::params![id, nombre_equipo.trim(), ip.trim(), ahora],
        )
        .map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
    }
    Ok(())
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

/// Registra el contacto de un dispositivo (ping/ventas/catálogo).
///
/// Persiste primero en la BD y solo si eso funciona actualiza la memoria de
/// sesión y emite el evento: una caja nueva sin cupo se rechaza sin crear fila,
/// sin tocar la memoria y sin evento. Devuelve la clave usada para el registro
/// (id del dispositivo o, si no vino, su IP) para resolver el punto después.
fn registrar_visita(
    app: &AppHandle,
    id: Option<&str>,
    nombre: Option<&str>,
    ip: Option<String>,
) -> Result<Option<String>, ErrorLan> {
    let id = id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let ip = ip.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let Some(clave) = id.clone().or_else(|| ip.clone()) else {
        return Ok(None);
    };
    let nombre = nombre.unwrap_or("").trim().to_string();
    let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    // Si la licencia es inválida/vencida se conserva el comportamiento legacy
    // (None = sin límite) y no se tocan los bloqueos.
    let cajas_extra = match app.state::<Database>().licencia.validar() {
        Ok(licencia) => licencia.cajas_extra,
        Err(_) => None,
    };

    // 1) BD antes que memoria. Si la transacción falla (p. ej. sin cupo) se
    //    fuerza el rollback y el error tipado se conserva en `error_registro`
    //    para devolverlo con su código después: `with_transaction` solo acepta
    //    `Result<_, String>`, así que el `ErrorLan` no puede viajar en el Err.
    let mut error_registro: Option<ErrorLan> = None;
    let transaccion = {
        let db = app.state::<Database>();
        db.with_transaction(|conn| {
            persistir_contacto_db_tx(
                conn,
                &clave,
                &nombre,
                ip.as_deref().unwrap_or(""),
                &ahora,
                cajas_extra,
            )
            .map_err(|e| {
                let mensaje = e.mensaje().to_string();
                error_registro = Some(e);
                mensaje
            })
        })
    };
    // El error tipado manda sobre el String que devolvió la transacción.
    if let Some(e) = error_registro {
        return Err(e);
    }
    transaccion.map_err(ErrorLan::Mensaje)?;

    // 2) Memoria de sesión + evento (nunca se retiene el lock de la BD aquí).
    let estado = app.state::<LanServerState>();
    if let Some(visto) = estado.registrar_contacto(id, nombre, ip) {
        refrescar_contacto_db(app, &visto.id, &visto.ultima_conexion);
        emitir(app, "lan-dispositivo-conectado", visto);
    }
    Ok(Some(clave))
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

/// Error de una petición LAN con código opcional para el cliente.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorLan {
    /// Error con código de la API (`CAJAS_LIMITE`, `CAJA_BLOQUEADA_LICENCIA`,
    /// `WIFI_BLOQUEADO`, …).
    Codificado {
        codigo: String,
        mensaje: String,
    },
    /// Error sin código específico.
    Mensaje(String),
}

impl ErrorLan {
    fn codificado(codigo: &str, mensaje: impl Into<String>) -> Self {
        Self::Codificado {
            codigo: codigo.to_string(),
            mensaje: mensaje.into(),
        }
    }

    fn codigo(&self) -> Option<&str> {
        match self {
            Self::Codificado { codigo, .. } => Some(codigo),
            Self::Mensaje(_) => None,
        }
    }

    fn mensaje(&self) -> &str {
        match self {
            Self::Codificado { mensaje, .. } | Self::Mensaje(mensaje) => mensaje,
        }
    }
}

impl From<String> for ErrorLan {
    fn from(mensaje: String) -> Self {
        Self::Mensaje(mensaje)
    }
}

impl std::fmt::Display for ErrorLan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Codificado { codigo, mensaje } => write!(f, "[{}] {}", codigo, mensaje),
            Self::Mensaje(mensaje) => write!(f, "{}", mensaje),
        }
    }
}

/// Cuerpo JSON de una respuesta de error (con `codigo` si lo hay).
fn cuerpo_error(error: &ErrorLan) -> Value {
    let mut cuerpo = json!({ "ok": false, "error": error.mensaje() });
    if let Some(codigo) = error.codigo() {
        cuerpo["codigo"] = json!(codigo);
    }
    cuerpo
}

fn responder_error(stream: &TcpStream, status: u16, error: &ErrorLan) {
    responder(stream, status, &cuerpo_error(error));
}

fn atender(app: AppHandle, stream: TcpStream, pin: &str) {
    let peer_ip = stream.peer_addr().ok().map(|a| a.ip().to_string());
    let resultado = (|| -> Result<(), ErrorLan> {
        let peticion = leer_peticion(&stream).map_err(ErrorLan::Mensaje)?;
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
                let clave = registrar_visita(
                    &app,
                    peticion.device.as_deref(),
                    peticion.nombre.as_deref(),
                    peer_ip.clone(),
                )?;
                let (negocio, punto, punto_id, info) = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
                    let negocio: String = conn
                        .query_row(
                            "SELECT value FROM app_config WHERE key='business_name'",
                            [],
                            |row| row.get(0),
                        )
                        .unwrap_or_else(|_| "VentaBox Inventario".to_string());
                    let info = info_punto(&conn, clave.as_deref().unwrap_or(""));
                    let nombre_punto = nombre_negocio(&conn, info.negocio_id);
                    (negocio, nombre_punto, info.negocio_id, info)
                };
                let mut respuesta = json!({
                    "ok": true,
                    "negocio": negocio,
                    "version": env!("CARGO_PKG_VERSION"),
                    // Identidad de punto WiFi de este dispositivo: si el
                    // gerente lo asignó a Mi Cadena, el teléfono lo sabe
                    // inmediatamente tras el ping. Los flags indican si el
                    // punto está bloqueado (por cupo o por plan/negocio).
                    "punto": punto,
                    "negocio_id": punto_id,
                    "bloqueado": info.bloqueado(),
                    "bloqueado_licencia": info.bloqueado_licencia,
                    "bloqueado_plan": info.bloqueado_plan,
                });
                if let Some(codigo) = info.codigo() {
                    respuesta["codigo"] = json!(codigo);
                    respuesta["mensaje"] = json!(info.mensaje());
                }
                responder(&stream, 200, &respuesta);
                Ok(())
            }
            ("POST", "/api/ventas") => {
                let lote: LoteWifi = serde_json::from_slice(&peticion.body)
                    .map_err(|e| ErrorLan::Mensaje(format!("JSON inválido: {}", e)))?;
                // El cuerpo del lote trae la identidad más fiable del emisor.
                let id_lote = lote.dispositivo_id.clone().unwrap_or_default();
                let nombre_lote = lote.dispositivo.clone().unwrap_or_default();
                let clave = registrar_visita(
                    &app,
                    Some(id_lote.as_str()).filter(|s| !s.trim().is_empty()),
                    Some(nombre_lote.as_str()),
                    peer_ip.clone(),
                )?;
                let resultados =
                    procesar_lote(&app, &lote, clave.as_deref().unwrap_or("sin-id"));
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
                let clave = registrar_visita(
                    &app,
                    peticion.device.as_deref(),
                    peticion.nombre.as_deref(),
                    peer_ip.clone(),
                )?;
                let catalogo = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
                    let (negocio_id, info) =
                        resolver_punto_operativo(&conn, clave.as_deref().unwrap_or(""));
                    if info.bloqueado() {
                        return Err(ErrorLan::codificado(
                            info.codigo().unwrap_or(crate::plan::CODIGO_WIFI_BLOQUEADO),
                            info.mensaje()
                                .unwrap_or_else(|| "Punto bloqueado".to_string()),
                        ));
                    }
                    construir_catalogo_db(&conn, negocio_id)?
                };
                responder(&stream, 200, &catalogo);
                Ok(())
            }
            // Estado completo para el mini app del gerente (solo lectura):
            // configuración, caja, clientes, créditos y ventas del día.
            ("POST", "/api/estado") => {
                let clave = registrar_visita(
                    &app,
                    peticion.device.as_deref(),
                    peticion.nombre.as_deref(),
                    peer_ip.clone(),
                )?;
                let (negocio_id, info) = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
                    resolver_punto_operativo(&conn, clave.as_deref().unwrap_or(""))
                };
                if info.bloqueado() {
                    return Err(ErrorLan::codificado(
                        info.codigo().unwrap_or(crate::plan::CODIGO_WIFI_BLOQUEADO),
                        info.mensaje().unwrap_or_else(|| "Punto bloqueado".to_string()),
                    ));
                }
                let estado = construir_estado(&app, negocio_id).map_err(ErrorLan::Mensaje)?;
                responder(&stream, 200, &estado);
                Ok(())
            }
            // Operaciones creadas offline en el móvil (abonos, caja, clientes).
            // Cada op es idempotente e independiente: una fallida no aborta el lote.
            ("POST", "/api/ops") => {
                let lote: LoteOps = serde_json::from_slice(&peticion.body)
                    .map_err(|e| ErrorLan::Mensaje(format!("JSON inválido: {}", e)))?;
                let id_lote = lote.dispositivo_id.clone().unwrap_or_default();
                let nombre_lote = lote.dispositivo.clone().unwrap_or_default();
                let clave = registrar_visita(
                    &app,
                    Some(id_lote.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .or(peticion.device.as_deref()),
                    Some(nombre_lote.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .or(peticion.nombre.as_deref()),
                    peer_ip.clone(),
                )?;
                let resultados =
                    procesar_lote_ops(&app, &lote, clave.as_deref(), peticion.device.as_deref());
                responder(
                    &stream,
                    200,
                    &json!({ "ok": true, "resultados": resultados }),
                );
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
        responder_error(&stream, 400, &e);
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
    /// Código de la API cuando la venta falló (`CAJA_BLOQUEADA_LICENCIA`,
    /// `WIFI_BLOQUEADO`, …); `None` en éxito o en errores sin código.
    pub codigo: Option<String>,
}

/// Venta importada con el negocio al que se enrutó (`0` = tienda principal).
#[derive(Debug)]
struct VentaImportada {
    venta_id: i64,
    ya_importada: bool,
    aviso: Option<String>,
    negocio_id: i64,
}

/// Resuelve el punto en la conexión de la transacción e importa la venta: al
/// negocio asignado si lo hay, o a la tienda principal. Un punto bloqueado
/// (por licencia o por plan/negocio) se rechaza con su código y NUNCA cae a
/// la tienda principal.
fn importar_venta_punto(
    conn: &rusqlite::Connection,
    origen: &str,
    dispositivo: &str,
    clave_punto: &str,
    venta: &VentaWifi,
) -> Result<VentaImportada, ErrorLan> {
    let info = info_punto(conn, clave_punto);
    if info.bloqueado() {
        return Err(ErrorLan::codificado(
            info.codigo().unwrap_or(crate::plan::CODIGO_WIFI_BLOQUEADO),
            info.mensaje()
                .unwrap_or_else(|| "Punto bloqueado".to_string()),
        ));
    }
    let negocio_id = info.negocio_id.max(0);
    let (venta_id, ya_importada, aviso) = if negocio_id > 0 {
        importar_venta_negocio(conn, origen, dispositivo, negocio_id, venta)
    } else {
        importar_venta(conn, origen, dispositivo, venta)
    }
    .map_err(ErrorLan::Mensaje)?;
    Ok(VentaImportada {
        venta_id,
        ya_importada,
        aviso,
        negocio_id,
    })
}

fn procesar_lote(app: &AppHandle, lote: &LoteWifi, clave_punto: &str) -> Vec<ResultadoVenta> {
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

    let mut negocio_id = 0i64;
    let mut resultados = Vec::with_capacity(lote.ventas.len());
    for venta in &lote.ventas {
        // Cada venta resuelve el punto dentro de SU transacción (con el conn
        // de la tx): el estado pudo cambiar entre ventas y un punto bloqueado
        // nunca debe importar a la tienda principal.
        let salida = db.with_transaction(|conn| {
            match importar_venta_punto(conn, &origen, &dispositivo, clave_punto, venta) {
                Ok(v) => Ok(Ok(v)),
                // Punto bloqueado: no hubo cambios en la BD; se conserva el
                // código para el resultado por venta.
                Err(e @ ErrorLan::Codificado { .. }) => Ok(Err(e)),
                // Error durante la importación: rollback.
                Err(ErrorLan::Mensaje(m)) => Err(m),
            }
        });
        match salida {
            Ok(Ok(v)) => {
                negocio_id = v.negocio_id;
                resultados.push(ResultadoVenta {
                    folio: venta.folio.clone(),
                    ok: true,
                    venta_id: Some(v.venta_id),
                    ya_importada: v.ya_importada,
                    aviso: v.aviso,
                    error: None,
                    codigo: None,
                });
            }
            Ok(Err(e)) => resultados.push(ResultadoVenta {
                folio: venta.folio.clone(),
                ok: false,
                venta_id: None,
                ya_importada: false,
                aviso: None,
                error: Some(e.mensaje().to_string()),
                codigo: e.codigo().map(str::to_string),
            }),
            Err(m) => resultados.push(ResultadoVenta {
                folio: venta.folio.clone(),
                ok: false,
                venta_id: None,
                ya_importada: false,
                aviso: None,
                error: Some(m),
                codigo: None,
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
    let (nombre_neg, bloqueado_neg): (String, i64) = conn
        .query_row(
            "SELECT nombre, COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![negocio_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| format!("El negocio {} no existe o está inactivo", negocio_id))?;
    if bloqueado_neg != 0 {
        return Err(crate::plan::MSG_NEGOCIO_BLOQUEADO.to_string());
    }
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
            let (nombre, bloqueado): (String, i64) = conn
                .query_row(
                    "SELECT nombre, COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
                    rusqlite::params![negocio_id],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .map_err(|_| format!("El negocio {} no existe o está inactivo", negocio_id))?;
            if bloqueado != 0 {
                return Err(crate::plan::MSG_NEGOCIO_BLOQUEADO.to_string());
            }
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

    // Ámbito de la foto: el teléfono lo usa para saber si debe reemplazar su
    // inventario local de forma autoritativa (negocio) o conservadora
    // (tienda principal).
    let ambito = if negocio_id > 0 { "negocio" } else { "principal" };
    Ok(json!({
        "ok": true,
        "ambito": ambito,
        "negocio_id": negocio_id,
        "negocio": nombre_punto,
        "version": env!("CARGO_PKG_VERSION"),
        "generado": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "config": { "limite_transferencia": limite_transferencia },
        "productos": productos,
    }))
}

// ---------------------------------------------------------------------------
// v2: estado completo (lectura) y operaciones (escritura) del móvil
//
// El mini app del gerente consulta `POST /api/estado` para pintar caja,
// clientes, créditos y ventas del día, y envía `POST /api/ops` con abonos,
// movimientos de caja y clientes creados offline. Las ops son idempotentes por
// `wifi_ops(origen, op_id)`: un reintento no vuelve a aplicar el cambio.
// ---------------------------------------------------------------------------

const CODIGO_CREDITO_NO_ENCONTRADO: &str = "CREDITO_NO_ENCONTRADO";
const CODIGO_OP_INVALIDA: &str = "OP_INVALIDA";
const CODIGO_OP_DESCONOCIDA: &str = "OP_DESCONOCIDA";
const CODIGO_DATOS_INVALIDOS: &str = "DATOS_INVALIDOS";

/// Fotografía que responde `POST /api/estado`: configuración, caja, clientes,
/// créditos pendientes y ventas del día. Se apoya en las mismas funciones de
/// comando que usa el escritorio para no duplicar reglas de negocio.
fn construir_estado(app: &AppHandle, negocio_id: i64) -> Result<Value, String> {
    let db = app.state::<Database>();
    let business_name = crate::commands::settings::get_business_name(db.clone())?;
    let transferencia_limite = crate::commands::settings::get_transferencia_limite(db.clone())?;
    let moneda = crate::commands::settings::obtener_config_moneda(db.clone())?;
    let pagos = crate::commands::settings::obtener_config_pagos(db.clone())?;
    let sesion = crate::commands::caja::estado_caja(db.clone())?;
    let sesiones = crate::commands::caja::listar_sesiones_caja(db.clone(), Some(20))?;
    let clientes = crate::commands::clientes::listar_clientes(db.clone())?;
    let creditos: Vec<Value> = crate::commands::sales::listar_ventas_credito(db.clone())?
        .iter()
        .map(credito_resumen)
        .collect();
    let ventas_hoy = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        ventas_hoy(&conn)?
    };
    let ambito = if negocio_id > 0 { "negocio" } else { "principal" };
    Ok(json!({
        "ok": true,
        "generado": Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "negocio": business_name.clone(),
        "negocio_id": negocio_id,
        "ambito": ambito,
        "config": {
            "business_name": business_name,
            "transferencia_limite": transferencia_limite,
            "moneda": moneda,
            "pagos": pagos,
        },
        "caja": { "sesion": sesion, "sesiones": sesiones },
        "clientes": clientes,
        "creditos": creditos,
        "ventas_hoy": ventas_hoy,
    }))
}

/// Ventas del día local (cualquier estado) para el tablero del móvil.
fn ventas_hoy(conn: &rusqlite::Connection) -> Result<Vec<Value>, String> {
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let mut stmt = conn
        .prepare(
            "SELECT id, total, COALESCE(dependiente,''), COALESCE(modo_pago,''),
                    COALESCE(estado,'completada'), created_at
             FROM sales
             WHERE date(created_at) = ?1
             ORDER BY id DESC",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![hoy], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "total": row.get::<_, f64>(1)?,
                "dependiente": row.get::<_, String>(2)?,
                "modo_pago": row.get::<_, String>(3)?,
                "estado": row.get::<_, String>(4)?,
                "created_at": row.get::<_, String>(5)?,
            }))
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for fila in filas {
        out.push(fila.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Resumen de un crédito pendiente para el móvil (sin datos internos de más).
fn credito_resumen(c: &crate::commands::sales::VentaCredito) -> Value {
    let items: Vec<Value> = c
        .items
        .iter()
        .map(|i| {
            json!({
                "nombre": &i.nombre,
                "cantidad": i.cantidad,
                "precio_unitario": i.precio_unitario,
                "subtotal": i.subtotal,
            })
        })
        .collect();
    let pagos: Vec<Value> = c
        .pagos
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "monto": p.monto,
                "modo_pago": &p.modo_pago,
                "monto_efectivo": p.monto_efectivo,
                "monto_transferencia": p.monto_transferencia,
                "metodo_pago": if p.metodo_pago.trim().is_empty() {
                    Value::Null
                } else {
                    json!(&p.metodo_pago)
                },
                "created_at": &p.created_at,
            })
        })
        .collect();
    json!({
        "sale_id": c.id,
        "cliente": &c.cliente,
        "cliente_id": c.cliente_id,
        "total": c.total,
        "monto_pagado": c.monto_pagado,
        "restante": c.restante,
        // listar_ventas_credito solo devuelve ventas pendientes.
        "estado": "pendiente",
        "created_at": &c.created_at,
        "items": items,
        "pagos": pagos,
    })
}

// ------------------------- lote de operaciones -----------------------------

#[derive(Debug, Deserialize)]
struct LoteOps {
    #[serde(default)]
    dispositivo: Option<String>,
    #[serde(default)]
    dispositivo_id: Option<String>,
    #[serde(default)]
    ops: Vec<OpWifi>,
}

#[derive(Debug, Deserialize)]
struct OpWifi {
    #[serde(default)]
    op_id: String,
    #[serde(default)]
    tipo: String,
    #[serde(default)]
    datos: Value,
}

#[derive(Debug, Deserialize)]
struct DatosAbono {
    #[serde(default)]
    sale_id: Option<i64>,
    #[serde(default)]
    folio_local: Option<String>,
    monto: f64,
    #[serde(default)]
    modo_pago: Option<String>,
    #[serde(default)]
    monto_efectivo: Option<f64>,
    #[serde(default)]
    monto_transferencia: Option<f64>,
    #[serde(default)]
    metodo_pago: Option<String>,
    #[serde(default)]
    referencia_pago: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DatosCajaMovimiento {
    tipo: String,
    monto: f64,
    #[serde(default)]
    descripcion: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DatosCajaApertura {
    fondo_inicial: f64,
    #[serde(default)]
    usuario: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DatosCajaCierre {
    efectivo_contado: f64,
    #[serde(default)]
    notas: Option<String>,
}

/// Resultado de una op del lote (una op fallida nunca aborta las demás).
#[derive(Debug, Clone, Serialize, PartialEq)]
struct ResultadoOp {
    op_id: String,
    ok: bool,
    error: Option<String>,
    codigo: Option<String>,
    referencia: Option<String>,
}

impl ResultadoOp {
    fn exito(op_id: String, referencia: Option<String>) -> Self {
        Self {
            op_id,
            ok: true,
            error: None,
            codigo: None,
            referencia,
        }
    }

    fn fallo(op_id: impl Into<String>, error: impl Into<String>, codigo: Option<&str>) -> Self {
        Self {
            op_id: op_id.into(),
            ok: false,
            error: Some(error.into()),
            codigo: codigo.map(str::to_string),
            referencia: None,
        }
    }
}

/// Crea la tabla de idempotencia del protocolo v2 si falta. Vive en `lan.rs`
/// (no en las migraciones generales) porque solo la usa este servidor.
fn asegurar_tabla_wifi_ops(conn: &rusqlite::Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS wifi_ops (
            origen TEXT NOT NULL,
            op_id TEXT NOT NULL,
            tipo TEXT NOT NULL,
            aplicado_at TEXT NOT NULL,
            referencia TEXT,
            PRIMARY KEY(origen, op_id)
        );",
    )
    .map_err(|e| e.to_string())
}

/// Resultado de intentar reservar una op antes de aplicarla.
#[derive(Debug, PartialEq)]
enum ReservaOp {
    /// Ya estaba aplicada (o en curso); se devuelve la referencia guardada.
    YaAplicada(Option<String>),
    /// Quedó reservada por este hilo: hay que aplicarla y luego marcarla.
    Reservada,
}

/// Reserva `(origen, op_id)` en una transacción. La PK evita dobles
/// aplicaciones si dos conexiones reintentan la misma op a la vez.
fn reservar_op(db: &Database, origen: &str, op_id: &str, tipo: &str) -> Result<ReservaOp, String> {
    let ahora_texto = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let existente: Option<Option<String>> = conn
            .query_row(
                "SELECT referencia FROM wifi_ops WHERE origen=?1 AND op_id=?2",
                rusqlite::params![origen, op_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(referencia) = existente {
            return Ok(ReservaOp::YaAplicada(referencia));
        }
        conn.execute(
            "INSERT INTO wifi_ops (origen, op_id, tipo, aplicado_at) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![origen, op_id, tipo, ahora_texto],
        )
        .map_err(|e| e.to_string())?;
        Ok(ReservaOp::Reservada)
    })
}

/// Guarda la referencia de una op ya aplicada.
fn marcar_op(
    db: &Database,
    origen: &str,
    op_id: &str,
    referencia: Option<&str>,
) -> Result<(), String> {
    db.with_transaction(|conn| {
        conn.execute(
            "UPDATE wifi_ops SET referencia=?1 WHERE origen=?2 AND op_id=?3",
            rusqlite::params![referencia, origen, op_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// Suelta la reserva cuando la op falló, para que el móvil pueda reintentarla.
fn liberar_op(db: &Database, origen: &str, op_id: &str) -> Result<(), String> {
    db.with_transaction(|conn| {
        conn.execute(
            "DELETE FROM wifi_ops WHERE origen=?1 AND op_id=?2",
            rusqlite::params![origen, op_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// Deserializa el `datos` de una op con código de error para el resultado.
fn datos_de<T: for<'de> Deserialize<'de>>(tipo: &str, datos: &Value) -> Result<T, ErrorLan> {
    serde_json::from_value(datos.clone()).map_err(|e| {
        ErrorLan::codificado(
            CODIGO_DATOS_INVALIDOS,
            format!("Datos de {} inválidos: {}", tipo, e),
        )
    })
}

/// Procesa todas las ops de un lote. Nunca aborta por una op fallida.
fn procesar_lote_ops(
    app: &AppHandle,
    lote: &LoteOps,
    clave_punto: Option<&str>,
    device_header: Option<&str>,
) -> Vec<ResultadoOp> {
    let dispositivo_id = lote
        .dispositivo_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| device_header.map(str::trim).filter(|s| !s.is_empty()))
        .unwrap_or("sin-id");
    let origen = format!("d:{}", dispositivo_id);

    // Punto bloqueado: no se aplica nada y cada op informa el código del
    // bloqueo (mismo criterio que /api/ventas: nunca se opera a ciegas).
    let bloqueo = {
        let db = app.state::<Database>();
        let info = match db.conn.lock() {
            Ok(conn) => info_punto(&conn, clave_punto.unwrap_or("")),
            Err(e) => {
                return lote
                    .ops
                    .iter()
                    .map(|op| {
                        ResultadoOp::fallo(
                            op.op_id.clone(),
                            format!("No se pudo leer el punto: {}", e),
                            None,
                        )
                    })
                    .collect()
            }
        };
        info.codigo()
            .map(|codigo| (codigo.to_string(), info.mensaje().unwrap_or_default()))
    };
    if let Some((codigo, mensaje)) = bloqueo {
        return lote
            .ops
            .iter()
            .map(|op| ResultadoOp::fallo(op.op_id.clone(), mensaje.clone(), Some(&codigo)))
            .collect();
    }

    let db = app.state::<Database>();
    let tabla = db
        .conn
        .lock()
        .map_err(|e| e.to_string())
        .and_then(|conn| asegurar_tabla_wifi_ops(&conn));
    if let Err(e) = tabla {
        return lote
            .ops
            .iter()
            .map(|op| {
                ResultadoOp::fallo(
                    op.op_id.clone(),
                    format!("No se pudo preparar la tabla de operaciones: {}", e),
                    None,
                )
            })
            .collect();
    }

    lote.ops
        .iter()
        .map(|op| procesar_op(app, &origen, op))
        .collect()
}

/// Aplica una op con idempotencia: reserva, ejecuta y marca (o libera si falla).
fn procesar_op(app: &AppHandle, origen: &str, op: &OpWifi) -> ResultadoOp {
    let op_id = op.op_id.trim().to_string();
    if op_id.is_empty() {
        return ResultadoOp::fallo("", "La operación no tiene op_id", Some(CODIGO_OP_INVALIDA));
    }
    let db = app.state::<Database>();
    match reservar_op(&db, origen, &op_id, op.tipo.trim()) {
        Ok(ReservaOp::YaAplicada(referencia)) => ResultadoOp::exito(op_id, referencia),
        Ok(ReservaOp::Reservada) => match aplicar_op(app, origen, op) {
            Ok(referencia) => {
                let _ = marcar_op(&db, origen, &op_id, referencia.as_deref());
                ResultadoOp::exito(op_id, referencia)
            }
            Err(e) => {
                let _ = liberar_op(&db, origen, &op_id);
                ResultadoOp::fallo(op_id, e.mensaje().to_string(), e.codigo())
            }
        },
        Err(e) => ResultadoOp::fallo(op_id, e, None),
    }
}

/// Ejecuta una op según su tipo llamando a las funciones de comando del
/// escritorio (sin duplicar reglas de negocio).
fn aplicar_op(app: &AppHandle, origen: &str, op: &OpWifi) -> Result<Option<String>, ErrorLan> {
    let tipo = op.tipo.trim().to_lowercase();
    let datos = if op.datos.is_null() {
        json!({})
    } else {
        op.datos.clone()
    };
    match tipo.as_str() {
        "abono" => aplicar_abono(app, origen, &datos),
        "caja_movimiento" => aplicar_caja_movimiento(app, &datos),
        "cliente" => aplicar_cliente(app, &datos),
        "caja_apertura" => aplicar_caja_apertura(app, &datos),
        "caja_cierre" => aplicar_caja_cierre(app, &datos),
        _ => Err(ErrorLan::codificado(
            CODIGO_OP_DESCONOCIDA,
            format!("Tipo de operación desconocido: {}", op.tipo),
        )),
    }
}

fn aplicar_abono(
    app: &AppHandle,
    origen: &str,
    datos: &Value,
) -> Result<Option<String>, ErrorLan> {
    let d: DatosAbono = datos_de("abono", datos)?;
    let sale_id = resolver_sale_id_abono(app, origen, &d)?;
    let input = crate::commands::sales::CobrarCreditoInput {
        sale_id,
        modo_pago: d.modo_pago.unwrap_or_else(|| "efectivo".to_string()),
        monto_transferencia: d.monto_transferencia,
        monto_efectivo: d.monto_efectivo,
        monto: Some(d.monto),
        metodo_pago: d.metodo_pago,
        referencia_pago: d.referencia_pago,
        comision_pago: None,
    };
    let resultado =
        crate::commands::sales::cobrar_venta_credito(app.state::<Database>(), input)
            .map_err(error_credito)?;
    Ok(Some(format!("venta:{}", resultado.sale_id)))
}

/// `sale_id` directo o resuelto por el folio con el que el punto importó la
/// venta (`wifi_imports(origen, folio)`).
fn resolver_sale_id_abono(
    app: &AppHandle,
    origen: &str,
    d: &DatosAbono,
) -> Result<i64, ErrorLan> {
    if let Some(sale_id) = d.sale_id.filter(|id| *id > 0) {
        return Ok(sale_id);
    }
    let folio = d
        .folio_local
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ErrorLan::codificado(
                CODIGO_CREDITO_NO_ENCONTRADO,
                "El abono no indica sale_id ni folio_local",
            )
        })?;
    let db = app.state::<Database>();
    let conn = db.conn.lock().map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
    resolver_sale_id_por_folio(&conn, origen, folio)
}

/// Busca la venta local que corresponde a un folio importado por un punto.
fn resolver_sale_id_por_folio(
    conn: &rusqlite::Connection,
    origen: &str,
    folio: &str,
) -> Result<i64, ErrorLan> {
    let sale_id: Option<i64> = conn
        .query_row(
            "SELECT sale_id FROM wifi_imports WHERE origen=?1 AND folio=?2",
            rusqlite::params![origen, folio],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| ErrorLan::Mensaje(e.to_string()))?;
    sale_id.ok_or_else(|| {
        ErrorLan::codificado(
            CODIGO_CREDITO_NO_ENCONTRADO,
            format!("No se encontró el crédito con folio '{}' en este dispositivo", folio),
        )
    })
}

/// Errores de `cobrar_venta_credito` que la API del móvil necesita tipar.
fn error_credito(mensaje: String) -> ErrorLan {
    if mensaje.contains("no existe") {
        ErrorLan::codificado(CODIGO_CREDITO_NO_ENCONTRADO, mensaje)
    } else {
        ErrorLan::Mensaje(mensaje)
    }
}

fn aplicar_caja_movimiento(
    app: &AppHandle,
    datos: &Value,
) -> Result<Option<String>, ErrorLan> {
    let d: DatosCajaMovimiento = datos_de("caja_movimiento", datos)?;
    let sesion = crate::commands::caja::registrar_movimiento_caja(
        app.state::<Database>(),
        d.tipo,
        d.monto,
        d.descripcion,
    )
    .map_err(ErrorLan::Mensaje)?;
    Ok(Some(format!("caja:{}", sesion.id)))
}

fn aplicar_cliente(app: &AppHandle, datos: &Value) -> Result<Option<String>, ErrorLan> {
    let input: crate::commands::clientes::ClienteInput = datos_de("cliente", datos)?;
    let cliente = crate::commands::clientes::crear_cliente(app.state::<Database>(), input)
        .map_err(ErrorLan::Mensaje)?;
    Ok(Some(format!("cliente:{}", cliente.id)))
}

fn aplicar_caja_apertura(
    app: &AppHandle,
    datos: &Value,
) -> Result<Option<String>, ErrorLan> {
    let d: DatosCajaApertura = datos_de("caja_apertura", datos)?;
    let sesion = crate::commands::caja::abrir_caja(
        app.state::<Database>(),
        d.fondo_inicial,
        d.usuario,
    )
    .map_err(ErrorLan::Mensaje)?;
    Ok(Some(format!("caja:{}", sesion.id)))
}

fn aplicar_caja_cierre(
    app: &AppHandle,
    datos: &Value,
) -> Result<Option<String>, ErrorLan> {
    let d: DatosCajaCierre = datos_de("caja_cierre", datos)?;
    let sesion = crate::commands::caja::cerrar_caja(
        app.state::<Database>(),
        d.efectivo_contado,
        d.notas,
    )
    .map_err(ErrorLan::Mensaje)?;
    Ok(Some(format!("caja:{}", sesion.id)))
}

// ---------------------------------------------------------------------------
// Cliente HTTP (móvil o cualquier equipo emisor)
// ---------------------------------------------------------------------------

const TIMEOUT_CONEXION: Duration = Duration::from_secs(6);
const TIMEOUT_ENVIO: Duration = Duration::from_secs(90);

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
            let cuerpo = resp.into_string().unwrap_or_default();
            let valor = serde_json::from_str::<Value>(&cuerpo).ok();
            mensaje_error_http(code, valor.as_ref())
        }
        otro => format!("No se pudo conectar: {}", otro),
    })?;
    let texto = response
        .into_string()
        .map_err(|e| format!("Respuesta ilegible: {}", e))?;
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

    let (enviadas, fallidas, ya_importadas, detalles) = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        aplicar_resultados_envio(&conn, &resultados)?
    };

    Ok(EnvioResultado {
        enviadas,
        fallidas,
        ya_importadas,
        detalles,
    })
}

/// Aplica a la cola local los resultados por venta devueltos por la
/// computadora: solo las confirmadas (`ok`) salen de la cola
/// (`subida_lan = 1`). Las fallidas quedan pendientes para reenviarse y sus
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
                en_linea: false,
                bloqueado: false,
                bloqueado_licencia: false,
                bloqueado_plan: false,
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
                en_linea: false,
                bloqueado: false,
                bloqueado_licencia: false,
                bloqueado_plan: false,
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
        let info = info_punto(conn, &d.id);
        d.negocio_id = if info.negocio_id > 0 {
            Some(info.negocio_id)
        } else {
            None
        };
        d.negocio_nombre = nombre_negocio(conn, info.negocio_id);
        d.bloqueado_plan = info.bloqueado_plan;
        d.bloqueado_licencia = info.bloqueado_licencia;
        d.bloqueado = info.bloqueado();
        d.segundos_sin_contacto = segundos_desde(&d.ultima_conexion);
        d.en_linea = esta_en_linea(d.segundos_sin_contacto);
    }

    lista.sort_by(|a, b| match (a.en_linea, b.en_linea) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => b.ultima_conexion.cmp(&a.ultima_conexion),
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
    let licencia = db.licencia.validar()?;
    let es_pro = licencia.es_pro();
    let cajas_extra = licencia.cajas_extra;
    let device = dispositivo_id.trim().to_string();
    if device.is_empty() || device == "sin-id" {
        return Err("El dispositivo no envió su identificador".to_string());
    }
    // Sanitizar negocio: 0/None = tienda principal; un negocio inexistente,
    // inactivo o bloqueado por plan se rechaza (evita asignaciones muertas).
    let nid = negocio_id.filter(|n| *n > 0);
    let alias_limpio = alias.map(|a| a.trim().to_string()).unwrap_or_default();

    db.with_transaction(|conn| {
        asignar_punto_tx(conn, &device, nid, &alias_limpio, es_pro, cajas_extra)
    })?;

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

/// Núcleo transaccional de la asignación de un punto (testeable sin AppHandle).
///
/// - Valida el negocio destino como siempre (existe, activo, no bloqueado).
/// - Si el dispositivo es NUEVO exige cupo de cajas con
///   `plan::validar_registro_punto`: sin cupo se rechaza con `CAJAS_LIMITE` y
///   no se inserta nada.
/// - Asigna negocio/alias y resincroniza bloqueos (plan y licencia).
fn asignar_punto_tx(
    conn: &rusqlite::Connection,
    device: &str,
    nid: Option<i64>,
    alias: &str,
    es_pro: bool,
    cajas_extra: Option<u32>,
) -> Result<(), String> {
    if let Some(n) = nid {
        let estado: Option<i64> = conn
            .query_row(
                "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
                rusqlite::params![n],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match estado {
            None => return Err(format!("El negocio {} no existe o está inactivo", n)),
            Some(b) if b != 0 => return Err(crate::plan::MSG_NEGOCIO_BLOQUEADO.to_string()),
            _ => {}
        }
    }
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        crate::plan::validar_registro_punto(conn, device, cajas_extra)
            .map_err(|e| format!("[{}] {}", crate::plan::CODIGO_CAJAS_LIMITE, e))?;
    }
    let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let bandera_negocio = if nid.is_some() { "si" } else { "no" };
    conn.execute(
        "INSERT INTO wifi_puntos
            (dispositivo_id, negocio_id, nombre, created_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(dispositivo_id) DO UPDATE SET
            negocio_id = CASE WHEN ?5 = 'si' THEN ?6 ELSE NULL END,
            nombre = CASE WHEN ?7 != '' THEN ?7 ELSE nombre END",
        rusqlite::params![device, nid, alias, ahora, bandera_negocio, nid, alias],
    )
    .map_err(|e| e.to_string())?;
    // La asignación a negocio o a tienda principal no altera el cupo por sí
    // misma: se resincronizan ambos bloqueos sin decisiones manuales.
    crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;
    Ok(())
}

/// «Mantener activa»: elige el punto WiFi que queda activo por licencia; si el
/// cupo está lleno intercambia con la caja activa más antigua (sin tocar el
/// bloqueo por plan/negocio).
#[tauri::command]
pub fn activar_wifi_punto_plan(
    app: AppHandle,
    db: State<Database>,
    dispositivo_id: String,
) -> Result<(), String> {
    let cajas_extra = db.licencia.validar()?.cajas_extra;
    let device = dispositivo_id.trim().to_string();
    if device.is_empty() {
        return Err("Falta el identificador del dispositivo".to_string());
    }
    db.with_transaction(|conn| crate::plan::activar_punto_wifi(conn, &device, cajas_extra))?;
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
    // Con licencia válida se resincroniza el cupo para liberar la caja
    // bloqueada por licencia más antigua; si es inválida no se tocan flags.
    let licencia = db
        .licencia
        .validar()
        .ok()
        .map(|l| (l.es_pro(), l.cajas_extra));
    let borrado = db.with_transaction(|conn| eliminar_punto_tx(conn, &device, licencia))?;
    state.quitar_dispositivo(&device);
    emitir(
        &app,
        "lan-punto-asignado",
        json!({ "dispositivo_id": device, "negocio_id": null }),
    );
    Ok(borrado)
}

/// Núcleo transaccional del olvido de un punto: borra la fila y, si la
/// licencia es válida, resincroniza bloqueos (el cupo libre desbloquea la caja
/// bloqueada por licencia más antigua). Con licencia inválida no toca flags.
fn eliminar_punto_tx(
    conn: &rusqlite::Connection,
    device: &str,
    licencia: Option<(bool, Option<u32>)>,
) -> Result<bool, String> {
    let n = conn
        .execute(
            "DELETE FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
        )
        .map_err(|e| e.to_string())?;
    if let Some((es_pro, cajas_extra)) = licencia {
        crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;
    }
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
            catalogo.get("ambito").and_then(|a| a.as_str()),
            Some("negocio"),
            "la foto del punto se identifica como negocio"
        );
        assert_eq!(
            catalogo.get("negocio_id").and_then(|n| n.as_i64()),
            Some(negocio_id)
        );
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
        assert_eq!(
            central.get("ambito").and_then(|a| a.as_str()),
            Some("principal")
        );
        assert_eq!(central.get("negocio_id").and_then(|n| n.as_i64()), Some(0));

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
                    en_linea: false,
                    bloqueado: false,
                    bloqueado_licencia: false,
                    bloqueado_plan: false,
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
                    en_linea: false,
                    bloqueado: false,
                    bloqueado_licencia: false,
                    bloqueado_plan: false,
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

    // ---- Tarea 03: cupo de cajas, bloqueos, códigos y en_linea ----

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

    fn bloqueado_licencia_de(conn: &rusqlite::Connection, device: &str) -> i64 {
        conn.query_row(
            "SELECT COALESCE(bloqueado_licencia,0) FROM wifi_puntos WHERE dispositivo_id=?1",
            rusqlite::params![device],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn total_puntos(conn: &rusqlite::Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM wifi_puntos", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn registro_nuevo_sin_cupo_no_inserta_y_existente_si_actualiza() {
        let (db, dir) = db_temp("registro");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-1', '', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();

            // Cupo lleno (1 móvil): la caja nueva se rechaza con CAJAS_LIMITE.
            let err = persistir_contacto_db_tx(
                &conn,
                "nueva",
                "Tel",
                "10.0.0.2",
                "2026-01-02 10:00:00",
                Some(0),
            )
            .unwrap_err();
            assert_eq!(err.codigo(), Some(crate::plan::CODIGO_CAJAS_LIMITE));
            assert_eq!(total_puntos(&conn), 1, "no se crea fila sin cupo");

            // Un punto existente (aunque esté bloqueado) sí actualiza contacto.
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id='p-1'",
                [],
            )
            .unwrap();
            persistir_contacto_db_tx(
                &conn,
                "p-1",
                "Tel 1",
                "10.0.0.3",
                "2026-01-02 11:00:00",
                Some(0),
            )
            .unwrap();
            let (veces, ip, bloqueado_licencia): (i64, String, i64) = conn
                .query_row(
                    "SELECT veces, ip, COALESCE(bloqueado_licencia,0)
                     FROM wifi_puntos WHERE dispositivo_id='p-1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(veces, 1, "el contacto existente incrementa veces");
            assert_eq!(ip, "10.0.0.3");
            assert_eq!(
                bloqueado_licencia, 1,
                "actualizar contacto no toca los flags"
            );
            assert_eq!(total_puntos(&conn), 1, "no se duplica la fila existente");

            // Con cupo libre se inserta con flags por defecto.
            persistir_contacto_db_tx(
                &conn,
                "nueva",
                "Tel",
                "10.0.0.2",
                "2026-01-03 10:00:00",
                Some(1),
            )
            .unwrap();
            let (bloqueado, bloqueado_licencia): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(bloqueado,0), COALESCE(bloqueado_licencia,0)
                     FROM wifi_puntos WHERE dispositivo_id='nueva'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!((bloqueado, bloqueado_licencia), (0, 0));

            // Legacy (None) no limita.
            persistir_contacto_db_tx(&conn, "legacy", "", "", "2026-01-04 10:00:00", None)
                .unwrap();
            assert_eq!(total_puntos(&conn), 3);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn venta_de_punto_bloqueado_por_licencia_no_toca_principal() {
        let (db, dir) = db_temp("bloqueo_licencia");
        {
            let conn = db.conn.lock().unwrap();
            let negocio_id = negocio_hijo(&conn, "Punto Bloqueado");
            let pid = producto_negocio(&conn, negocio_id, "Refresco 600ml", 10.0, 5.0, 15.0);
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 4, 0, 15.0, 'Unidades', '2026-10-20 10:00:00', '')",
                rusqlite::params![pid],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos
                    (dispositivo_id, negocio_id, nombre, created_at, bloqueado_licencia)
                 VALUES ('p-1', ?1, '', '2026-01-01 10:00:00', 1)",
                rusqlite::params![negocio_id],
            )
            .unwrap();

            let venta = venta_wifi("21", vec![("Refresco 600ml", 1.0, 15.0, 10.0)]);
            let err =
                importar_venta_punto(&conn, "d:p1", "Tel Punto", "p-1", &venta).unwrap_err();
            assert_eq!(
                err.codigo(),
                Some(crate::plan::CODIGO_CAJA_BLOQUEADA_LICENCIA)
            );

            let ventas_central: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
                .unwrap();
            let ventas_negocio: i64 = conn
                .query_row("SELECT COUNT(*) FROM negocio_sales", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ventas_central, 0, "no importa a la tienda principal");
            assert_eq!(ventas_negocio, 0);
            let stock_central: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![pid],
                    |r| r.get(0),
                )
                .unwrap();
            let stock_negocio: f64 = conn
                .query_row(
                    "SELECT cantidad FROM negocio_inventory
                     WHERE negocio_id=?1 AND product_id=?2",
                    rusqlite::params![negocio_id, pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((stock_central - 4.0).abs() < 0.01);
            assert!((stock_negocio - 5.0).abs() < 0.01);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn venta_de_punto_bloqueado_por_negocio_no_cae_a_principal() {
        let (db, dir) = db_temp("bloqueo_plan");
        {
            let conn = db.conn.lock().unwrap();
            let negocio_id = negocio_hijo(&conn, "Punto Inactivo");
            conn.execute(
                "UPDATE negocios SET activo=0 WHERE id=?1",
                rusqlite::params![negocio_id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, negocio_id, nombre, created_at, bloqueado)
                 VALUES ('p-2', ?1, '', '2026-01-01 10:00:00', 0)",
                rusqlite::params![negocio_id],
            )
            .unwrap();

            let (efectivo, info) = resolver_punto_operativo(&conn, "p-2");
            assert_eq!(
                efectivo, 0,
                "un punto bloqueado nunca resuelve a la tienda principal"
            );
            assert!(info.bloqueado_plan);
            assert!(!info.bloqueado_licencia);
            assert_eq!(
                info.negocio_id, negocio_id,
                "conserva el negocio asignado para la UI"
            );

            let venta = venta_wifi("22", vec![("Cualquiera", 1.0, 10.0, 5.0)]);
            let err =
                importar_venta_punto(&conn, "d:p2", "Tel Punto", "p-2", &venta).unwrap_err();
            assert_eq!(err.codigo(), Some(crate::plan::CODIGO_WIFI_BLOQUEADO));
            let ventas: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ventas, 0);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn venta_de_punto_activo_se_importa_al_negocio() {
        let (db, dir) = db_temp("punto_activo");
        {
            let conn = db.conn.lock().unwrap();
            let negocio_id = negocio_hijo(&conn, "Punto Activo");
            let pid = producto_negocio(&conn, negocio_id, "Sopa 250g", 4.0, 8.0, 7.0);
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                 VALUES (?1, 3, 0, 7.0, 'Unidades', '2026-10-20 10:00:00', '')",
                rusqlite::params![pid],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, negocio_id, nombre, created_at)
                 VALUES ('p-3', ?1, '', '2026-01-01 10:00:00')",
                rusqlite::params![negocio_id],
            )
            .unwrap();

            let venta = venta_wifi("23", vec![("Sopa 250g", 2.0, 7.0, 4.0)]);
            let v = importar_venta_punto(&conn, "d:p3", "Tel Punto", "p-3", &venta).unwrap();
            assert_eq!(v.negocio_id, negocio_id);
            assert!(!v.ya_importada);

            let ventas_central: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
                .unwrap();
            let ventas_negocio: i64 = conn
                .query_row("SELECT COUNT(*) FROM negocio_sales", [], |r| r.get(0))
                .unwrap();
            assert_eq!(ventas_central, 0, "la venta va al negocio, no a la central");
            assert_eq!(ventas_negocio, 1);
            let stock_central: f64 = conn
                .query_row(
                    "SELECT cantidad FROM store_inventory WHERE product_id=?1",
                    rusqlite::params![pid],
                    |r| r.get(0),
                )
                .unwrap();
            let stock_negocio: f64 = conn
                .query_row(
                    "SELECT cantidad FROM negocio_inventory
                     WHERE negocio_id=?1 AND product_id=?2",
                    rusqlite::params![negocio_id, pid],
                    |r| r.get(0),
                )
                .unwrap();
            assert!((stock_central - 3.0).abs() < 0.01, "central intacta");
            assert!((stock_negocio - 6.0).abs() < 0.01, "negocio descontado");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resultado_venta_serializa_codigo() {
        let fallo = ResultadoVenta {
            folio: "7".into(),
            ok: false,
            venta_id: None,
            ya_importada: false,
            aviso: None,
            error: Some("sin cupo".into()),
            codigo: Some(crate::plan::CODIGO_CAJAS_LIMITE.into()),
        };
        let v = serde_json::to_value(&fallo).unwrap();
        assert_eq!(v["codigo"], crate::plan::CODIGO_CAJAS_LIMITE);
        assert_eq!(v["error"], "sin cupo");
        assert_eq!(v["folio"], "7");
        assert_eq!(v["ok"], false);
        assert_eq!(v["ya_importada"], false);

        let exito = ResultadoVenta {
            folio: "8".into(),
            ok: true,
            venta_id: Some(3),
            ya_importada: false,
            aviso: None,
            error: None,
            codigo: None,
        };
        let v = serde_json::to_value(&exito).unwrap();
        assert!(v["codigo"].is_null(), "éxito sin código");
        assert_eq!(v["venta_id"], 3);
    }

    #[test]
    fn en_linea_usa_umbral_de_120_segundos() {
        assert!(esta_en_linea(Some(0)));
        assert!(esta_en_linea(Some(120)));
        assert!(!esta_en_linea(Some(121)));
        assert!(!esta_en_linea(None));
    }

    #[test]
    fn listar_puntos_rellena_en_linea_y_flags_de_bloqueo() {
        let (db, dir) = db_temp("listar_flags");
        {
            let conn = db.conn.lock().unwrap();
            let negocio_id = negocio_hijo(&conn, "Punto Listado");
            let ahora = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let viejo = (Local::now() - chrono::Duration::minutes(10))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string();
            conn.execute(
                "INSERT INTO wifi_puntos
                    (dispositivo_id, negocio_id, nombre, ultima_conexion, created_at, bloqueado_licencia)
                 VALUES ('dev-lic', NULL, '', ?1, ?1, 1)",
                rusqlite::params![ahora],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos
                    (dispositivo_id, negocio_id, nombre, ultima_conexion, created_at)
                 VALUES ('dev-viejo', ?1, '', ?2, ?2)",
                rusqlite::params![negocio_id, viejo],
            )
            .unwrap();

            let lista = listar_puntos_interno(&conn, &MemoriaDispositivos::new());
            let lic = lista.iter().find(|d| d.id == "dev-lic").unwrap();
            assert!(lic.en_linea);
            assert!(lic.bloqueado_licencia);
            assert!(!lic.bloqueado_plan);
            assert!(lic.bloqueado);
            let viejo = lista.iter().find(|d| d.id == "dev-viejo").unwrap();
            assert!(!viejo.en_linea);
            assert!(!viejo.bloqueado_licencia);
            assert!(!viejo.bloqueado_plan);
            assert!(!viejo.bloqueado);
            assert_eq!(lista[0].id, "dev-lic", "los en línea van primero");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bloqueo_combinado_prioriza_licencia_y_principal_no_bloquea_por_plan() {
        let ambos = PuntoInfo {
            negocio_id: 5,
            bloqueado_plan: true,
            bloqueado_licencia: true,
        };
        assert_eq!(
            ambos.codigo(),
            Some(crate::plan::CODIGO_CAJA_BLOQUEADA_LICENCIA),
            "con ambos bloqueos se informa primero el de licencia"
        );
        assert!(ambos.bloqueado());
        let plan = PuntoInfo {
            negocio_id: 5,
            bloqueado_plan: true,
            bloqueado_licencia: false,
        };
        assert_eq!(plan.codigo(), Some(crate::plan::CODIGO_WIFI_BLOQUEADO));
        let libre = PuntoInfo {
            negocio_id: 5,
            ..Default::default()
        };
        assert_eq!(libre.codigo(), None);
        assert!(!libre.bloqueado());

        let (db, dir) = db_temp("principal_flags");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos
                    (dispositivo_id, negocio_id, nombre, created_at, bloqueado, bloqueado_licencia)
                 VALUES ('pc', NULL, '', '2026-01-01 10:00:00', 1, 1)",
                [],
            )
            .unwrap();
            let info = info_punto(&conn, "pc");
            assert!(
                !info.bloqueado_plan,
                "la tienda principal nunca se bloquea por plan"
            );
            assert!(info.bloqueado_licencia);
            assert!(info.bloqueado());
            assert_eq!(resolver_punto_operativo(&conn, "pc").0, 0);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn asignacion_rechaza_caja_nueva_sin_cupo_y_permite_reasignar() {
        let (db, dir) = db_temp("asignar");
        {
            let conn = db.conn.lock().unwrap();
            let negocio_id = negocio_hijo(&conn, "Punto Asignado");
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, negocio_id, nombre, created_at)
                 VALUES ('p-1', ?1, '', '2026-01-01 10:00:00')",
                rusqlite::params![negocio_id],
            )
            .unwrap();

            // Caja nueva sin cupo: rechazo con CAJAS_LIMITE y sin fila.
            let err = asignar_punto_tx(&conn, "nueva", Some(negocio_id), "Alias", false, Some(0))
                .unwrap_err();
            assert!(
                err.contains(crate::plan::CODIGO_CAJAS_LIMITE),
                "mensaje: {}",
                err
            );
            assert_eq!(total_puntos(&conn), 1);

            // Aunque es_pro=true, el cupo WiFi depende de la licencia.
            let err = asignar_punto_tx(&conn, "nueva", Some(negocio_id), "", true, Some(0))
                .unwrap_err();
            assert!(err.contains(crate::plan::CODIGO_CAJAS_LIMITE));

            // Reasignar un dispositivo existente sí se permite.
            asignar_punto_tx(&conn, "p-1", Some(negocio_id), "Nuevo Alias", false, Some(0))
                .unwrap();
            let alias: String = conn
                .query_row(
                    "SELECT nombre FROM wifi_puntos WHERE dispositivo_id='p-1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(alias, "Nuevo Alias");

            // La asignación a tienda principal no consume cupo ni borra la fila.
            asignar_punto_tx(&conn, "p-1", None, "", false, Some(0)).unwrap();
            let nid: Option<i64> = conn
                .query_row(
                    "SELECT negocio_id FROM wifi_puntos WHERE dispositivo_id='p-1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(nid, None);

            // Con cupo libre se registra la nueva.
            asignar_punto_tx(&conn, "nueva", Some(negocio_id), "", false, Some(1)).unwrap();
            assert_eq!(total_puntos(&conn), 2);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn mantener_activa_intercambia_cupo_sin_tocar_bloqueo_plan() {
        let (db, dir) = db_temp("mantener");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-vieja', '', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-nueva', '', '2026-01-02 10:00:00')",
                [],
            )
            .unwrap();
            crate::plan::sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(bloqueado_licencia_de(&conn, "p-vieja"), 0);
            assert_eq!(bloqueado_licencia_de(&conn, "p-nueva"), 1);
            // Marca de plan/negocio que «Mantener activa» NO debe tocar.
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado=1 WHERE dispositivo_id='p-nueva'",
                [],
            )
            .unwrap();
        }

        db.with_transaction(|conn| crate::plan::activar_punto_wifi(conn, "p-nueva", Some(0)))
            .unwrap();

        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(
                bloqueado_licencia_de(&conn, "p-vieja"),
                1,
                "el intercambio bloquea a la activa más antigua"
            );
            assert_eq!(bloqueado_licencia_de(&conn, "p-nueva"), 0);
            let plan_nueva: i64 = conn
                .query_row(
                    "SELECT COALESCE(bloqueado,0) FROM wifi_puntos WHERE dispositivo_id='p-nueva'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(plan_nueva, 1, "«Mantener activa» no toca el bloqueo por plan");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn eliminar_punto_libera_cupo_y_desbloquea_el_mas_antiguo() {
        let (db, dir) = db_temp("eliminar");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-0', '', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-1', '', '2026-01-02 10:00:00')",
                [],
            )
            .unwrap();
            crate::plan::sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(bloqueado_licencia_de(&conn, "p-0"), 0);
            assert_eq!(bloqueado_licencia_de(&conn, "p-1"), 1);
        }

        let borrado = db
            .with_transaction(|conn| eliminar_punto_tx(conn, "p-0", Some((false, Some(0)))))
            .unwrap();
        assert!(borrado);
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(
                bloqueado_licencia_de(&conn, "p-1"),
                0,
                "el cupo libre desbloquea la caja bloqueada más antigua"
            );
        }

        // Sin licencia válida no se tocan los flags de licencia.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-2', '', '2026-01-03 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id='p-2'",
                [],
            )
            .unwrap();
        }
        db.with_transaction(|conn| eliminar_punto_tx(conn, "p-1", None))
            .unwrap();
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(
                bloqueado_licencia_de(&conn, "p-2"),
                1,
                "sin licencia válida no se tocan flags de licencia"
            );
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn respuesta_de_error_incluye_codigo_solo_si_existe() {
        let cupo = ErrorLan::codificado(
            crate::plan::CODIGO_CAJAS_LIMITE,
            "No hay cupo disponible",
        );
        let cuerpo = cuerpo_error(&cupo);
        assert_eq!(cuerpo["ok"], false);
        assert_eq!(cuerpo["codigo"], crate::plan::CODIGO_CAJAS_LIMITE);
        assert_eq!(cuerpo["error"], "No hay cupo disponible");

        let simple = cuerpo_error(&ErrorLan::Mensaje("falló".to_string()));
        assert_eq!(simple["ok"], false);
        assert!(simple.get("codigo").is_none());
        assert_eq!(simple["error"], "falló");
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

    // ---- Tarea 04: catálogo por ámbito y reemplazo autoritativo ----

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

    // ---- v2: /api/estado y /api/ops ----

    #[test]
    fn ventas_hoy_solo_trae_las_del_dia_local() {
        let (db, dir) = db_temp("estado_ventas_hoy");
        let hoy = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sales (id, total, dependiente, modo_pago, estado, created_at)
                 VALUES (1, 10.0, 'Ana', 'efectivo', 'completada', ?1),
                        (2, 20.0, 'Luis', 'credito', 'pendiente', ?1),
                        (3, 30.0, 'Viejo', 'efectivo', 'completada', '2000-01-01 10:00:00')",
                rusqlite::params![hoy],
            )
            .unwrap();
            let lista = ventas_hoy(&conn).unwrap();
            assert_eq!(lista.len(), 2, "solo las ventas del día local");
            assert_eq!(lista[0]["id"], 2, "más recientes primero");
            assert_eq!(lista[0]["estado"], "pendiente");
            assert_eq!(lista[0]["modo_pago"], "credito");
            assert_eq!(lista[1]["dependiente"], "Ana");
            assert_eq!(lista[1]["total"], 10.0);
            assert!(lista[1]["created_at"].is_string());
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn credito_resumen_incluye_items_y_pagos_del_contrato() {
        use crate::commands::sales::{CreditoPago, SaleItem, VentaCredito};
        let credito = VentaCredito {
            id: 7,
            total: 100.0,
            dependiente: "Ana".into(),
            cliente: "Juan".into(),
            cliente_id: Some(3),
            telefono: "555".into(),
            monto_pagado: 40.0,
            restante: 60.0,
            created_at: "2026-01-01 10:00:00".into(),
            items: vec![SaleItem {
                id: 1,
                sale_id: 7,
                product_id: 2,
                nombre: "Arroz".into(),
                cantidad: 2.0,
                precio_unitario: 50.0,
                subtotal: 100.0,
                precio_costo: 30.0,
                ganancia: 40.0,
            }],
            pagos: vec![CreditoPago {
                id: 9,
                monto: 40.0,
                modo_pago: "efectivo".into(),
                monto_efectivo: 40.0,
                monto_transferencia: 0.0,
                created_at: "2026-01-02 10:00:00".into(),
                metodo_pago: String::new(),
                referencia_pago: String::new(),
                comision_pago: 0.0,
                moneda_pago: String::new(),
                tasa_cambio: 0.0,
                monto_moneda_extranjera: 0.0,
            }],
        };
        let v = credito_resumen(&credito);
        assert_eq!(v["sale_id"], 7);
        assert_eq!(v["cliente"], "Juan");
        assert_eq!(v["total"], 100.0);
        assert_eq!(v["monto_pagado"], 40.0);
        assert_eq!(v["restante"], 60.0);
        assert_eq!(v["estado"], "pendiente");
        assert_eq!(v["items"][0]["nombre"], "Arroz");
        assert_eq!(v["items"][0]["cantidad"], 2.0);
        assert_eq!(v["items"][0]["subtotal"], 100.0);
        assert_eq!(v["pagos"][0]["id"], 9);
        assert_eq!(v["pagos"][0]["monto"], 40.0);
        assert!(
            v["pagos"][0]["metodo_pago"].is_null(),
            "metodo vacío se expone como null"
        );
    }

    #[test]
    fn parsea_lote_de_ops_y_sus_datos() {
        let lote: LoteOps = serde_json::from_value(json!({
            "dispositivo": "Tel Gerente",
            "dispositivo_id": "dev-1",
            "ops": [
                {"op_id": "a", "tipo": "abono", "fecha": "2026-01-01 10:00:00",
                 "datos": {"sale_id": 3, "monto": 10.0, "modo_pago": "efectivo"}},
                {"op_id": "b", "tipo": "cliente", "datos": {"nombre": "Ana"}},
                {"op_id": "c", "tipo": "caja_movimiento",
                 "datos": {"tipo": "ingreso", "monto": 5.0, "descripcion": "Cambio"}}
            ]
        }))
        .unwrap();
        assert_eq!(lote.dispositivo_id.as_deref(), Some("dev-1"));
        assert_eq!(lote.ops.len(), 3);

        let abono: DatosAbono = datos_de("abono", &lote.ops[0].datos).unwrap();
        assert_eq!(abono.sale_id, Some(3));
        assert_eq!(abono.monto, 10.0);
        assert_eq!(abono.modo_pago.as_deref(), Some("efectivo"));
        assert!(abono.monto_efectivo.is_none());
        assert!(abono.folio_local.is_none());

        let cliente: crate::commands::clientes::ClienteInput =
            datos_de("cliente", &lote.ops[1].datos).unwrap();
        assert_eq!(cliente.nombre, "Ana");
        assert!(cliente.telefono.is_none());

        let mov: DatosCajaMovimiento = datos_de("caja_movimiento", &lote.ops[2].datos).unwrap();
        assert_eq!(mov.tipo, "ingreso");
        assert_eq!(mov.monto, 5.0);

        // Datos incompletos: error tipado para el resultado, no pánico.
        let err = datos_de::<DatosAbono>("abono", &json!({"modo_pago": "efectivo"})).unwrap_err();
        assert_eq!(err.codigo(), Some(CODIGO_DATOS_INVALIDOS));
    }

    #[test]
    fn op_reservada_no_se_reaplica_y_guarda_referencia() {
        let (db, dir) = db_temp("ops_idempotencia");
        {
            let conn = db.conn.lock().unwrap();
            asegurar_tabla_wifi_ops(&conn).unwrap();
            // Idempotente al repetir la creación perezosa.
            asegurar_tabla_wifi_ops(&conn).unwrap();
        }
        assert_eq!(
            reservar_op(&db, "d:uno", "op-1", "abono").unwrap(),
            ReservaOp::Reservada
        );
        assert_eq!(
            reservar_op(&db, "d:uno", "op-1", "abono").unwrap(),
            ReservaOp::YaAplicada(None),
            "reservada pero aún sin referencia"
        );
        marcar_op(&db, "d:uno", "op-1", Some("venta:5")).unwrap();
        assert_eq!(
            reservar_op(&db, "d:uno", "op-1", "abono").unwrap(),
            ReservaOp::YaAplicada(Some("venta:5".into())),
            "el reintento devuelve la referencia sin reaplicar"
        );
        // Otro dispositivo conserva su propio espacio de op_id.
        assert_eq!(
            reservar_op(&db, "d:dos", "op-1", "abono").unwrap(),
            ReservaOp::Reservada
        );
        // Si la op falla se libera y el móvil puede reintentarla.
        liberar_op(&db, "d:dos", "op-1").unwrap();
        assert_eq!(
            reservar_op(&db, "d:dos", "op-1", "abono").unwrap(),
            ReservaOp::Reservada
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resuelve_sale_id_por_origen_y_folio() {
        let (db, dir) = db_temp("ops_folio");
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO sales (id, total, created_at, subida_lan)
                 VALUES (42, 100.0, '2026-01-01 10:00:00', 1)",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_imports (origen, folio, sale_id, created_at)
                 VALUES ('d:uno', 'F-7', 42, '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            assert_eq!(resolver_sale_id_por_folio(&conn, "d:uno", "F-7").unwrap(), 42);
            // Mismo folio en otro origen no coincide.
            let err = resolver_sale_id_por_folio(&conn, "d:dos", "F-7").unwrap_err();
            assert_eq!(err.codigo(), Some(CODIGO_CREDITO_NO_ENCONTRADO));
            // Folio inexistente.
            let err = resolver_sale_id_por_folio(&conn, "d:uno", "F-9").unwrap_err();
            assert_eq!(err.codigo(), Some(CODIGO_CREDITO_NO_ENCONTRADO));
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resultado_op_serializa_el_contrato() {
        let ok = ResultadoOp::exito("op-1".into(), Some("venta:5".into()));
        let v = serde_json::to_value(&ok).unwrap();
        assert_eq!(v["op_id"], "op-1");
        assert_eq!(v["ok"], true);
        assert!(v["error"].is_null());
        assert!(v["codigo"].is_null());
        assert_eq!(v["referencia"], "venta:5");

        let fallo = ResultadoOp::fallo("op-2", "sin crédito", Some(CODIGO_CREDITO_NO_ENCONTRADO));
        let v = serde_json::to_value(&fallo).unwrap();
        assert_eq!(v["op_id"], "op-2");
        assert_eq!(v["ok"], false);
        assert_eq!(v["error"], "sin crédito");
        assert_eq!(v["codigo"], "CREDITO_NO_ENCONTRADO");
        assert!(v["referencia"].is_null());
    }
}
