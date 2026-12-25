import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useLang } from "../i18n";
import { useToast } from "./useToast";

// Claves que publica `/api/estado` de la PC y guarda el espejo local.
export const CLAVES_ESPEJO = ["config", "caja", "creditos", "ventas_hoy"];

// Estado de la PC guardado en el espejo (`espejo_estado`), indexado por clave,
// más la cola de operaciones salientes (`sync_ops`). La caja que manda es la de
// la PC: el teléfono solo muestra su foto y encola/aplica operaciones.
export function useEspejoOps({ toasts = true } = {}) {
  const { t } = useLang();
  const { success, error: fallo, warning, info } = useToast();

  const [destino, setDestino] = useState(null);
  const [datos, setDatos] = useState({});
  const [actualizado, setActualizado] = useState({});
  const [ops, setOps] = useState([]);
  const [cargado, setCargado] = useState(false);
  const [sincronizando, setSincronizando] = useState(false);
  const [enviandoOps, setEnviandoOps] = useState(false);
  const [operandoCaja, setOperandoCaja] = useState(false);

  // Relee destino, espejo y cola. Cada sección es independiente: si una falla
  // (p. ej. la app aún no tiene espejo), las demás se muestran igual.
  // Devuelve la foto recién leída para que quien sincroniza pueda usar los
  // valores nuevos sin esperar al siguiente render.
  const refrescar = useCallback(async () => {
    const [dest, espejo, cola] = await Promise.allSettled([
      invoke("lan_obtener_servidor"),
      invoke("estado_espejo"),
      invoke("listar_ops_pendientes"),
    ]);
    let destinoNuevo = null;
    const datosNuevos = {};
    const actualizadoNuevo = {};
    let opsNuevas = [];
    if (dest.status === "fulfilled") {
      destinoNuevo = dest.value;
      setDestino(dest.value);
    }
    if (espejo.status === "fulfilled") {
      for (const it of Array.isArray(espejo.value) ? espejo.value : []) {
        try {
          datosNuevos[it.clave] = it.json ? JSON.parse(it.json) : null;
        } catch {
          datosNuevos[it.clave] = null;
        }
        actualizadoNuevo[it.clave] = it.actualizado;
      }
      setDatos(datosNuevos);
      setActualizado(actualizadoNuevo);
    }
    if (cola.status === "fulfilled") {
      opsNuevas = Array.isArray(cola.value) ? cola.value : [];
      setOps(opsNuevas);
    }
    setCargado(true);
    return { destino: destinoNuevo, datos: datosNuevos, actualizado: actualizadoNuevo, ops: opsNuevas };
  }, []);

  useEffect(() => {
    refrescar();
  }, [refrescar]);

  // Destino guardado; si el hook se montó antes de configurar el WiFi, se
  // vuelve a leer antes de fallar.
  async function destinoActual(destinoObjeto = null) {
    if (destinoObjeto) return destinoObjeto;
    if (destino) return destino;
    try {
      const d = await invoke("lan_obtener_servidor");
      if (d) {
        setDestino(d);
        return d;
      }
    } catch {
      /* sin servidor guardado */
    }
    return null;
  }

  function avisoSinDestino() {
    if (toasts) fallo(t("No hay servidor guardado: usa «Buscar PC» o configúralo en la sección WiFi."));
  }

  // Descarga `/api/estado` y actualiza el espejo (config, caja, créditos, ventas).
  // `silencioso` evita el aviso de éxito cuando la sincronización precede a otra
  // acción (verificar/cerrar caja); los errores se avisan siempre.
  async function sincronizarEstado(destinoObjeto = null, { silencioso = false } = {}) {
    const objetivo = await destinoActual(destinoObjeto);
    if (!objetivo) {
      avisoSinDestino();
      return null;
    }
    setSincronizando(true);
    try {
      const r = await invoke("lan_sincronizar_estado", { destino: objetivo });
      const foto = await refrescar();
      if (toasts && !silencioso) {
        success(t("Estado de la PC actualizado: {creditos} crédito(s), {clientes} cliente(s) nuevo(s)", {
          creditos: r?.creditos ?? 0,
          clientes: r?.clientes_nuevos ?? 0,
        }));
      }
      return { resumen: r, espejo: foto };
    } catch (e) {
      if (toasts) fallo(String(e));
      return null;
    } finally {
      setSincronizando(false);
    }
  }

  // Envía la cola de operaciones a la PC. Primero las ventas pendientes: la PC
  // necesita el folio de cada venta para resolver los abonos que lo referencian.
  // Después de aplicar las ops, refresca el espejo con `/api/estado`.
  async function enviarOps(destinoObjeto = null) {
    const objetivo = await destinoActual(destinoObjeto);
    if (!objetivo) {
      avisoSinDestino();
      return null;
    }
    setEnviandoOps(true);
    try {
      let ventas = null;
      try {
        const pendientes = await invoke("lan_ventas_pendientes");
        if ((pendientes?.cantidad || 0) > 0) {
          ventas = await invoke("lan_enviar_ventas", { destino: objetivo });
        }
      } catch (e) {
        // Se continúa: la PC responderá por cada op que no pueda resolver.
        if (toasts) {
          warning(t("No se pudieron enviar las ventas pendientes: {error}", {
            error: String(e).slice(0, 120),
          }));
        }
      }

      const r = await invoke("lan_enviar_ops", { destino: objetivo });
      await invoke("lan_sincronizar_estado", { destino: objetivo }).catch((e) => {
        warning(t("El espejo de la PC puede estar desactualizado: {error}", {
          error: String(e?.message || e).slice(0, 120),
        }));
      });
      await refrescar();

      const opsN = Number(r?.enviadas) || 0;
      const ventasN = Number(ventas?.enviadas) || 0;
      const fallidas = Number(r?.fallidas) || 0;
      if (toasts) {
        if (opsN === 0 && ventasN === 0 && fallidas === 0) {
          info(t("No había nada nuevo que enviar a la PC"));
        } else if (fallidas > 0) {
          warning(t("Enviado: {ops} operación(es) · {fallidas} con error", { ops: opsN, fallidas }));
        } else {
          success(t("Enviado a la PC: {ops} operación(es) y {ventas} venta(s)", { ops: opsN, ventas: ventasN }));
        }
      }
      return { ventas, ops: r };
    } catch (e) {
      if (toasts) fallo(String(e));
      return null;
    } finally {
      setEnviandoOps(false);
    }
  }

  async function descartarOp(id) {
    try {
      await invoke("descartar_op", { id });
      if (toasts) info(t("Operación descartada"));
      await refrescar();
      return true;
    } catch (e) {
      if (toasts) fallo(String(e));
      return false;
    }
  }

  // Apertura/cierre del turno de la PC en vivo (no pasa por la cola).
  async function operarCaja(tipo, datosObjeto, destinoObjeto = null) {
    const objetivo = await destinoActual(destinoObjeto);
    if (!objetivo) {
      avisoSinDestino();
      return null;
    }
    setOperandoCaja(true);
    try {
      const r = await invoke("lan_operar_caja", {
        destino: objetivo,
        tipo,
        datos: JSON.stringify(datosObjeto),
      });
      if (toasts) {
        success(tipo === "caja_apertura" ? t("Turno abierto en la PC") : t("Turno cerrado en la PC"));
      }
      await invoke("lan_sincronizar_estado", { destino: objetivo }).catch((e) => {
        warning(t("El espejo de la PC puede estar desactualizado: {error}", {
          error: String(e?.message || e).slice(0, 120),
        }));
      });
      await refrescar();
      return r;
    } catch (e) {
      if (toasts) fallo(String(e));
      return null;
    } finally {
      setOperandoCaja(false);
    }
  }

  return {
    destino,
    datos,
    actualizado,
    ops,
    cargado,
    sincronizando,
    enviandoOps,
    operandoCaja,
    hayDestino: !!destino,
    refrescar,
    sincronizarEstado,
    enviarOps,
    descartarOp,
    operarCaja,
  };
}
