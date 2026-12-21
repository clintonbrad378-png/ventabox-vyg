import { invoke } from "@tauri-apps/api/core";

// Encola una operación para la PC (`sync_ops`). `datos` viaja como el JSON
// exacto que `/api/ops` recibirá: el backend valida el tipo y que sea objeto.
export async function encolarOp(tipo, datos) {
  return invoke("encolar_op", { tipo, datos: JSON.stringify(datos) });
}

// Etiqueta legible de una operación de la cola.
export function etiquetaTipoOp(tipo, t) {
  switch (tipo) {
    case "abono":
      return t("Abono");
    case "caja_movimiento":
      return t("Movimiento de caja");
    case "cliente":
      return t("Cliente");
    case "caja_apertura":
      return t("Apertura de caja");
    case "caja_cierre":
      return t("Cierre de caja");
    default:
      return tipo;
  }
}
