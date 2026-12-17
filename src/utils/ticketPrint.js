import { invoke } from "@tauri-apps/api/core";
import { applyTicketPage } from "./print";

// Impresión de tickets con tres rutas (decididas también en el backend):
// 1) Impresora Bluetooth guardada (Android): Rust construye el ticket en
//    ESC/POS y el puente nativo lo escribe en el socket SPP de la impresora
//    emparejada al teléfono. Un solo toque, sin apps externas.
// 2) Impresora térmica WiFi configurada (IP en Configuración): ESC/POS por
//    TCP (puerto 9100). Funciona en Android y en PC.
// 3) Sin ninguna: en PC se usa el diálogo de impresión del sistema
//    (window.print()); en Android eso no existe (el WebView ignora
//    window.print()), así que se avisa con un error claro.

export function esAndroid() {
  return typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
}

let impresoraCache = null;

export function restablecerCacheImpresora() {
  impresoraCache = null;
}

export async function obtenerImpresora() {
  if (impresoraCache === null) {
    try {
      const cfg = await invoke("get_ticket_printer");
      impresoraCache = cfg || {};
    } catch (_) {
      impresoraCache = {};
    }
  }
  return impresoraCache;
}

function normalizarVenta(payload) {
  return {
    negocio: payload.negocio ?? null,
    id: payload.id ?? null,
    fecha: payload.fecha ?? null,
    dependiente: payload.dependiente ?? null,
    modo_pago: payload.modo_pago ?? null,
    monto_transferencia: payload.monto_transferencia ?? 0,
    monto_efectivo: payload.monto_efectivo ?? 0,
    efectivo_recibido: payload.efectivo_recibido ?? null,
    cambio: payload.cambio ?? null,
    metodo_pago: payload.metodo_pago ?? null,
    referencia_pago: payload.referencia_pago ?? null,
    comision_pago: payload.comision_pago ?? 0,
    moneda_pago: payload.moneda_pago ?? null,
    tasa_cambio: payload.tasa_cambio ?? 0,
    monto_moneda_extranjera: payload.monto_moneda_extranjera ?? 0,
    items: (payload.items ?? []).map((i) => ({
      nombre: String(i.nombre ?? ""),
      cantidad: Number(i.cantidad ?? 0),
      precio_unitario: Number(i.precio_unitario ?? 0),
      subtotal: Number(i.subtotal ?? 0),
    })),
    total: payload.total ?? 0,
  };
}

// Intenta imprimir el ticket. `fallbackSistema` es la vía clásica (aplicar
// CSS de ticket + window.print()) que solo tiene sentido en escritorio.
// Devuelve { ok: true, via: "bluetooth" | "escpos" | "sistema" } o lanza
// error con un mensaje claro y accionable para el usuario.
export async function imprimirTicket(venta, fallbackSistema) {
  const impresora = await obtenerImpresora();
  if (impresora && (impresora.bt || (impresora.ip && esAndroid()))) {
    await invoke("imprimir_ticket_escpos", { venta: normalizarVenta(venta) });
    return { ok: true, via: impresora.bt ? "bluetooth" : "escpos" };
  }
  if (impresora && impresora.ip) {
    await invoke("imprimir_ticket_escpos", { venta: normalizarVenta(venta) });
    return { ok: true, via: "escpos" };
  }
  if (esAndroid()) {
    throw new Error(
      "No hay impresora configurada. Empareja la impresora Bluetooth en el teléfono y selecciónala en Configuración > Impresión de Tickets, o conecta una térmica por WiFi."
    );
  }
  if (typeof fallbackSistema === "function") fallbackSistema();
  return { ok: true, via: "sistema" };
}

function fallbackClasico() {
  applyTicketPage();
  window.print();
}

export async function imprimirTicketSistema(venta) {
  return imprimirTicket(venta, fallbackClasico);
}
