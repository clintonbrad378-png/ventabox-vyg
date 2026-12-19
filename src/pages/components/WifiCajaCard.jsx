import { Wifi, Send, Search, RefreshCw, MonitorSmartphone, Smartphone } from "lucide-react";
import { useLang } from "../../i18n";
import { useLanWifi, INTERVALOS_AUTO } from "@hooks/useLanWifi";
import { Button, SectionCard, Badge, Select } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

function Switch({ activo, onToggle, label }) {
  return (
    <label className="flex items-center gap-3 cursor-pointer select-none">
      <button
        type="button"
        role="switch"
        aria-checked={activo}
        onClick={onToggle}
        className={`w-10 h-6 rounded-full transition-colors flex-shrink-0 ${activo ? "bg-primary-500" : "bg-surface-600"}`}
      >
        <span className={`block w-4 h-4 m-1 rounded-full bg-white transition-transform ${activo ? "translate-x-4" : ""}`} />
      </button>
      <span className="text-sm text-surface-200">{label}</span>
    </label>
  );
}

// Acceso directo a "Ventas por WiFi" dentro de MiCaja: estado de conexión,
// cola de ventas sin enviar con envío inmediato, envío automático (al
// conectarse la computadora o por periodo) y dispositivos detectados.
export default function WifiCajaCard() {
  const { t } = useLang();
  const lan = useLanWifi({ toasts: true });

  const pendientesN = lan.pendientes?.cantidad || 0;
  const pendientesTotal = lan.pendientes?.total || 0;
  const conectado = lan.conexion?.conectado === true;
  const desconectado = lan.conexion?.conectado === false;

  const badgeConexion = conectado ? (
    <Badge variant="success" dot size="sm">{t("WiFi conectado")}</Badge>
  ) : desconectado ? (
    <Badge variant="danger" dot size="sm">{t("Sin conexión por WiFi")}</Badge>
  ) : (
    <Badge variant="secondary" dot size="sm">{t("WiFi en espera")}</Badge>
  );

  const destinoTexto = lan.destino
    ? `${lan.destino.ip} · ${lan.destino.puerto}`
    : null;

  return (
    <SectionCard
      title={t("Ventas por WiFi")}
      icon={Wifi}
      action={badgeConexion}
      footer={
        !lan.auto.activo ? (
          <p className="text-xs text-surface-500">
            {t("Activa el envío automático para mandar la cola ni bien la computadora se conecte, y repetirlo cada periodo.")}
          </p>
        ) : conectado ? (
          <p className="text-xs text-success-500/80">
            {t("Conectado: la cola se envió y se repetirá cada {n} min", { n: lan.auto.intervalo })}
          </p>
        ) : (
          <p className="text-xs text-surface-500">
            {t("Buscando la computadora: en cuanto la encuentre se mandará la cola de ventas.")}
          </p>
        )
      }
    >
      <div className="flex flex-col sm:flex-row sm:items-center gap-4 justify-between">
        <div>
          <p className="text-3xl font-bold font-mono text-surface-50 tabular-nums">
            ${fmt2(pendientesTotal)}
          </p>
          <p className="text-xs text-surface-500 mt-1">
            {t("Ventas sin enviar a la computadora")}
            {pendientesN === 0 && ` · ${t("todo enviado")}`}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            icon={Send}
            onClick={() => lan.enviar()}
            isLoading={lan.enviando}
            disabled={lan.enviando || (lan.pendientes && lan.pendientes.cantidad === 0)}
          >
            {t("Enviar ahora")}
          </Button>
          <Button
            variant="outline"
            icon={Search}
            onClick={() => lan.buscarServidor()}
            isLoading={lan.buscando}
            disabled={lan.buscando}
          >
            {t("Buscar PC")}
          </Button>
          <Button variant="ghost" size="icon" icon={RefreshCw} onClick={lan.refrescar} title={t("Actualizar")} />
        </div>
      </div>

      {destinoTexto && (
        <p className="text-xs text-surface-500 mt-3">
          {t("Destino guardado")}: <span className="font-mono text-surface-300">{destinoTexto}</span>
        </p>
      )}

      <div className="flex flex-col sm:flex-row sm:items-center gap-3 justify-between border-t border-surface-700 pt-4 mt-4">
        <div className="flex items-center gap-3">
          <Switch activo={lan.auto.activo} onToggle={lan.alternarAuto} label={t("Envío automático")} />
          {lan.auto.activo && (
            <Select
              value={String(lan.auto.intervalo)}
              onChange={(e) => lan.cambiarIntervalo(Number(e.target.value))}
              options={INTERVALOS_AUTO.map((n) => ({ value: String(n), label: t("Cada {n} min", { n }) }))}
              className="w-32"
            />
          )}
        </div>
        <div className="flex items-center gap-2">
          {lan.servidor.activo ? (
            <>
              <Badge variant="primary" size="sm" dot><MonitorSmartphone size={12} /> {t("Servidor activo en este equipo")}</Badge>
              <Button variant="ghost" size="sm" onClick={lan.detenerServidor}>{t("Detener")}</Button>
            </>
          ) : (
            <>
              <Button variant="secondary" size="sm" icon={MonitorSmartphone} onClick={lan.iniciarServidor}>
                {t("Recibir ventas aquí")}
              </Button>
            </>
          )}
        </div>
      </div>

      {lan.dispositivos.length > 0 && (
        <div className="mt-4 border-t border-surface-700 pt-4">
          <p className="text-xs font-semibold uppercase tracking-wider text-surface-500 mb-2">
            {t("Dispositivos detectados")}
          </p>
          <div className="flex flex-wrap gap-2">
            {lan.dispositivos.slice(0, 6).map((d) => (
              <Badge
                key={d.id}
                variant={d.bloqueado ? "warning" : d.en_linea ? "success" : "secondary"}
                size="sm"
                dot
                title={d.negocio_nombre || t("Tienda principal")}
              >
                <Smartphone size={12} />
                {d.nombre || d.id.slice(0, 8)}
                {d.negocio_id > 0 && d.negocio_nombre && (
                  <span className="text-primary-400">· {d.negocio_nombre}</span>
                )}
                {d.bloqueado && (
                  <span className="font-medium">· {t("Bloqueado")}</span>
                )}
                {(d.ultima_conexion || "").length >= 16 && (
                  <span className="text-surface-500 font-mono">
                    {t("últ. {hora}", { hora: d.ultima_conexion.slice(11, 16) })}
                  </span>
                )}
              </Badge>
            ))}
          </div>
          <p className="text-xs text-surface-600 mt-2">
            {t(
              "Si un teléfono debe sumar a otro negocio (punto de Mi Cadena), asígnalo en Mis Negocios → «Puntos de venta por WiFi»."
            )}
          </p>
        </div>
      )}
    </SectionCard>
  );
}
