// Acepta espacios alrededor, signo opcional y un único separador decimal
// (punto o coma), sin separadores de miles ni texto adicional. Si no cumple,
// devuelve NaN (nunca trunca la entrada).
const NUM_ESTRICTO = /^[+-]?(?:\d+(?:[.,]\d+)?|[.,]\d+)$/;

export function parseNum(v) {
  if (typeof v === "number") return isFinite(v) ? v : NaN;
  const s = String(v ?? "").trim();
  if (!NUM_ESTRICTO.test(s)) return NaN;
  const n = parseFloat(s.replace(",", "."));
  return isFinite(n) ? n : NaN;
}

export function redondear(n) {
  return Math.round(n * 1000) / 1000;
}

export function a2(n) {
  const v = Number(n);
  return isFinite(v) ? Math.round((v + Number.EPSILON) * 100) / 100 : 0;
}

export function fmt2(n) {
  const v = Number(n);
  return isFinite(v) ? v.toFixed(2) : "0.00";
}