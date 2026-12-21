import { invoke } from "@tauri-apps/api/core";

// Ambos comandos reciben exactamente la misma forma de payload
// ({ title, subtitle, columns, rows, footer }), así que cada pantalla lo
// construye una sola vez y aquí se decide a qué comando enviarlo.
const COMANDOS = {
  pdf: "exportar_pdf",
  excel: "exportar_excel",
};

export function exportarDocumento(formato, input) {
  const comando = COMANDOS[formato];
  if (!comando) return Promise.reject(new Error(`Formato de exportación no soportado: ${formato}`));
  return invoke(comando, { input });
}

// Clave i18n del toast de éxito según el formato exportado.
export function claveGuardado(formato) {
  return formato === "excel" ? "Excel guardado en: {ruta}" : "PDF guardado en: {ruta}";
}
