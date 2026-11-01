use crate::commands::settings::{get_config_str, set_config_str};
use crate::database::Database;
#[cfg(target_os = "android")]
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;
use tauri::plugin::PluginHandle;
use tauri::State;
use tauri::Wry;

const PUERTO_DEFECTO: u32 = 9100;
const TIMEOUT_MS: u64 = 4000;

/// Puente hacia el plugin nativo Android (ImpresoraBtPlugin).
/// En escritorio el puente es None y las rutas Bluetooth no están disponibles.
pub struct MotorBt {
    pub puente: Option<PluginHandle<Wry>>,
}

#[derive(Debug, Deserialize)]
pub struct TicketItem {
    pub nombre: String,
    #[serde(default)]
    pub cantidad: f64,
    #[serde(default)]
    pub precio_unitario: f64,
    #[serde(default)]
    pub subtotal: f64,
}

#[derive(Debug, Deserialize)]
pub struct TicketPayload {
    #[serde(default)]
    pub negocio: Option<String>,
    #[serde(default)]
    pub id: Option<i64>,
    #[serde(default)]
    pub fecha: Option<String>,
    #[serde(default)]
    pub dependiente: Option<String>,
    #[serde(default)]
    pub modo_pago: Option<String>,
    #[serde(default)]
    pub monto_transferencia: f64,
    #[serde(default)]
    pub monto_efectivo: f64,
    #[serde(default)]
    pub efectivo_recibido: Option<f64>,
    #[serde(default)]
    pub cambio: Option<f64>,
    #[serde(default)]
    pub items: Vec<TicketItem>,
    #[serde(default)]
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct ImpresoraConfig {
    pub ip: Option<String>,
    pub port: Option<u32>,
    pub bt: Option<String>,
    pub bt_nombre: Option<String>,
}

fn sin_acentos(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let base = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' | 'ń' => 'n',
            'ç' | 'ć' => 'c',
            'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => 'A',
            'É' | 'È' | 'Ë' | 'Ê' => 'E',
            'Í' | 'Ì' | 'Ï' | 'Î' => 'I',
            'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => 'O',
            'Ú' | 'Ù' | 'Ü' | 'Û' => 'U',
            'Ñ' | 'Ń' => 'N',
            'Ç' | 'Ć' => 'C',
            '–' | '—' => '-',
            '«' | '»' | '“' | '”' => '"',
            '‘' | '’' => '\'',
            _ => c,
        };
        if base.is_ascii() && !base.is_control() {
            out.push(base);
        }
    }
    out
}

fn truncar(s: &str, n: usize) -> String {
    let limpio = sin_acentos(s);
    let mut out: String = limpio.chars().take(n).collect();
    while out.chars().count() < n {
        out.push(' ');
    }
    out
}

fn cantidad_fmt(n: f64) -> String {
    if (n - n.round()).abs() < 1e-9 {
        format!("{:.0}", n)
    } else {
        format!("{:.2}", n)
    }
}

struct TicketBuilder {
    cols: usize,
    out: Vec<u8>,
}

impl TicketBuilder {
    fn nuevo(cols: usize) -> Self {
        let mut out = Vec::new();
        // ESC @ : reinicio de impresora
        out.extend_from_slice(&[0x1B, b'@']);
        out.extend_from_slice(b"\n");
        TicketBuilder { cols, out }
    }

    fn bold(&mut self, on: bool) {
        self.out.extend_from_slice(&[0x1B, b'E', if on { b'1' } else { b'0' }]);
    }

    fn doble(&mut self, on: bool) {
        // GS ! : doble ancho y alto (0x11) / normal (0x00)
        self.out.extend_from_slice(&[0x1D, b'!', if on { 0x11 } else { b'0' }]);
    }

    fn linea(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
        self.out.push(b'\n');
    }

    fn centrada(&mut self, s: &str) {
        let t = sin_acentos(s);
        let len = t.chars().count();
        self.linea(&if len < self.cols {
            let pad = (self.cols - len) / 2;
            format!("{}{}", " ".repeat(pad), t)
        } else {
            t
        });
    }

    fn separador(&mut self) {
        self.linea(&"-".repeat(self.cols));
    }

    fn vacia(&mut self) {
        self.linea("");
    }

    fn dos(&mut self, izq: &str, der: &str) {
        let d = sin_acentos(der);
        let der_len = d.chars().count();
        let izq_len_max = self.cols.saturating_sub(der_len).saturating_sub(1);
        let i = truncar(izq, izq_len_max);
        let i_trim = i.trim_end().to_string();
        let pad_may = izq_len_max.saturating_sub(i_trim.chars().count());
        let izq_final = format!("{}{}", i_trim, " ".repeat(pad_may + 1));
        self.linea(&format!("{}{}", izq_final, d));
    }

    fn finalizar(&mut self) -> Vec<u8> {
        self.vacia();
        self.vacia();
        self.vacia();
        // GS V 66 0 : corte parcial
        self.out.extend_from_slice(&[0x1D, b'V', 0x42, 0x00]);
        self.out.clone()
    }
}

fn construir_ticket(p: &TicketPayload, cols: usize) -> Vec<u8> {
    let mut t = TicketBuilder::nuevo(cols);
    t.bold(true);
    t.centrada(p.negocio.as_deref().unwrap_or("VentaBox Inventario"));
    t.bold(false);
    if let Some(f) = &p.fecha {
        t.centrada(f);
    }
    match p.id {
        Some(id) => t.centrada(&format!("VENTA #{id}")),
        None => t.centrada("COMPROBANTE"),
    }
    if let Some(d) = &p.dependiente {
        if !d.trim().is_empty() {
            t.dos("Atendido por:", &truncar(d, 20).trim_end().to_string());
        }
    }
    t.vacia();
    t.separador();
    for it in &p.items {
        let nombre = truncar(&it.nombre, t.cols).trim_end().to_string();
        t.linea(&nombre);
        let sub = format!("${:.2}", it.subtotal);
        let detalle = format!("{} x ${:.2}", cantidad_fmt(it.cantidad), it.precio_unitario);
        t.dos(&detalle, &sub);
    }
    t.separador();
    t.bold(true);
    t.doble(true);
    t.dos("TOTAL", &format!("${:.2}", p.total));
    t.doble(false);
    t.bold(false);
    if p.modo_pago.as_deref() == Some("mixto") {
        t.dos("Pago", "MIXTO");
    }
    if let Some(r) = p.efectivo_recibido.filter(|r| r > &0.0) {
        t.dos("Recibido", &format!("${:.2}", r));
    }
    if p.monto_transferencia > 0.0 {
        t.dos("Transferencia", &format!("${:.2}", p.monto_transferencia));
    }
    if p.monto_efectivo > 0.0 {
        t.dos("Efectivo", &format!("${:.2}", p.monto_efectivo));
    }
    if let Some(c) = p.cambio.filter(|c| c >= &0.0) {
        t.dos("CAMBIO", &format!("${:.2}", c));
    }
    t.vacia();
    t.centrada("Gracias por su compra");
    t.finalizar()
}

fn ancho_papel(cols_from_db: Option<i64>) -> usize {
    if cols_from_db == Some(58) {
        32
    } else {
        48
    }
}

async fn enviar_ticket(
    db: State<'_, Database>,
    motor: State<'_, MotorBt>,
    p: TicketPayload,
) -> Result<String, String> {
    let (ip_str, puerto, ancho, bt_dir) = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let ip = get_config_str(&conn, "ticket_printer_ip")?;
        let puerto = get_config_str(&conn, "ticket_printer_port")?;
        let ancho = get_config_str(&conn, "print_width")?;
        let bt = get_config_str(&conn, "ticket_printer_bt")?;
        (ip, puerto, ancho, bt)
    };
    let cols = ancho_papel(ancho.and_then(|s| s.trim().parse().ok()));
    let bytes = construir_ticket(&p, cols);

    if let Some(direccion) = bt_dir.filter(|s| !s.trim().is_empty()) {
        if let Some(puente) = motor.puente.as_ref() {
            return enviar_bt(puente, direccion.trim(), &bytes).await;
        }
    }

    let Some(ip_cfg) = ip_str.filter(|s| !s.trim().is_empty()) else {
        return Err("No hay impresora configurada. En Configuración > Impresión de Tickets elige la impresora Bluetooth (emparejada al teléfono) o pon la IP de una impresora WiFi.".to_string());
    };
    let ip: IpAddr = ip_cfg
        .trim()
        .parse()
        .map_err(|e| format!("La IP guardada no es válida: {}", e))?;
    let port: u32 = puerto
        .as_deref()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(PUERTO_DEFECTO);
    let resultado = tauri::async_runtime::spawn_blocking(move || {
        let addr = SocketAddr::new(ip, port as u16);
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(TIMEOUT_MS))
            .map_err(|e| {
                format!(
                    "No se pudo conectar a {ip}:{port}: {e}. Verifica que la impresora esté encendida y conectada a la misma red WiFi que el dispositivo."
                )
            })?;
        stream
            .set_write_timeout(Some(Duration::from_millis(TIMEOUT_MS)))
            .map_err(|e| e.to_string())?;
        stream.write_all(&bytes).map_err(|e| {
            format!("La conexión con la impresora se interrumpió: {e}")
        })?;
        let _ = stream.flush();
        drop(stream);
        Ok::<(), String>(())
    });
    resultado
        .await
        .map_err(|e| format!("Error interno al imprimir: {e}"))??;
    Ok("Ticket enviado a la impresora".to_string())
}

#[cfg(target_os = "android")]
async fn enviar_bt(
    puente: &PluginHandle<Wry>,
    direccion: &str,
    bytes: &[u8],
) -> Result<String, String> {
    let datos = base64::engine::general_purpose::STANDARD.encode(bytes);
    let _: RespuestaOk = puente
        .run_mobile_plugin_async(
            "imprimir",
            serde_json::json!({ "direccion": direccion, "datos": datos }),
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok("Ticket enviado por Bluetooth".to_string())
}

#[cfg(not(target_os = "android"))]
async fn enviar_bt(
    _puente: &PluginHandle<Wry>,
    _direccion: &str,
    _bytes: &[u8],
) -> Result<String, String> {
    Err("La impresión Bluetooth solo está disponible en la app de Android".to_string())
}

#[tauri::command]
pub async fn imprimir_ticket_escpos(
    db: State<'_, Database>,
    motor: State<'_, MotorBt>,
    venta: TicketPayload,
) -> Result<String, String> {
    enviar_ticket(db, motor, venta).await
}

#[tauri::command]
pub async fn probar_impresora_escpos(
    db: State<'_, Database>,
    motor: State<'_, MotorBt>,
) -> Result<String, String> {
    let payload = TicketPayload {
        negocio: Some("PRUEBA DE IMPRESION".to_string()),
        id: None,
        fecha: Some("VentaBox Inventario".to_string()),
        dependiente: None,
        modo_pago: None,
        monto_transferencia: 0.0,
        monto_efectivo: 0.0,
        efectivo_recibido: None,
        cambio: None,
        items: vec![TicketItem {
            nombre: "Ticket de prueba".to_string(),
            cantidad: 1.0,
            precio_unitario: 0.0,
            subtotal: 0.0,
        }],
        total: 0.0,
    };
    enviar_ticket(db, motor, payload).await
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BtDispositivo {
    pub nombre: String,
    pub address: String,
}

#[derive(Debug, Deserialize)]
struct RespuestaListaBt {
    dispositivos: Vec<BtDispositivo>,
}

#[derive(Debug, Deserialize)]
struct RespuestaOk {
    #[serde(default)]
    ok: Option<bool>,
}

#[cfg(target_os = "android")]
#[tauri::command]
pub async fn ble_listar_impresoras(motor: State<'_, MotorBt>) -> Result<Vec<BtDispositivo>, String> {
    let puente = motor
        .puente
        .as_ref()
        .ok_or("Este teléfono no tiene Bluetooth disponible")?;
    let res: RespuestaListaBt = puente
        .run_mobile_plugin_async("listar", serde_json::json!({}))
        .await
        .map_err(|e| e.to_string())?;
    Ok(res.dispositivos)
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn ble_listar_impresoras(_motor: State<'_, MotorBt>) -> Result<Vec<BtDispositivo>, String> {
    Err("Solo disponible en la app de Android".to_string())
}

#[tauri::command]
pub fn get_ticket_printer(db: State<Database>) -> Result<ImpresoraConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let ip = get_config_str(&conn, "ticket_printer_ip")?
        .filter(|s| !s.trim().is_empty());
    let port = get_config_str(&conn, "ticket_printer_port")?
        .and_then(|s| s.trim().parse().ok());
    let bt = get_config_str(&conn, "ticket_printer_bt")?
        .filter(|s| !s.trim().is_empty());
    let bt_nombre = get_config_str(&conn, "ticket_printer_bt_nombre")?
        .filter(|s| !s.trim().is_empty());
    Ok(ImpresoraConfig { ip, port, bt, bt_nombre })
}

#[tauri::command]
pub fn set_ticket_printer_bt(
    db: State<Database>,
    direccion: Option<String>,
    nombre: Option<String>,
) -> Result<(), String> {
    db.licencia.validar()?;
    let dir = direccion
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty());
    if let Some(m) = &dir {
        let valida = m.len() == 17
            && m.split(':').count() == 6
            && m.chars().enumerate().all(|(i, c)| (i % 3 == 2) == (c == ':'));
        if !valida {
            return Err("La direccion Bluetooth no tiene formato MAC (ej.: 00:11:22:33:44:55)".to_string());
        }
    }
    let nome = nombre.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "ticket_printer_bt", dir.as_deref().unwrap_or(""))?;
    set_config_str(
        &conn,
        "ticket_printer_bt_nombre",
        nome.as_deref().unwrap_or(""),
    )?;
    Ok(())
}

#[tauri::command]
pub fn set_ticket_printer(
    db: State<Database>,
    ip: Option<String>,
    port: Option<u32>,
) -> Result<(), String> {
    db.licencia.validar()?;
    let ip_limpia = ip.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if let Some(addr) = &ip_limpia {
        addr.parse::<IpAddr>()
            .map_err(|e| format!("La IP no es válida: {e}"))?;
    }
    if let Some(p) = port {
        if p == 0 || p > 65535 {
            return Err("El puerto debe ser un número entre 1 y 65535".to_string());
        }
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    set_config_str(&conn, "ticket_printer_ip", ip_limpia.as_deref().unwrap_or(""))?;
    set_config_str(
        &conn,
        "ticket_printer_port",
        &port.unwrap_or(PUERTO_DEFECTO).to_string(),
    )?;
    Ok(())
}
