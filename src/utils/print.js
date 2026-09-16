const TICKET_WIDTH_KEY = "vb_ticket_width";

export function getTicketWidth() {
  try {
    const saved = localStorage.getItem(TICKET_WIDTH_KEY);
    const n = Number(saved);
    if (n === 58 || n === 80) return n;
  } catch (_) {}
  return 80;
}

export function setTicketWidth(mm) {
  try {
    localStorage.setItem(TICKET_WIDTH_KEY, String(mm));
  } catch (_) {}
}

function ensurePageStyle() {
  if (typeof document === "undefined") return null;
  let style = document.getElementById("ticket-page-style");
  if (!style) {
    style = document.createElement("style");
    style.id = "ticket-page-style";
    document.head.appendChild(style);
  }
  return style;
}

// Documentos grandes (inventarios, reportes, historial general, almanaque...):
// hoja A4 vertical con márgenes, para impresora láser / inyección / oficina.
export function applyDocumentPage() {
  const style = ensurePageStyle();
  if (!style) return;
  style.textContent = `@page { size: A4 portrait; margin: 12mm; }`;
}

// Tickets de venta: papel continuo térmico 80mm / 58mm sin márgenes.
export function applyTicketPage(mm) {
  const style = ensurePageStyle();
  if (!style) return;
  const width = mm === 58 || mm === 80 ? mm : getTicketWidth();
  style.textContent = `@page { size: ${width}mm auto; margin: 0; }`;
}

// Compat: antes este helper ponía el @page en modo ticket de forma global
// (ese era el bug: los inventarios salían recortados a 80mm).
// Ahora solo recuerda el ancho del ticket y deja la página en modo documento.
// Los tickets llaman a applyTicketPage() justo antes de window.print().
export function applyPrintWidth(mm) {
  if (mm === 58 || mm === 80) setTicketWidth(mm);
  applyDocumentPage();
}