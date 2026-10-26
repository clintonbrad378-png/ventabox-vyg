import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MonitorSmartphone, RefreshCcw, Trash2, Smartphone, Wifi, WifiOff } from "lucide-react";
import { useLang } from "../../i18n";
import { useToast } from "@hooks/useToast";
import { Badge, Button, Select, SectionCard } from "../../components/ui";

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
  const [cargando, setCargando] = useState(true);

  const refrescar = useCallback(() => {
    invoke("lan_listar_puntos")
      .then((lista) => setPuntos(lista || []))
      .catch(() => {})
      .finally(() => setCargando(false));
  }, []);

  const cargarNegocios = useCallback(() => {
    invoke("listar_negocios")
      .then((lista) =>
        setNegocios(
          (lista || []).filter((n) => n.negocio_id !== 0 && n.activo !== 0)
        )
      )
      .catch(() => {});
  }, []);

  useEffect(() => {
    refrescar();
    cargarNegocios();
    const quitar = [
      listen("lan-dispositivo-conectado", refrescar),
      listen("lan-punto-asignado", refrescar),
    ];
    const tantoCadaRato = setInterval(refrescar, 20000);
    return () => {
      tantoCadaRato && clearInterval(tantoCadaRato);
      quitar.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [refrescar, cargarNegocios]);

  async function asignar(p, negocioId) {
    try {
      await invoke("lan_asignar_punto", {
        dispositivoId: p.dispositivo_id,
        negocioId: negocioId > 0 ? negocioId : null,
        alias: p.nombre || null,
      });
      success(
        negocioId > 0
          ? t("Ventas de «{punto}» registrarán en «{negocio}»", { punto: p.nombre, negocio: negocios.find((n) => n.negocio_id === negocioId)?.nombre || "" })
        : t("«{punto}» quedó como tienda principal", { punto: p.nombre })
      );
      refrescar();
    } catch (e) {
      error(String(e));
    }
  }

  async function quitar(p) {
    if (!confirm(t("¿Olvidar este dispositivo por WiFi? Dejará de aparecer como punto registrado (su historial de ventas se mantiene)."))) return;
    try {
      await invoke("lan_eliminar_punto", { dispositivoId: p.dispositivo_id });
      success(t("Dispositivo olvidado: «{nombre}»", { nombre: p.nombre }));
      refrescar();
    } catch (e) {
      error(String(e));
    }
  }

  const opcionesNegocio = [
    { value: "0", label: t("Tienda principal") },
    ...negocios.map((n) => ({ value: String(n.negocio_id), label: n.nombre })),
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
          "Cada teléfono que envía ventas por WiFi aparece aquí. Asígnalo a un negocio de Mi Cadena para que sus ventas se registren en la caja e inventario de ese negocio; la tienda principal funciona como antes. La asignación queda guardada: el teléfono ni se entera de que tiene otro destino."
        )}
      </p>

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
            const negocioNombre = negocioId > 0 ? p.negocio_nombre || "" : t("Tienda principal");
            return (
              <div
                key={p.dispositivo_id}
                className="rounded-xl border border-surface-700 bg-surface-900/40 p-3 flex flex-col lg:flex-row lg:items-center gap-3"
              >
                <div className="flex items-center gap-3 min-w-0 flex-1">
                  <div className={`w-9 h-9 rounded-lg flex items-center justify-center shrink-0 ${p.en_linea ? "bg-success-500/10" : "bg-surface-800"}`}>
                    <Smartphone size={16} strokeWidth={1.5} className={p.en_linea ? "text-success-500" : "text-surface-500"} />
                  </div>
                  <div className="min-w-0 flex-1">
                    <p className="text-sm font-medium text-surface-100 truncate flex items-center gap-1.5">
                      {p.en_linea ? (
                        <Wifi size={13} className="text-success-500 shrink-0" />
                      ) : (
                        <WifiOff size={13} className="text-surface-600 shrink-0" />
                      )}
                      {p.nombre || p.nombre_equipo || p.dispositivo_id}
                      <Badge
                        size="xs"
                        dot
                        className="shrink-0"
                        variant={p.en_linea ? "success" : "secondary"}
                      >
                        {p.en_linea ? t("En línea") : t("Desconectado")}
                      </Badge>
                    </p>
                    <p className="text-xs text-surface-500 mt-0.5 truncate">
                      <span className="font-mono">{p.ip}</span>
                      {p.negocio_id > 0 && p.negocio_nombre ? <> · {p.negocio_nombre}</> : null}
                      {(p.ultima_conexion || "").length >= 16 && (
                        <> · {t("últ. {hora}", { hora: p.ultima_conexion.slice(11, 16) })}</>
                      )}
                      {typeof p.segundos_sin_contacto === "number" && !p.en_linea && (
                        <> · {t("sin contacto {n} s", { n: p.segundos_sin_contacto })}</>
                      )}
                    </p>
                  </div>
                </div>
                <div className="flex items-center gap-2 lg:w-72 shrink-0">
                  <Select
                    value={String(negocioId)}
                    onChange={(e) => asignar(p, Number(e.target.value))}
                    options={opcionesNegocio}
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
