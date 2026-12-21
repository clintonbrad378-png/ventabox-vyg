// Capa fina entre la UI y el backend Rust / plugins de Tauri.
import { invoke } from "@tauri-apps/api/core";
import { open, save, ask } from "@tauri-apps/plugin-dialog";
import { readTextFile, writeTextFile } from "@tauri-apps/plugin-fs";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import {
  scan,
  Format,
  checkPermissions,
  requestPermissions,
} from "@tauri-apps/plugin-barcode-scanner";

/** true solo en el WebView de Android (el plugin de cámara no existe en escritorio). */
export const esAndroid = /Android/i.test(navigator.userAgent);

function mensaje(err) {
  if (typeof err === "string") return err;
  if (err && typeof err.message === "string") return err.message;
  return String(err);
}

export const api = {
  estadoClave: () => invoke("estado_clave"),
  importarClave: (seedB64, pin, reemplazar) =>
    invoke("importar_clave", { seedB64, pin, reemplazar }),
  desbloquear: (pin) => invoke("desbloquear", { pin }),
  bloquear: () => invoke("bloquear"),
  cambiarPin: (pinActual, pinNuevo) => invoke("cambiar_pin", { pinActual, pinNuevo }),
  borrarClave: (pin) => invoke("borrar_clave", { pin }),
  crearLicencia: (cliente, fingerprint, dias, plan = "basico", cajasExtra = 0) =>
    invoke("crear_licencia", { cliente, fingerprint, dias, plan, cajasExtra }),
  validarLicencia: (contenido) => invoke("validar_licencia", { contenido }),
  listarHistorial: () => invoke("listar_historial"),
  borrarHistorial: (id) => invoke("borrar_historial", { id }),
};

/**
 * Pide una ubicación (selector de archivos de Android / diálogo en escritorio)
 * y escribe el `.lic`. Devuelve { ok, cancelado, error? }.
 */
export async function guardarLicencia(json, nombreSugerido) {
  let ruta = null;
  try {
    ruta = await save({
      title: "Guardar licencia",
      defaultPath: nombreSugerido || "licencia.lic",
      filters: [{ name: "Licencia VentaBox", extensions: ["lic"] }],
    });
  } catch (err) {
    return { ok: false, cancelado: false, error: mensaje(err) };
  }
  if (!ruta) return { ok: false, cancelado: true };
  try {
    // El plugin fs soporta rutas de escritorio y content:// de Android (SAF).
    await writeTextFile(ruta, json);
    return { ok: true };
  } catch (err) {
    return { ok: false, cancelado: false, error: mensaje(err) };
  }
}

/** Copia texto al portapapeles del sistema. */
export async function copiarTexto(texto) {
  await writeText(texto);
}

/** Abre el selector de archivos y devuelve el contenido de un .lic/.json o null si se cancela. */
export async function elegirArchivoLicencia() {
  const seleccion = await open({
    title: "Elegir licencia",
    multiple: false,
    directory: false,
    filters: [{ name: "Licencia VentaBox", extensions: ["lic", "json"] }],
  });
  if (!seleccion) return null;
  const ruta = typeof seleccion === "string" ? seleccion : seleccion.path;
  if (!ruta) return null;
  return await readTextFile(ruta);
}

/**
 * Escanea un QR con la cámara trasera (solo Android). Devuelve el contenido
 * o null si el usuario cancela.
 */
export async function escanearQr() {
  if (!esAndroid) {
    throw new Error("El escaneo QR solo está disponible en Android.");
  }
  let permiso = await checkPermissions();
  if (permiso !== "granted") {
    permiso = await requestPermissions();
  }
  if (permiso !== "granted") {
    throw new Error(
      "Permiso de cámara denegado. Habilitalo desde Ajustes de Android → Apps → VentaBox Licencias → Permisos."
    );
  }
  try {
    const resultado = await scan({
      formats: [Format.QRCode],
      cameraDirection: "back",
      windowed: false,
    });
    return resultado && resultado.content ? String(resultado.content) : null;
  } catch (err) {
    // Cancelar el escáner no es un error para la UI.
    if (/cancel/i.test(mensaje(err))) return null;
    throw err;
  }
}

/** Diálogo nativo de confirmación (Sí/No). */
export async function confirmarAccion(pregunta, opciones) {
  return await ask(pregunta, opciones);
}
