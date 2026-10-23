//! Transferencia de ventas por WiFi (red local).
//!
//! Cada dispositivo (móvil del dependiente o computadora del gerente) ejecuta esta
//! misma app. Dos roles posibles:
//!
//! - **Receptor (computadora del gerente)**: expone un pequeño servidor HTTP
//!   en la red local (`std::net::TcpListener`), protegido con PIN de sesión.
//!   Los móviles le envían sus ventas y la computadora las importa con la misma
//!   lógica del negocio: coincidencia de productos por nombre (crea los que
//!   falten), descuento de stock de tienda, caja, historial y movimientos.
//! - **Emisor (móvil del dependiente)**: guarda en cola las ventas locales
//!   (`sales.subida_lan = 0`, solo en builds móviles) y, al final del turno,
//!   las envía HTTP POST al servidor de la computadora. Solo se marcan como
//!   enviadas las ventas que la computadora confirmó; la idempotencia vive en
//!   `wifi_imports(origen, folio)` así que los reintentos no duplican ventas.
//!
//! El punto de acceso WiFi se activa en el teléfono (Android: *Hotspot* /
//! *Zona Wi-Fi*) y la computadora se conecta a esa red; el servidor sigue
//! corriendo en la computadora del gerente. La app solo necesita que ambos
//! equipos compartan red.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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

// ---------------------------------------------------------------------------
// Estado del servidor en la app
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct LanServerState {
    servidor: Mutex<Option<ServidorActivo>>,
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
        if hotspot { 0 } else { 1 }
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
    let puerto = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    let detener = Arc::new(AtomicBool::new(false));
    std::thread::spawn({
        let pin = pin.clone();
        let detener = detener.clone();
        move || atender_conexiones(app, listener, pin, detener)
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
fn atender_conexiones(app: AppHandle, listener: TcpListener, pin: String, detener: Arc<AtomicBool>) {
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
// Servidor HTTP minimalista (endpoints propios, JSON, una petición por
// conexión con `Connection: close`)
// ---------------------------------------------------------------------------

struct Peticion {
    metodo: String,
    ruta: String,
    pin: Option<String>,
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
    let mut content_length = 0usize;
    for linea in lineas {
        if let Some((k, v)) = linea.split_once(':') {
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim().to_string();
            if k == "x-vb-pin" {
                pin = Some(v);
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

    Ok(Peticion { metodo, ruta, pin, body })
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
    let resultado = (|| -> Result<(), String> {
        let peticion = leer_peticion(&stream)?;
        if peticion.pin.as_deref().unwrap_or("") != pin {
            responder(&stream, 401, &json!({"ok": false, "error": "PIN incorrecto"}));
            return Ok(());
        }
        match (peticion.metodo.as_str(), peticion.ruta.as_str()) {
            ("POST", "/api/ping") => {
                let negocio: String = {
                    let db = app.state::<Database>();
                    let conn = db.conn.lock().map_err(|e| e.to_string())?;
                    conn.query_row(
                        "SELECT value FROM app_config WHERE key='business_name'",
                        [],
                        |row| row.get(0),
                    )
                    .unwrap_or_else(|_| "VentaBox Inventario".to_string())
                };
                responder(
                    &stream,
                    200,
                    &json!({
                        "ok": true,
                        "negocio": negocio,
                        "version": env!("CARGO_PKG_VERSION"),
                    }),
                );
                Ok(())
            }
            ("POST", "/api/ventas") => {
                let lote: LoteWifi = serde_json::from_slice(&peticion.body)
                    .map_err(|e| format!("JSON inválido: {}", e))?;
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

    let mut resultados = Vec::with_capacity(lote.ventas.len());
    for venta in &lote.ventas {
        let resultado = db.with_transaction(|conn| importar_venta(conn, &origen, &dispositivo, venta));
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
        .unwrap_or_else(|| "efectivo".to_string());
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
                crate::commands::pricing::registrar_observacion_costo(conn, id, costo_item, cantidad, &now)?;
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
                    Some(format!("Producto '{}' creado (no existía)", nombre_normalizado)),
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
            conn.execute(
                "DELETE FROM store_inventory WHERE product_id=?1 AND cantidad <= 0",
                rusqlite::params![product_id],
            )
            .map_err(|e| e.to_string())?;
        }

        filas.push((product_id, nombre, cantidad, precio_venta, precio_costo, aviso));
    }

    // Totales (recalculados aquí para que computadora y teléfono coincidan).
    let mut total = 0.0;
    for (_, _, cantidad, precio_venta, _, _) in &filas {
        total = r2(total + r2(precio_venta * cantidad));
    }

    let monto_transferencia = r2(venta.monto_transferencia.unwrap_or(0.0).max(0.0));
    let monto_efectivo = r2(venta.monto_efectivo.unwrap_or(0.0).max(0.0));
    if modo_pago == "mixto" && (monto_transferencia + monto_efectivo - total).abs() > 0.01 {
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

    let aviso = if avisos.is_empty() { None } else { Some(avisos.join("; ")) };
    Ok((sale_id, false, aviso))
}

// ---------------------------------------------------------------------------
// Cliente HTTP (móvil o cualquier equipo emisor)
// ---------------------------------------------------------------------------

const TIMEOUT_CONEXION: Duration = Duration::from_secs(6);
const TIMEOUT_ENVIO: Duration = Duration::from_secs(90);

fn http_post_json(url: &str, pin: &str, body: &Value) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new().timeout(TIMEOUT_ENVIO).build();
    let response = agent
        .post(url)
        .timeout(TIMEOUT_CONEXION)
        .set("X-VB-Pin", pin)
        .send_json(body.clone())
        .map_err(|e| match e {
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

#[tauri::command]
pub fn lan_guardar_servidor(db: State<Database>, destino: ServidorDestino) -> Result<(), String> {
    validar_destino(&destino)?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    for (key, valor) in [
        ("lan_cliente_ip", destino.ip.trim().to_string()),
        ("lan_cliente_puerto", destino.puerto.to_string()),
        ("lan_cliente_pin", destino.pin.trim().to_string()),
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
pub fn lan_obtener_servidor(db: State<Database>) -> Result<Option<ServidorDestino>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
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
            Ok(Some(ServidorDestino { ip, puerto, pin }))
        }
        _ => Ok(None),
    }
}

#[derive(Debug, Serialize)]
pub struct PingResultado {
    pub negocio: String,
    pub version: String,
}

#[tauri::command]
pub fn lan_probar_conexion(destino: ServidorDestino) -> Result<PingResultado, String> {
    validar_destino(&destino)?;
    let url = format!("http://{}:{}/api/ping", destino.ip.trim(), destino.puerto);
    let respuesta = http_post_json(&url, destino.pin.trim(), &json!({}))?;
    let ok = respuesta.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);
    if !ok {
        return Err("El servidor no aceptó la conexión".to_string());
    }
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
    })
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
                    row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?,
                    row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?,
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
    let dispositivo_local = dispositivo_id(&db)?;
    let pendientes = recoger_pendientes(&db)?;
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
    let respuesta = http_post_json(&url, destino.pin.trim(), &payload)?;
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
            let ok = resultado.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);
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
                .query_row("SELECT COUNT(*) FROM sale_items WHERE sale_id=?1", [sale_id], |r| r.get(0))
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
                .query_row("SELECT total FROM sales WHERE id=?1", [sale_id], |r| r.get(0))
                .unwrap();
            assert!((total - 49.0).abs() < 0.01, "total: {}", total);
        }

        fs::remove_dir_all(&dir).ok();
    }
}
