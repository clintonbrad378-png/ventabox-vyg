// Utilidades de fecha en hora local.
//
// `Date.prototype.toISOString()` devuelve la fecha en UTC. En zonas horarias
// al oeste de UTC, después de las 19:00 locales ya es "mañana" en UTC; al este,
// la medianoche local se convierte en el día anterior. Eso hacía que "Hoy"
// mostrara el día equivocado. Estas funciones formatean siempre en local.

export function fechaLocal(date = new Date()) {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function mesLocal(date = new Date()) {
  return fechaLocal(date).slice(0, 7);
}

export function primerDiaMesLocal(date = new Date()) {
  return fechaLocal(new Date(date.getFullYear(), date.getMonth(), 1));
}

export function ultimoDiaMesLocal(date = new Date()) {
  return fechaLocal(new Date(date.getFullYear(), date.getMonth() + 1, 0));
}

export function anioInicioLocal(date = new Date()) {
  return `${date.getFullYear()}-01-01`;
}

// Suma (o resta, con valores negativos) días a una fecha AAAA-MM-DD sin
// pasar por UTC, para no desplazar el día en zonas con horario de verano.
export function sumarDiasLocal(ymd, dias) {
  const [y, m, d] = ymd.split("-").map(Number);
  const date = new Date(y, m - 1, d);
  date.setDate(date.getDate() + dias);
  return fechaLocal(date);
}

// Período inmediatamente anterior de igual duración (inclusive).
export function rangoAnterior(desde, hasta) {
  const [y1, m1, d1] = desde.split("-").map(Number);
  const [y2, m2, d2] = hasta.split("-").map(Number);
  const inicio = new Date(y1, m1 - 1, d1);
  const fin = new Date(y2, m2 - 1, d2);
  const dias = Math.round((fin - inicio) / 86400000) + 1;
  const prevHasta = sumarDiasLocal(desde, -1);
  const prevDesde = sumarDiasLocal(prevHasta, -(dias - 1));
  return { desde: prevDesde, hasta: prevHasta };
}
