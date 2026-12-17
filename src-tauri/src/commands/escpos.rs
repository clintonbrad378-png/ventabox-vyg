use crate::commands::settings::{get_config_str, set_config_str};
use crate::database::Database;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::time::Duration;
use tauri::plugin::PluginHandle;
use tauri::State;
use tauri::Wry;

const PUERTO_DEFECTO: u32 = 9100;
const TIMEOUT_MS: u64 = 4000;
/// Ancho imprimible en puntos (203 dpi, papel estandar ESC/POS):
/// 58 mm ≈ 384 puntos, 80 mm ≈ 576 puntos.
const DOTS_58: usize = 384;
const DOTS_80: usize = 576;
/// Altura maxima del logo (16 mm) para no desperdiciar papel.
const LOGO_ALTO_MAX: usize = 128;

fn dots_ancho(ancho_mm: i64) -> usize {
    if ancho_mm == 58 { DOTS_58 } else { DOTS_80 }
}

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
    pub metodo_pago: Option<String>,
    #[serde(default)]
    pub referencia_pago: Option<String>,
    #[serde(default)]
    pub comision_pago: f64,
    #[serde(default)]
    pub moneda_pago: Option<String>,
    #[serde(default)]
    pub tasa_cambio: f64,
    #[serde(default)]
    pub monto_moneda_extranjera: f64,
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

    fn imagen(&mut self, bitmap: &[u8], ancho_bytes: usize, alto: usize) {
        // GS v 0 : imagen raster monocroma. xL/xH/yL/yH = ancho/alto en bytes/puntos.
        let x = ancho_bytes;
        let y = alto;
        self.out.extend_from_slice(&[
            0x1D, b'v', b'0', 0x00,
            (x & 0xFF) as u8, ((x >> 8) & 0xFF) as u8,
            (y & 0xFF) as u8, ((y >> 8) & 0xFF) as u8,
        ]);
        self.out.extend_from_slice(bitmap);
        self.vacia();
    }

    fn bold(&mut self, on: bool) {
        self.out.extend_from_slice(&[0x1B, b'E', if on { b'1' } else { b'0' }]);
    }

    fn doble(&mut self, on: bool) {
        // GS ! : doble ancho y alto (0x11) / normal (0x00).
        // OJO: el valor debe ser el byte 0x00; el caracter ASCII '0' (0x30)
        // activa el doble ancho y estropea todas las lineas siguientes.
        self.out
            .extend_from_slice(&[0x1D, b'!', if on { 0x11 } else { 0x00 }]);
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
        self.dos_con_ancho(izq, der, self.cols);
    }

    /// Maqueta dos columnas con un ancho explicito. Las lineas impresas a
    /// doble ancho deben maquetarse con la MITAD de columnas (GS ! duplica
    /// el ancho de cada caracter, asique una linea de N caracteres ocuparia
    /// 2N y se saldria del papel).
    fn dos_con_ancho(&mut self, izq: &str, der: &str, ancho: usize) {
        let d = sin_acentos(der);
        let der_len = d.chars().count();
        let izq_len_max = ancho.saturating_sub(der_len).saturating_sub(1);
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

/// Decodifica el logo guardado (base64 de un PNG/JPG) y lo convierte al
/// bitmap monocromo que la impresora entiende (1 bit por punto, dithering
/// Floyd-Steinberg para que los grises salgan bien en papel termico).
/// Devuelve (bytes_del_bitmap, bytes_por_linea, alto_en_puntos).
fn imagen_escpos(base64_logo: &str, dots_ancho: usize) -> Option<(Vec<u8>, usize, usize)> {
    use base64::Engine as _;
    use image::{imageops::FilterType, DynamicImage};

    let raw = base64::engine::general_purpose::STANDARD.decode(base64_logo.trim()).ok()?;
    let img = image::load_from_memory(&raw).ok()?;
    let gris: DynamicImage = img.grayscale();
    let luma = gris.to_luma8();
    let (w0, h0) = (luma.width() as usize, luma.height() as usize);
    if w0 == 0 || h0 == 0 {
        return None;
    }

    // Ajusta al ancho imprimible sin agrandar logos chicos.
    let escala = (dots_ancho as f64 / w0 as f64).min(1.0);
    let w_fit = ((w0 as f64 * escala) as usize).max(1);
    let h_fit = (((h0 as f64) * escala) as usize).max(1);
    let redim = if escala < 1.0 {
        image::imageops::resize(&luma, w_fit as u32, h_fit as u32, FilterType::Triangle)
    } else {
        luma
    };

    // Limita la altura (16 mm) reajustando proporcionalmente si hace falta.
    let (w, h) = if redim.height() as usize > LOGO_ALTO_MAX {
        let f = LOGO_ALTO_MAX as f64 / redim.height() as f64;
        (
            ((redim.width() as f64 * f) as usize).max(1),
            LOGO_ALTO_MAX,
        )
    } else {
        (redim.width() as usize, redim.height() as usize)
    };
    let final_img = if (w, h) != (redim.width() as usize, redim.height() as usize) {
        image::imageops::resize(&redim, w as u32, h as u32, FilterType::Triangle)
    } else {
        redim
    };

    // Dithering Floyd-Steinberg a 1 bit.
    let mut err = vec![0i32; w * h];
    for i in 0..(w * h) {
        err[i] = final_img.pixels().nth(i).map(|p| p.0[0] as i32).unwrap_or(0);
    }
    let mut bits = vec![0u8; ((w + 7) / 8) * h];
    let idx = |x: usize, y: usize| y * w + x;
    for y in 0..h {
        for x in 0..w {
            let viejo = err[idx(x, y)];
            let nuevo = if viejo >= 128 { 255 } else { 0 };
            let error = viejo - nuevo;
            if nuevo == 0 {
                // 0 = negro (punto quemado). MSB primero.
                bits[y * ((w + 7) / 8) + (x / 8)] |= 1 << (7 - (x % 8));
            }
            if x + 1 < w {
                err[idx(x + 1, y)] += error * 7 / 16;
            }
            if y + 1 < h {
                if x > 0 {
                    err[idx(x - 1, y + 1)] += error * 3 / 16;
                }
                err[idx(x, y + 1)] += error * 5 / 16;
                if x + 1 < w {
                    err[idx(x + 1, y + 1)] += error * 1 / 16;
                }
            }
        }
    }
    Some((bits, (w + 7) / 8, h))
}

fn construir_ticket(
    p: &TicketPayload,
    cols: usize,
    logo: Option<(Vec<u8>, usize, usize)>,
) -> Vec<u8> {
    let mut t = TicketBuilder::nuevo(cols);
    if let Some((bits, ab, alto)) = logo {
        t.imagen(&bits, ab, alto);
    }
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
    // La linea doble se maqueta a la mitad de columnas: GS ! duplica el
    // ancho de cada caracter; 16 caracteres a doble = 32 columnas reales.
    t.dos_con_ancho("TOTAL", &format!("${:.2}", p.total), (t.cols / 2).max(10));
    t.doble(false);
    t.bold(false);
    fn etiqueta_metodo(metodo: &str) -> &'static str {
        match metodo.trim().to_lowercase().as_str() {
            "transferencia" => "Transferencia",
            "transfermovil" => "Transfermovil",
            "enzona" => "EnZona",
            "mlc" => "MLC",
            "zelle" => "Zelle",
            "efectivo" => "Efectivo",
            _ => "",
        }
    }
    if p.modo_pago.as_deref() == Some("mixto") {
        t.dos("Pago", "MIXTO");
    }
    if let Some(m) = p.metodo_pago.as_deref() {
        let etiqueta = etiqueta_metodo(m);
        if !etiqueta.is_empty() && m != "efectivo" {
            t.dos("Metodo", etiqueta);
        }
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
    if let Some(referencia) = p.referencia_pago.as_deref() {
        let referencia = referencia.trim();
        if !referencia.is_empty() {
            t.dos("Referencia", &truncar(referencia, 24).trim_end().to_string());
        }
    }
    if p.comision_pago > 0.005 {
        t.dos("Comision", &format!("${:.2}", p.comision_pago));
    }
    if p.monto_moneda_extranjera > 0.005 {
        let moneda = p.moneda_pago.as_deref().unwrap_or("").trim();
        let etiqueta = if moneda.is_empty() {
            "Equivale".to_string()
        } else {
            format!("Equivale ({})", moneda)
        };
        t.dos(&etiqueta, &format!("{:.2}", p.monto_moneda_extranjera));
        if p.tasa_cambio > 0.0 && (p.tasa_cambio - 1.0).abs() > 0.0001 {
            t.dos("Tasa", &format!("{:.2}", p.tasa_cambio));
        }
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

#[cfg(test)]
mod test_terminales {
    use super::*;

    fn payload_ejemplo() -> TicketPayload {
        TicketPayload {
            negocio: Some("Ventas Doña Julia".to_string()),
            id: Some(42),
            fecha: Some("01/11/2026 10:30".to_string()),
            dependiente: Some("Ana".to_string()),
            modo_pago: Some("mixto".to_string()),
            monto_transferencia: 2.0,
            monto_efectivo: 2.8,
            efectivo_recibido: Some(3.0),
            cambio: Some(0.2),
            metodo_pago: Some("transfermovil".to_string()),
            referencia_pago: Some("REF-123".to_string()),
            comision_pago: 0.1,
            moneda_pago: Some("CUP".to_string()),
            tasa_cambio: 1.0,
            monto_moneda_extranjera: 0.0,
            items: vec![TicketItem {
                nombre: "Gaseosa 500 ml".to_string(),
                cantidad: 2.0,
                precio_unitario: 1.5,
                subtotal: 3.0,
            }],
            total: 4.8,
        }
    }

    fn texto(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn ticket_empieza_con_reset() {
        let b = construir_ticket(&payload_ejemplo(), 32, None);
        // ESC @ seguido del salto de linea inicial
        assert_eq!(&b[0..2], &[0x1B, b'@']);
        assert_eq!(b[2], b'\n');
    }

    #[test]
    fn total_doble_y_luego_normal() {
        // GS ! 0x11 (doble) alrededor del TOTAL y GS ! 0x00 (normal)
        // despues; el ASCII '0' (0x30) era el bug que dejaba el doble
        // ancho activo en medio ticket.
        let b = construir_ticket(&payload_ejemplo(), 32, None);
        let t = texto(&b);
        let doble = [0x1Du8, b'!', 0x11];
        let normal = [0x1Du8, b'!', 0x00];
        let i_doble = b.windows(3).position(|w| w == &doble).expect("falta GS! doble");
        let i_normal = b.windows(3).position(|w| w == &normal).expect("falta GS! normal");
        let pos_total = t.find("TOTAL").expect("falta TOTAL");
        assert!(i_doble < pos_total, "doble antes de TOTAL");
        assert!(i_normal > pos_total, "normal despues de TOTAL");
        // La linea del TOTAL (doble ancho) debe caber en la mitad de
        // columnas; si maqueta al ancho completo termina ocupando el doble
        // y se sale del papel 58mm. Se mide solo el texto desde "TOTAL"
        // hasta el fin de linea (sin los comandos ESC/GS que van antes).
        let desde_total = &t[pos_total..];
        let linea_total = desde_total.split('\n').next().expect("linea de TOTAL");
        assert!(
            linea_total.chars().count() <= 16,
            "la linea doble ({:?}) ocupa {} columnas reales en papel de 32",
            linea_total,
            linea_total.chars().count() * 2
        );
        assert!(linea_total.contains("$4.80"), "debe incluir el monto");
        // ninguna secuencia GS ! 0x30 (caracter '0' mal usado):
        let malo = [0x1Du8, b'!', 0x30];
        assert!(
            !b.windows(3).any(|w| w == &malo),
            "GS! 0x30 activa doble ancho por accidente"
        );
    }

    #[test]
    fn logo_raster_con_encabezado() {
        let mut t = TicketBuilder::nuevo(32);
        t.imagen(&vec![0xFFu8; 4 * 8], 4, 8);
        let header = [0x1Du8, b'v', b'0', 0x00];
        assert!(
            t.out.windows(4).any(|w| w == &header),
            "falta encabezado GS v 0"
        );
    }

    #[test]
    fn corte_parcial_al_final() {
        let b = construir_ticket(&payload_ejemplo(), 32, None);
        let corte = [0x1Du8, b'V', 0x42, 0x00];
        let pos = b.windows(4).position(|w| w == &corte).expect("falta corte");
        assert_eq!(pos, b.len() - 4, "el corte debe ser el ultimo comando");
    }

    #[test]
    fn ancho_58_32_y_80_48() {
        assert_eq!(ancho_papel(Some(58)), 32);
        assert_eq!(ancho_papel(Some(80)), 48);
        assert_eq!(ancho_papel(None), 48);
        assert_eq!(ancho_papel(Some(999)), 48);
    }
}

async fn enviar_ticket(
    db: State<'_, Database>,
    motor: State<'_, MotorBt>,
    p: TicketPayload,
) -> Result<String, String> {
    let (ip_str, puerto, ancho, bt_dir, logo_b64) = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let ip = get_config_str(&conn, "ticket_printer_ip")?;
        let puerto = get_config_str(&conn, "ticket_printer_port")?;
        let ancho = get_config_str(&conn, "print_width")?;
        let bt = get_config_str(&conn, "ticket_printer_bt")?;
        let logo = get_config_str(&conn, "ticket_logo")?;
        (ip, puerto, ancho, bt, logo)
    };
    let mm = ancho.and_then(|s| s.trim().parse().ok()).unwrap_or(80);
    let cols = ancho_papel(Some(mm));
    let logo = logo_b64
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| imagen_escpos(&s, dots_ancho(mm)));
    let bytes = construir_ticket(&p, cols, logo);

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
    use base64::Engine as _;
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
        metodo_pago: None,
        referencia_pago: None,
        comision_pago: 0.0,
        moneda_pago: None,
        tasa_cambio: 0.0,
        monto_moneda_extranjera: 0.0,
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

#[cfg(target_os = "android")]
#[derive(Debug, Deserialize)]
struct RespuestaListaBt {
    dispositivos: Vec<BtDispositivo>,
}

#[cfg(target_os = "android")]
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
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
