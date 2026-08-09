export function parseNum(v) {
  if (typeof v === "number") return isFinite(v) ? v : NaN;
  const s = String(v ?? "").trim().replace(",", ".");
  const n = parseFloat(s);
  return isFinite(n) ? n : NaN;
}

export function redondear(n) {
  return Math.round(n * 1000) / 1000;
}