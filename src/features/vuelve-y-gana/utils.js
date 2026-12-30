// Utilidades del módulo «Vuelve y gana».
// Las fechas del backend vienen como "YYYY-MM-DD HH:MM:SS" en hora local
// (Cuba) sin zona horaria: se interpretan como locales reemplazando el
// espacio por "T" antes de pasarlas a Date.
import { fmt2 } from "../../utils/numbers";

// El backend responde con la frase «sesión de Vuelve y gana» cuando la sesión
// del módulo falta o no es válida (o no tiene la minisección requerida).
export function esErrorSesionVyg(mensaje) {
  return String(mensaje || "").toLowerCase().includes("sesión de vuelve y gana");
}

export function generarSolicitudId() {
  try {
    if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
      return crypto.randomUUID();
    }
  } catch (_) {
    // Sin crypto.randomUUID: se usa el respaldo de abajo.
  }
  const rnd = () => Math.random().toString(36).slice(2, 10);
  return `vyg-${Date.now().toString(36)}-${rnd()}-${rnd()}`;
}

export function parseFechaVyg(fecha) {
  if (!fecha) return null;
  const texto = String(fecha).trim();
  if (!texto) return null;
  const d = new Date(texto.replace(" ", "T"));
  return Number.isNaN(d.getTime()) ? null : d;
}

export function formatearFechaVyg(fecha) {
  const d = parseFechaVyg(fecha);
  if (!d) return "—";
  const dd = String(d.getDate()).padStart(2, "0");
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const yyyy = d.getFullYear();
  const hh = String(d.getHours()).padStart(2, "0");
  const mi = String(d.getMinutes()).padStart(2, "0");
  return `${dd}/${mm}/${yyyy} ${hh}:${mi}`;
}

// Días de calendario (medianoche local a medianoche local) hasta la fecha.
// Devuelve null si la fecha no es válida.
export function diasHastaVencimiento(fecha, ahora = new Date()) {
  const d = parseFechaVyg(fecha);
  if (!d) return null;
  const hoy = ahora instanceof Date ? ahora : new Date(ahora);
  if (Number.isNaN(hoy.getTime())) return null;
  const diaActual = Date.UTC(hoy.getFullYear(), hoy.getMonth(), hoy.getDate());
  const diaObjetivo = Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  return Math.round((diaObjetivo - diaActual) / 86400000);
}

// El backend considera vencido cuando la fecha actual es estrictamente mayor
// que `vencen_en` (a las 23:59:59 del día 15 todavía vale). Se compara al
// segundo para imitar esa regla.
export function estaVencido(fecha, ahora = new Date()) {
  const d = parseFechaVyg(fecha);
  if (!d) return false;
  const actual = ahora instanceof Date ? ahora : new Date(ahora);
  if (Number.isNaN(actual.getTime())) return false;
  const segundoActual = Math.floor(actual.getTime() / 1000) * 1000;
  return segundoActual > d.getTime();
}

export function esPorVencer(fecha, dias = 3, ahora = new Date()) {
  if (!fecha) return false;
  if (estaVencido(fecha, ahora)) return false;
  const restantes = diasHastaVencimiento(fecha, ahora);
  if (restantes === null) return false;
  return restantes >= 0 && restantes <= dias;
}

// Estado derivado de un cliente para la lista operativa.
// Valores: "sin_puntos" | "vencido" | "por_vencer" | "vigente"
export function estadoPuntosCliente(cliente, ahora = new Date()) {
  const saldo = Number(cliente?.saldo_puntos) || 0;
  if (saldo <= 0) return "sin_puntos";
  if (cliente?.vencen_en && estaVencido(cliente.vencen_en, ahora)) return "vencido";
  if (cliente?.vencen_en && esPorVencer(cliente.vencen_en, 3, ahora)) return "por_vencer";
  return "vigente";
}

export function etiquetaDiasRestantes(dias, t) {
  if (dias === null || dias === undefined) return "";
  const n = Number(dias);
  if (!Number.isFinite(n)) return "";
  if (n <= 0) return t("Vence hoy");
  if (n === 1) return t("Vence en 1 día");
  return t("Vence en {n} días", { n });
}

export function formatearPuntos(n) {
  const v = Number(n);
  if (!Number.isFinite(v)) return "0";
  return v.toLocaleString();
}

export function formatearCup(n) {
  const v = Number(n);
  if (!Number.isFinite(v)) return "$0.00";
  return `${v < 0 ? "-" : ""}$${fmt2(Math.abs(v))}`;
}

export function formatearPorcentaje(n) {
  const v = Number(n);
  if (!Number.isFinite(v)) return "0";
  return (Math.round(v * 100) / 100).toLocaleString();
}
