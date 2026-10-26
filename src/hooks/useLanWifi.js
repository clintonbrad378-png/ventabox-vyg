import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useLang } from "../i18n";
import { useToast } from "./useToast";

// Lógica compartida de "Ventas por WiFi" entre MiCaja y la sección de
// Configuración: cola de pendientes, destino guardado, servidor local,
// envío manual, envío automático (motor en Rust) y dispositivos conectados.
export const INTERVALOS_AUTO = [1, 5, 10, 15, 30, 60];

export function useLanWifi({ toasts = true } = {}) {
  const { t } = useLang();
  const { success, error: fallo, info } = useToast();

  const [servidor, setServidor] = useState({ activo: false, puerto: 0, pin: "", ips: [] });
  const [pendientes, setPendientes] = useState(null);
  const [destino, setDestino] = useState(null);
  const [conexion, setConexion] = useState(null); // { conectado, destino, error, motivo }
  const [auto, setAuto] = useState({ activo: false, intervalo: 5 });
  const [dispositivos, setDispositivos] = useState([]);
  const [ultimoEnvio, setUltimoEnvio] = useState(null);
  const [servidoresEncontrados, setServidoresEncontrados] = useState([]);
  const [enviando, setEnviando] = useState(false);
  const [buscando, setBuscando] = useState(false);

  const refrescar = useCallback(() => {
    invoke("lan_servidor_estado").then(setServidor).catch(() => {});
    invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
    invoke("lan_obtener_servidor").then((g) => setDestino(g)).catch(() => {});
    invoke("lan_obtener_auto").then(setAuto).catch(() => {});
    invoke("lan_dispositivos_conectados").then(setDispositivos).catch(() => {});
  }, []);

  useEffect(() => {
    refrescar();
    // El motor automático de Rust reporta su estado con eventos:
    const quitar = [
      listen("lan-conexion-cambiada", (e) => setConexion(e.payload ?? null)),
      listen("lan-envio-auto", (e) => {
        const p = e.payload || {};
        setUltimoEnvio(p);
        invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
        if (!toasts) return;
        if (p.error) {
          fallo(t("El envío automático falló: {error}", { error: String(p.error).slice(0, 120) }));
        } else if (p.enviadas > 0 || p.fallidas > 0) {
          success(t("Envío automático: {n} venta(s) nueva(s) importada(s)", { n: p.enviadas }));
        }
      }),
      listen("lan-dispositivo-conectado", (e) => {
        invoke("lan_dispositivos_conectados").then(setDispositivos).catch(() => {});
        const d = e.payload || {};
        if (toasts && d.primera) {
          success(t("Dispositivo conectado por WiFi: {nombre}", { nombre: d.nombre || d.id || "" }));
        }
      }),
      listen("lan-punto-asignado", () => {
        invoke("lan_dispositivos_conectados").then(setDispositivos).catch(() => {});
      }),
      listen("lan-servidor-encontrado", (e) => {
        invoke("lan_obtener_servidor").then((g) => setDestino(g)).catch(() => {});
        const s = e.payload || {};
        if (toasts && s.negocio) {
          success(t("Se encontró la computadora «{negocio}» y se guardó como destino", { negocio: s.negocio }));
        }
      }),
    ];
    return () => { quitar.forEach((p) => p.then((fn) => fn()).catch(() => {})); };
  }, [refrescar, toasts, t, success, fallo, info]);

  async function enviar(destinoObjeto = null) {
    const objetivo = destinoObjeto || destino;
    if (!objetivo) {
      fallo(t("No hay servidor guardado: usa «Buscar PC» o configúralo en la sección WiFi."));
      return null;
    }
    setEnviando(true);
    try {
      const r = await invoke("lan_enviar_ventas", { destino: objetivo });
      setUltimoEnvio({ motivo: "manual", ...r });
      success(t("Envío completado: {n} venta(s) nueva(s) recibida(s)", { n: r.enviadas }));
      invoke("lan_ventas_pendientes").then(setPendientes).catch(() => {});
      return r;
    } catch (e) {
      fallo(String(e));
      return null;
    } finally {
      setEnviando(false);
    }
  }

  async function buscarServidor({ guardar = true } = {}) {
    setBuscando(true);
    try {
      const lista = await invoke("lan_descubrir_servidor", { duracionMs: 1500 });
      setServidoresEncontrados(lista || []);
      if (!lista || lista.length === 0) {
        info(t("No se encontró ninguna computadora con el servidor abierto en esta red"));
        return [];
      }
      if (guardar) {
        const primero = lista[0];
        const objetivo = { ip: primero.ip, puerto: primero.puerto, pin: primero.pin };
        await invoke("lan_guardar_servidor", { destino: objetivo });
        setDestino(objetivo);
        success(t("Destino guardado: {ip} · {negocio}", { ip: primero.ip, negocio: primero.negocio }));
      }
      return lista;
    } catch (e) {
      fallo(String(e));
      return [];
    } finally {
      setBuscando(false);
    }
  }

  async function guardarAuto(nuevo) {
    try {
      await invoke("lan_guardar_auto", { config: nuevo });
      setAuto(nuevo);
      success(nuevo.activo
        ? t("Envío automático activado: al conectar y cada {n} min", { n: nuevo.intervalo })
        : t("Envío automático desactivado"));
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

  async function iniciarServidor() {
    try {
      const estado = await invoke("lan_servidor_iniciar");
      setServidor(estado);
      success(t("Servidor de transferencia activo"));
    } catch (e) {
      fallo(String(e));
    }
  }

  async function detenerServidor() {
    try {
      await invoke("lan_servidor_detener");
      refrescar();
      success(t("Servidor de transferencia detenido"));
    } catch (e) {
      fallo(String(e));
    }
  }

  return {
    servidor, pendientes, destino, conexion, auto,
    dispositivos, ultimoEnvio, servidoresEncontrados,
    enviando, buscando,
    hay_destino: !!destino,
    refrescar, enviar, buscarServidor,
    alternarAuto, cambiarIntervalo,
    iniciarServidor, detenerServidor,
  };
}
