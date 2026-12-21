// Métodos de pago cubanos y conversión de moneda compartida entre POS,
// cobros de crédito, historial y caja.

export const METODOS_ELECTRONICOS = [
  "transferencia",
  "transfermovil",
  "enzona",
  "mlc",
  "zelle",
];

const ETIQUETAS = {
  efectivo: "Efectivo",
  transferencia: "Transferencia",
  transfermovil: "Transfermóvil",
  enzona: "EnZona",
  mlc: "MLC",
  zelle: "Zelle",
};

/** Devuelve la clave de traducción legible para un método de pago. */
export function etiquetaMetodo(metodo) {
  return ETIQUETAS[String(metodo || "").trim().toLowerCase()] || "";
}

export function monedaBase(configMoneda) {
  return String(configMoneda?.moneda_base || "CUP").trim().toUpperCase() || "CUP";
}

/** Moneda en la que se cobra el método (Zelle = USD, MLC = MLC, resto = base). */
export function monedaDeMetodo(metodo, base = "CUP") {
  const m = String(metodo || "").trim().toLowerCase();
  if (m === "mlc") return "MLC";
  if (m === "zelle") return "USD";
  return String(base || "CUP").trim().toUpperCase() || "CUP";
}

/** Tasa configurada: unidades de moneda base por 1 unidad de la moneda del método. */
export function tasaDeMetodo(metodo, configMoneda) {
  const base = monedaBase(configMoneda);
  const moneda = monedaDeMetodo(metodo, base);
  if (moneda === base) return 1;
  const tasa = Number(configMoneda?.[`tasa_${moneda.toLowerCase()}`] || 0);
  return Number.isFinite(tasa) && tasa > 0 ? tasa : 0;
}

/** Porcentaje de comisión configurado para el método. */
export function comisionPct(configPagos, metodo) {
  const clave = `comision_${String(metodo || "transferencia").trim().toLowerCase()}`;
  const pct = Number(configPagos?.[clave] ?? 0);
  return Number.isFinite(pct) ? pct : 0;
}
