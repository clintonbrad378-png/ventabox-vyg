import { invoke } from "@tauri-apps/api/core";

// Graba un error en el registro persistente de la app (errores.log, en el
// directorio de datos). Es "fire-and-forget": nunca debe lanzar ni bloquear
// el flujo que lo reporta, y en navegador (sin Tauri) simplemente no hace nada.
export function registrarErrorApp(origen, mensaje) {
  try {
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      invoke("registrar_error_app", {
        origen: String(origen || "app"),
        mensaje: String(mensaje ?? ""),
      }).catch(() => {});
    }
  } catch {
    // El registro de errores jamás debe tumbar la app.
  }
}
