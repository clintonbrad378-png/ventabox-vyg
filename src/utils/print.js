export function applyPrintWidth(mm) {
  if (typeof document === "undefined") return;
  let style = document.getElementById("ticket-page-style");
  if (!style) {
    style = document.createElement("style");
    style.id = "ticket-page-style";
    document.head.appendChild(style);
  }
  style.textContent = `@page { size: ${mm}mm auto; margin: 0; }`;
}