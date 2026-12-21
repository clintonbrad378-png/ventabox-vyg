import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useLang } from "../i18n";
import { useToast } from "./useToast";

// Intervalos (minutos) del envío automático; el backend acepta 1–1440.
export const INTERVALOS_AUTO = [1, 5, 10, 15, 30, 60];

// Lado CLIENTE del WiFi del gerente: el teléfono descubre la computadora,
// guarda el destino, envía la cola de ventas y baja el catálogo. No hay
// servidor local ni recepción de ventas, por eso no se exponen iniciar/detener
// servidor ni dispositivos conectados (eso vive solo en la app de escritorio).
export function useLanWifi({ toasts = true } = {}) {
  const { t } = useLang();
  const { success, error: fallo, info } = useToast();

  // Computadora conocida (negocio · IP · puerto · PIN). La llena el
  // descubrimiento o el evento `lan-servidor-encontrado`; no es un servidor
  // local de este equipo.
  const [servidor, setServidor] = useState(null);
  const [pendientes, setPendientes] = useState(null);
  const [destino, setDestino] = useState(null);
  const [conexion, setConexion] = useState(null); // { conectado, destino, error, motivo, negocio }
  const [auto, setAuto] = useState({ activo: false, intervalo: 5 });
  const [servidoresEncontrados, setServidoresEncontrados] = useState([]);
  const [enviando, setEnviando] = useState(false);
  const [sincronizando, setSincronizando] = useState(false);
  const [buscando, setBuscando] = useState(false);
  const [ultimoEnvio, setUltimoEnvio] = useState(null);

  const refrescar = useCallback(async () => {
    const [pend, dest, conf] = await Promise.allSettled([
      invoke("lan_ventas_pendientes"),
      invoke("lan_obtener_servidor"),
      invoke("lan_obtener_auto"),
    ]);
    if (pend.status === "fulfilled") setPendientes(pend.value);
    if (dest.status === "fulfilled") setDestino(dest.value);
    if (conf.status === "fulfilled" && conf.value) setAuto(conf.value);
  }, []);

  useEffect(() => {
    refrescar();
    // Eventos que emite el backend del mini (motor automático y descubrimiento).
    // No hay eventos de servidor: este equipo no recibe ventas.
    const quitar = [
      listen("lan-conexion-cambiada", (e) => setConexion(e.payload ?? null)),
      listen("lan-envio-auto", (e) => {
        const p = e.payload || {};
        // `motivo` del backend ("conexion"/"periodo") se conserva aparte; el
        // primero indica que el resultado vino del motor automático.
        setUltimoEnvio({ ...p, motivo: "auto", motivoAuto: p.motivo });
        invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
        if (!toasts) return;
        if (p.error) {
          fallo(t("El envío automático falló: {error}", { error: String(p.error).slice(0, 120) }));
        } else if ((p.enviadas || 0) > 0 || (p.fallidas || 0) > 0) {
          success(t("Envío automático: {n} venta(s) nueva(s) importada(s)", { n: p.enviadas || 0 }));
        }
      }),
      listen("lan-servidor-encontrado", (e) => {
        const s = e.payload || {};
        setServidor((prev) => ({ ...(prev || {}), ...s }));
        invoke("lan_obtener_servidor").then(setDestino).catch(() => {});
        if (toasts && s.negocio) {
          success(t("Se encontró la computadora «{negocio}» y se guardó como destino", { negocio: s.negocio }));
        }
      }),
      listen("lan-catalogo-aplicado", () => {
        // El catálogo ya se aplicó en la base local: refresca la cola sin
        // duplicar los avisos del evento de envío (que llega justo después).
        invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
      }),
    ];
    // `listen` es asíncrono: al desmontar se resuelve cada promesa y se
    // desuscribe (si todavía no se había registrado, se cancela al resolverse).
    return () => {
      quitar.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [refrescar, toasts, t, success, fallo]);

  // Guarda IP/puerto/PIN en la base local. `negocio` es solo para la UI: se
  // recorta antes de invocar para no mandar campos que el comando no espera.
  async function guardarDestino(nuevo) {
    const limpio = {
      ip: String(nuevo?.ip ?? "").trim(),
      puerto: Number(nuevo?.puerto),
      pin: String(nuevo?.pin ?? "").trim(),
    };
    try {
      await invoke("lan_guardar_servidor", { destino: limpio });
      setDestino(limpio);
      if (nuevo?.negocio) setServidor({ ...limpio, negocio: nuevo.negocio });
      if (toasts) success(t("Servidor guardado: la próxima vez se cargará solo"));
      return limpio;
    } catch (e) {
      fallo(String(e));
      return null;
    }
  }

  // Sonda UDP por la red. Con `guardar` (por defecto) el primer equipo
  // encontrado queda como destino; en Ajustes se pide sin guardar para poder
  // elegir de la lista.
  async function buscarServidor({ guardar = true } = {}) {
    setBuscando(true);
    try {
      const lista = await invoke("lan_descubrir_servidor", { duracionMs: 1500 });
      const encontrados = Array.isArray(lista) ? lista : [];
      setServidoresEncontrados(encontrados);
      if (encontrados.length === 0) {
        info(t("No se encontró ninguna computadora con el servidor abierto en esta red"));
        return [];
      }
      setServidor(encontrados[0]);
      if (guardar) {
        await guardarDestino({
          ip: encontrados[0].ip,
          puerto: encontrados[0].puerto,
          pin: encontrados[0].pin,
        });
      }
      return encontrados;
    } catch (e) {
      fallo(String(e));
      return [];
    } finally {
      setBuscando(false);
    }
  }

  // Ping al servidor de la computadora (también valida el PIN).
  async function probarConexion(destinoObjeto = null) {
    const objetivo = destinoObjeto || destino;
    if (!objetivo) {
      fallo(t("No hay servidor guardado: usa «Buscar PC» o configúralo en la sección WiFi."));
      return null;
    }
    try {
      const r = await invoke("lan_probar_conexion", { destino: objetivo });
      setConexion({ conectado: true, destino: objetivo, negocio: r?.negocio });
      setServidor((prev) => ({
        ...(prev || {}),
        ...objetivo,
        negocio: r?.negocio ?? prev?.negocio,
      }));
      if (toasts) success(t("Conectado a {negocio}", { negocio: r?.negocio || "VentaBox" }));
      return r;
    } catch (e) {
      setConexion({ conectado: false, destino: objetivo, error: String(e) });
      if (toasts) fallo(String(e));
      return null;
    }
  }

  // Empuja la cola de ventas pendientes a la computadora.
  async function enviar(destinoObjeto = null) {
    const objetivo = destinoObjeto || destino;
    if (!objetivo) {
      fallo(t("No hay servidor guardado: usa «Buscar PC» o configúralo en la sección WiFi."));
      return null;
    }
    setEnviando(true);
    try {
      const r = await invoke("lan_enviar_ventas", { destino: objetivo });
      setUltimoEnvio({ ...r, motivo: "manual" });
      if (toasts) {
        if ((r?.fallidas || 0) > 0) {
          fallo(t("Envío: {n} venta(s) con error", { n: r.fallidas }));
        } else {
          success(t("Envío completado: {n} venta(s) nueva(s) recibida(s)", { n: r?.enviadas || 0 }));
        }
      }
      invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
      return r;
    } catch (e) {
      fallo(String(e));
      return null;
    } finally {
      setEnviando(false);
    }
  }

  // Envía la cola y baja/aplica los cambios del catálogo de la computadora.
  async function sincronizarCatalogo(destinoObjeto = null) {
    const objetivo = destinoObjeto || destino;
    if (!objetivo) {
      fallo(t("No hay servidor guardado: usa «Buscar PC» o configúralo en la sección WiFi."));
      return null;
    }
    setSincronizando(true);
    try {
      const r = await invoke("lan_sincronizar_catalogo", { destino: objetivo });
      setUltimoEnvio({ ...r, motivo: "catalogo" });
      if (toasts) success(t("Catálogo sincronizado desde la computadora"));
      invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
      return r;
    } catch (e) {
      fallo(String(e));
      return null;
    } finally {
      setSincronizando(false);
    }
  }

  async function guardarAuto(nuevo) {
    try {
      await invoke("lan_guardar_auto", { config: nuevo });
      setAuto(nuevo);
      if (!toasts) return;
      success(
        nuevo.activo
          ? t("Envío automático activado: al conectar y cada {n} min", { n: nuevo.intervalo })
          : t("Envío automático desactivado")
      );
    } catch (e) {
      fallo(String(e));
    }
  }

  async function alternarAuto() {
    await guardarAuto({ ...auto, activo: !auto.activo });
  }

  async function cambiarIntervalo(intervalo) {
    await guardarAuto({ ...auto, intervalo });
  }

  return {
    servidor,
    pendientes,
    destino,
    conexion,
    auto,
    servidoresEncontrados,
    enviando,
    sincronizando,
    buscando,
    ultimoEnvio,
    hay_destino: !!destino,
    refrescar,
    buscarServidor,
    guardarDestino,
    probarConexion,
    enviar,
    sincronizarCatalogo,
    alternarAuto,
    cambiarIntervalo,
  };
}
