export function parseNum(v) {
  if (typeof v === "number") return isFinite(v) ? v : NaN;
  const s = String(v ?? "").trim().replace(",", ".");
  const n = parseFloat(s);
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