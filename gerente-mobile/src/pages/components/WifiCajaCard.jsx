import { CloudDownload, RefreshCw, Search, Send, Wifi } from "lucide-react";
import { useLang } from "../../i18n";
import { INTERVALOS_AUTO, useLanWifi } from "../../hooks/useLanWifi";
import { Badge, Button, SectionCard, Select } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";
import { ConexionBadge, Switch, UltimoResultado } from "./WifiComunes";

// Tarjeta compacta de «Ventas por WiFi» en Mi Caja. El teléfono es cliente:
// descubre la computadora, envía la cola de ventas y sincroniza el catálogo;
// no inicia servidores ni recibe ventas (eso es de la app de escritorio).
export default function WifiCajaCard() {
  const { t } = useLang();
  const lan = useLanWifi();

  const pendientesN = lan.pendientes?.cantidad || 0;
  const pendientesTotal = lan.pendientes?.total || 0;
  // Nombre del negocio solo si el servidor conocido es el destino guardado.
  const negocioDestino =
    lan.servidor && lan.destino && lan.servidor.ip === lan.destino.ip
      ? lan.servidor.negocio
      : null;

  return (
    <SectionCard
      title={t("Ventas por WiFi")}
      icon={Wifi}
      action={<ConexionBadge conexion={lan.conexion} />}
      contentClassName="space-y-3"
    >
      {/* Destino guardado */}
      <div className="flex items-start justify-between gap-2 rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
        <div className="min-w-0">
          <p className="text-[11px] text-surface-400">{t("Destino guardado")}</p>
          {lan.destino ? (
            <p className="truncate font-mono text-sm text-surface-100">
              {negocioDestino ? `${negocioDestino} · ` : ""}
              {lan.destino.ip}:{lan.destino.puerto}
            </p>
          ) : (
            <p className="text-sm text-surface-500">{t("Sin servidor guardado")}</p>
          )}
        </div>
        <button
          type="button"
          onClick={lan.refrescar}
          aria-label={t("Actualizar")}
          className="shrink-0 rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700"
        >
          <RefreshCw size={16} />
        </button>
      </div>

      {/* Cola de ventas pendientes */}
      <div className="flex items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
        <div className="min-w-0">
          <p className="font-mono text-xl font-bold text-surface-50 tabular-nums">${fmt2(pendientesTotal)}</p>
          <p className="text-[11px] text-surface-500">
            {t("Ventas sin enviar a la computadora")}
            {pendientesN === 0 ? ` · ${t("todo enviado")}` : ` · ${t("{n} venta(s)", { n: pendientesN })}`}
          </p>
        </div>
        <Badge variant={pendientesN > 0 ? "warning" : "success"} size="sm">{pendientesN}</Badge>
      </div>

      {/* Acciones del cliente: sin iniciar/detener servidor */}
      <div className="grid grid-cols-2 gap-2">
        <Button
          variant="outline"
          size="sm"
          icon={Search}
          onClick={() => lan.buscarServidor()}
          isLoading={lan.buscando}
          disabled={lan.buscando}
        >
          {t("Buscar PC")}
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() => lan.probarConexion()}
          disabled={!lan.destino}
        >
          {t("Probar conexión")}
        </Button>
        <Button
          size="sm"
          icon={Send}
          onClick={() => lan.enviar()}
          isLoading={lan.enviando}
          disabled={lan.enviando || pendientesN === 0}
          className="col-span-2"
        >
          {t("Enviar ahora")}
        </Button>
        <Button
          variant="secondary"
          size="sm"
          icon={CloudDownload}
          onClick={() => lan.sincronizarCatalogo()}
          isLoading={lan.sincronizando}
          disabled={lan.sincronizando || !lan.destino}
          className="col-span-2"
        >
          {t("Sincronizar catálogo")}
        </Button>
      </div>

      {lan.conexion?.conectado === false && lan.conexion?.error && (
        <p className="break-words text-xs text-danger-400">{String(lan.conexion.error).slice(0, 160)}</p>
      )}

      {/* Envío automático */}
      <div className="border-t border-surface-700 pt-3">
        <Switch activo={lan.auto.activo} onToggle={lan.alternarAuto} label={t("Envío automático")} />
        {lan.auto.activo && (
          <div className="mt-2">
            <Select
              label={t("Intervalo")}
              value={String(lan.auto.intervalo)}
              onChange={(e) => lan.cambiarIntervalo(Number(e.target.value))}
              options={INTERVALOS_AUTO.map((n) => ({ value: String(n), label: t("Cada {n} min", { n }) }))}
            />
          </div>
        )}
        <p className="mt-2 text-[11px] text-surface-500">
          {lan.auto.activo
            ? t("Activo: en cuanto la computadora se conecte se manda la cola, y luego cada {n} min.", { n: lan.auto.intervalo })
            : t("Actívalo para mandar la cola de ventas ni bien la computadora se conecte, y repetirlo cada periodo.")}
        </p>
      </div>

      <UltimoResultado ultimoEnvio={lan.ultimoEnvio} />
    </SectionCard>
  );
}
