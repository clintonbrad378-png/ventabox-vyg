import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Check, Lock, MonitorSmartphone, RefreshCcw, Trash2, Smartphone, Wifi, WifiOff } from "lucide-react";
import { useLang } from "../../i18n";
import { useToast } from "@hooks/useToast";
import { Badge, Button, Select, SectionCard } from "../../components/ui";

// Un dispositivo se considera en línea si contactó al servidor en los
// últimos 120 segundos (mismo umbral que `EN_LINEA_SEGUNDOS` en lan.rs).
const EN_LINEA_SEGUNDOS = 120;

// Panel de "Puntos de venta por WiFi": muestra los teléfonos que se conectan
// a esta computadora para enviar ventas, en qué negocio de Mi Cadena se
// registran y si están en línea ahora mismo. Asignar un punto a un negocio
// hace que sus ventas entren a la caja e inventario de ESE negocio; si queda
// en "Tienda principal" entra a la caja común como siempre.
export default function WifiPuntos() {
  const { t } = useLang();
  const { success, error } = useToast();

  const [puntos, setPuntos] = useState([]);
  const [negocios, setNegocios] = useState([]);
  const [negociosCargados, setNegociosCargados] = useState(false);
  const [estadoCajas, setEstadoCajas] = useState(null);
  const [cargando, setCargando] = useState(true);
  const [activandoId, setActivandoId] = useState(null);
  const refrescoEnCurso = useRef(false);
  const refrescoPendiente = useRef(false);

  // Refresca puntos y cupo juntos: `estado_cajas` valida la licencia y
  // sincroniza los bloqueos antes de listar, así la lista y el panel quedan
  // consistentes en una sola pasada (eventos e intervalo llaman aquí).
  // Si ya hay un refresco en curso (p. ej. el intervalo y un evento a la vez)
  // se encola uno solo más en vez de ejecutar dos en paralelo.
  const refrescar = useCallback(async () => {
    if (refrescoEnCurso.current) {
      refrescoPendiente.current = true;
      return;
    }
    refrescoEnCurso.current = true;
    try {
      do {
        refrescoPendiente.current = false;
        try {
          setEstadoCajas(await invoke("estado_cajas"));
        } catch {
          // Sin licencia válida no hay cupo que mostrar; se oculta el panel.
          setEstadoCajas(null);
        }
        try {
          const lista = await invoke("lan_listar_puntos");
          setPuntos(lista || []);
        } catch {
          // El servidor LAN puede estar detenido; se reintenta en el próximo ciclo.
        } finally {
          setCargando(false);
        }
      } while (refrescoPendiente.current);
    } finally {
      refrescoEnCurso.current = false;
    }
  }, []);

  // Negocios habilitados como destino de un punto WiFi.
  const cargarDatos = useCallback(async () => {
    try {
      const lista = await invoke("listar_negocios");
      setNegocios((lista || []).filter((n) => n.id > 0 && n.activo !== false && !n.bloqueado));
      setNegociosCargados(true);
    } catch {
      // Se conserva la lista previa si falla la consulta.
    }
  }, []);

  useEffect(() => {
    let vivo = true;
    (async () => {
      await cargarDatos();
      if (vivo) await refrescar();
    })();
    const quitar = [
      listen("lan-dispositivo-conectado", refrescar),
      listen("lan-punto-asignado", refrescar),
    ];
    const tantoCadaRato = setInterval(() => {
      // Revalida negocios por si cambiaron en otra pantalla y refresca
      // puntos/cupo vistos.
      cargarDatos().then(refrescar);
    }, 20000);
    return () => {
      vivo = false;
      tantoCadaRato && clearInterval(tantoCadaRato);
      quitar.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [refrescar, cargarDatos]);

  async function asignar(p, negocioId) {
    try {
      await invoke("lan_asignar_punto", {
        dispositivoId: p.id,
        negocioId: negocioId > 0 ? negocioId : null,
        alias: p.nombre || null,
      });
      success(
        negocioId > 0
          ? t("Ventas de «{punto}» registrarán en «{negocio}»", {
              punto: p.nombre || p.id,
              negocio: negocios.find((n) => n.id === negocioId)?.nombre || "",
            })
          : t("«{punto}» quedó como tienda principal", { punto: p.nombre || p.id })
      );
      // El backend emite `lan-punto-asignado` y el listener refresca la lista.
    } catch (e) {
      error(String(e));
      // El <select> ya mostró el nuevo valor; refrescar (puntos + cupo) lo
      // devuelve a la asignación real (por ejemplo si no había cupo de cajas).
      await refrescar();
    }
  }

  async function quitar(p) {
    if (!confirm(t("¿Olvidar este dispositivo por WiFi? Dejará de aparecer como punto registrado (su historial de ventas se mantiene)."))) return;
    try {
      await invoke("lan_eliminar_punto", { dispositivoId: p.id });
      success(t("Dispositivo olvidado: «{nombre}»", { nombre: p.nombre || p.id }));
      // El backend emite `lan-punto-asignado` y el listener refresca la lista.
    } catch (e) {
      error(String(e));
      await refrescar();
    }
  }

  async function activarPuntoPlan(p) {
    setActivandoId(p.id);
    try {
      await invoke("activar_wifi_punto_plan", { dispositivoId: p.id });
      success(t("Caja activada. Las demás cajas bloqueadas por licencia conservan sus datos."));
      // El backend emite `lan-punto-asignado` y el listener refresca la lista.
    } catch (e) {
      error(String(e));
      await refrescar();
    } finally {
      setActivandoId(null);
    }
  }

  const opcionesNegocio = [
    { value: "0", label: t("Tienda principal") },
    ...negocios.map((n) => ({ value: String(n.id), label: n.nombre })),
  ];

  return (
    <SectionCard
      title={t("Puntos de venta por WiFi")}
      icon={MonitorSmartphone}
      action={
        <div className="flex items-center gap-2">
          <Badge variant="secondary" size="sm">
            {t("{n} dispositivo(s)", { n: puntos.length })}
          </Badge>
          <Button variant="ghost" size="icon" icon={RefreshCcw} onClick={refrescar} title={t("Actualizar")} />
        </div>
      }
    >
      <p className="text-sm text-surface-400">
        {t(
          "Cada teléfono que envía ventas por WiFi aparece aquí. Asígnalo a un negocio de Mi Cadena para que sus ventas se registren en la caja e inventario de ese negocio; la tienda principal funciona como antes. La asignación queda guardada: el teléfono ni se entera de que tiene otro destino. Todos los puntos consumen cupo de cajas de la licencia, incluida la tienda principal."
        )}
      </p>

      {estadoCajas && (
        <div className="mt-4 rounded-xl border border-surface-700 bg-surface-900/40 px-4 py-3 text-sm space-y-1">
          {estadoCajas.legacy ? (
            <p className="text-surface-200 font-medium">
              {t("Licencia sin límite de cajas (legacy): puedes registrar puntos WiFi sin cupo.")}
            </p>
          ) : (
            <>
              <p className="text-surface-200 font-medium">
                {t("Cajas de la licencia: {usadas} usada(s) de {total} (incluye la PC) · {disponibles} disponible(s)", {
                  usadas: estadoCajas.usadas,
                  total: estadoCajas.total_permitido ?? 0,
                  disponibles: estadoCajas.disponibles ?? 0,
                })}
              </p>
              <p className="text-surface-400">
                {t("Cajas extra: {n} · móviles habilitados: {m}", {
                  n: estadoCajas.cajas_extra ?? 0,
                  m: estadoCajas.moviles_permitidos ?? 0,
                })}
              </p>
            </>
          )}
          <p className="text-xs text-surface-500">
            {t("Bloqueadas por licencia: {b} · bloqueadas por plan/negocio: {p}", {
              b: estadoCajas.bloqueadas_licencia,
              p: estadoCajas.bloqueadas_plan,
            })}
          </p>
          <p className="text-xs text-surface-500">
            {t("Registradas: {r} (se conservan aunque estén bloqueadas)", { r: estadoCajas.registradas })}
          </p>
          <p className="text-xs text-surface-500">
            {t("El Plan Pro quita los límites de negocios y almacenes, pero las cajas siguen el cupo de la licencia (cajas extra).")}
          </p>
        </div>
      )}

      {(estadoCajas?.bloqueadas_licencia || 0) > 0 && (
        <div className="mt-3 rounded-xl border border-warning-500/30 bg-warning-500/5 px-4 py-3 text-sm text-warning-500">
          {t(
            "Hay {n} caja(s) bloqueada(s) por el cupo de cajas de la licencia. Sus datos e historial se conservan: usa «Mantener activa» en la caja que quieras usar o solicita una licencia con más cajas extra (o una nueva licencia) para reactivarlas.",
            { n: estadoCajas.bloqueadas_licencia }
          )}
        </div>
      )}

      {cargando ? (
        <div className="space-y-2 mt-4">
          <div className="h-12 bg-surface-800/60 rounded-xl animate-pulse" />
          <div className="h-12 bg-surface-800/60 rounded-xl animate-pulse" />
        </div>
      ) : puntos.length === 0 ? (
        <div className="text-center py-8 text-surface-500">
          <MonitorSmartphone className="w-10 h-10 mx-auto mb-2 opacity-50" />
          <p className="text-sm">{t("Ningún teléfono conectado todavía")}</p>
          <p className="text-xs mt-1">
            {t(
              "Inicia el servidor en Configuración → «Ventas por WiFi (turno móvil)» y conecta los teléfonos a la misma red."
            )}
          </p>
        </div>
      ) : (
        <div className="mt-4 space-y-2">
          {puntos.map((p) => {
            const negocioId = p.negocio_id || 0;
            const negocioNombre = negocioId > 0 ? (p.negocio_nombre || "") : t("Tienda principal");
            const enLinea = typeof p.en_linea === "boolean"
              ? p.en_linea
              : typeof p.segundos_sin_contacto === "number" && p.segundos_sin_contacto <= EN_LINEA_SEGUNDOS;
            // El backend nuevo separa el motivo del bloqueo; con uno viejo se
            // usa el flag combinado `bloqueado`.
            const sinMotivo = p.bloqueado_licencia === undefined && p.bloqueado_plan === undefined;
            const bloqueadoLicencia = sinMotivo ? !!p.bloqueado : !!p.bloqueado_licencia;
            const bloqueadoPlan = sinMotivo ? false : !!p.bloqueado_plan;
            const bloqueado = bloqueadoLicencia || bloqueadoPlan;
            // Un punto asignado a un negocio bloqueado/inactivo no aparece en
            // la lista de destinos habilitados; se muestra como opción fija
            // deshabilitada para no perder de vista su asignación actual.
            // Si la lista de negocios no cargó, no se puede saber si está
            // bloqueado: se muestra el id actual sin marcarlo.
            const negocioEnLista = negocios.some((n) => n.id === negocioId);
            const negocioAsignadoBloqueado = negociosCargados && negocioId > 0 && !negocioEnLista;
            const opcionesPunto = negocioId > 0 && !negocioEnLista
              ? [
                  {
                    value: String(negocioId),
                    label: negocioAsignadoBloqueado
                      ? `${negocioNombre} (${t("Bloqueado")})`
                      : negocioNombre || String(negocioId),
                    disabled: negocioAsignadoBloqueado,
                  },
                  ...opcionesNegocio,
                ]
              : opcionesNegocio;
            return (
              <div
                key={p.id}
                className={`rounded-xl border p-3 flex flex-col gap-3 ${bloqueado ? "border-warning-500/40 bg-warning-500/5" : "border-surface-700 bg-surface-900/40"}`}
              >
                <div className="flex flex-col lg:flex-row lg:items-center gap-3">
                  <div className="flex items-center gap-3 min-w-0 flex-1">
                    <div className={`w-9 h-9 rounded-lg flex items-center justify-center shrink-0 ${enLinea ? "bg-success-500/10" : "bg-surface-800"}`}>
                      <Smartphone size={16} strokeWidth={1.5} className={enLinea ? "text-success-500" : "text-surface-500"} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-medium text-surface-100 flex flex-wrap items-center gap-1.5">
                        {enLinea ? (
                          <Wifi size={13} className="text-success-500 shrink-0" />
                        ) : (
                          <WifiOff size={13} className="text-surface-600 shrink-0" />
                        )}
                        <span className="truncate">{p.nombre || p.id}</span>
                        <Badge
                          size="sm"
                          dot
                          className="shrink-0"
                          variant={enLinea ? "success" : "secondary"}
                        >
                          {enLinea ? t("En línea") : t("Desconectado")}
                        </Badge>
                        {bloqueadoLicencia && (
                          <Badge size="sm" icon={Lock} variant="warning" className="shrink-0">
                            {t("Bloqueada por licencia")}
                          </Badge>
                        )}
                        {bloqueadoPlan && (
                          <Badge size="sm" icon={Lock} variant="warning" className="shrink-0">
                            {t("Negocio bloqueado")}
                          </Badge>
                        )}
                      </p>
                      <p className="text-xs text-surface-500 mt-0.5 truncate">
                        <span className="font-mono">{p.ip}</span>
                        {negocioId > 0 && negocioNombre ? <> · {negocioNombre}</> : null}
                        {(p.ultima_conexion || "").length >= 16 && (
                          <> · {t("últ. {hora}", { hora: p.ultima_conexion.slice(11, 16) })}</>
                        )}
                        {typeof p.segundos_sin_contacto === "number" && !enLinea && (
                          <> · {t("sin contacto {n} s", { n: p.segundos_sin_contacto })}</>
                        )}
                      </p>
                    </div>
                  </div>
                  <div className="flex items-center gap-2 lg:w-72 shrink-0">
                    <Select
                      value={String(negocioId)}
                      onChange={(e) => asignar(p, Number(e.target.value))}
                      options={opcionesPunto}
                      className="flex-1"
                      aria-label={t("Negocio del punto")}
                    />
                    <Button
                      variant="ghost"
                      size="icon"
                      icon={Trash2}
                      onClick={() => quitar(p)}
                      className="text-danger-500 hover:text-danger-400"
                      aria-label={t("Olvidar dispositivo")}
                    />
                  </div>
                </div>
                {bloqueado && (
                  <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2 border-t border-warning-500/20 pt-3">
                    <div className="space-y-1">
                      <p className="text-xs text-warning-500">
                        {bloqueadoPlan
                          ? t("Bloqueada porque su negocio asignado está bloqueado o inactivo. Activa primero ese negocio o asígnalo a la tienda principal.")
                          : t("Bloqueada por el cupo de cajas de la licencia. Puedes elegirla con «Mantener activa» o solicitar una licencia con más cajas extra.")}
                      </p>
                      {bloqueadoPlan && bloqueadoLicencia && (
                        <p className="text-xs text-warning-500/80">
                          {t("También está bloqueada por el cupo de la licencia: después de activar el negocio podrás elegirla con «Mantener activa».")}
                        </p>
                      )}
                    </div>
                    {bloqueadoLicencia && !bloqueadoPlan && (
                      <Button
                        variant="primary"
                        size="sm"
                        icon={Check}
                        className="shrink-0 justify-center"
                        disabled={activandoId === p.id}
                        onClick={() => activarPuntoPlan(p)}
                      >
                        {t("Mantener activa")}
                      </Button>
                    )}
                  </div>
                )}
              </div>
            );
          })}
          <p className="text-xs text-surface-600 pt-1">
            {t("Las ventas del punto también se anotan en su historial; el stock no puede quedar negativo.")}
          </p>
        </div>
      )}
    </SectionCard>
  );
}
