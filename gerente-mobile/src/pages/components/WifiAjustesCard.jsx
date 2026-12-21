import { useEffect, useState } from "react";
import { CloudDownload, Save, Search, Send, Wifi } from "lucide-react";
import { useLang } from "../../i18n";
import { INTERVALOS_AUTO, useLanWifi } from "../../hooks/useLanWifi";
import { Button, Input, SectionCard, Select } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";
import { ConexionBadge, Switch, UltimoResultado } from "./WifiComunes";

// Sección WiFi completa de Ajustes: las mismas acciones que la tarjeta de Mi
// Caja más la entrada manual de IP/puerto/PIN (validada) y la lista de
// computadoras descubiertas para elegir. Solo lado cliente: el servidor WiFi
// vive en la app de escritorio.
export default function WifiAjustesCard() {
  const { t } = useLang();
  const lan = useLanWifi();

  const [form, setForm] = useState({ ip: "", puerto: "", pin: "" });
  const [errores, setErrores] = useState({});

  // El formulario se llena con el destino guardado (al abrir o al descubrir).
  useEffect(() => {
    if (!lan.destino) return;
    setForm({ ip: lan.destino.ip, puerto: String(lan.destino.puerto), pin: lan.destino.pin });
  }, [lan.destino]);

  const pendientesN = lan.pendientes?.cantidad || 0;
  const pendientesTotal = lan.pendientes?.total || 0;

  // Valida IP (IPv4), puerto (1–65535) y PIN no vacío. Devuelve el destino
  // limpio o null; los errores quedan visibles bajo cada campo.
  function validar() {
    const e = {};
    const ip = form.ip.trim();
    const octetos = ip.split(".");
    if (!/^\d{1,3}(\.\d{1,3}){3}$/.test(ip) || octetos.some((o) => Number(o) > 255)) {
      e.ip = t("Ingresa una IP válida (ej. 192.168.1.10)");
    }
    const puerto = Number(form.puerto);
    if (!Number.isInteger(puerto) || puerto < 1 || puerto > 65535) {
      e.puerto = t("El puerto debe estar entre 1 y 65535");
    }
    if (!form.pin.trim()) e.pin = t("El PIN no puede estar vacío");
    setErrores(e);
    return Object.keys(e).length === 0 ? { ip, puerto, pin: form.pin.trim() } : null;
  }

  async function usarEncontrado(s) {
    setForm({ ip: s.ip, puerto: String(s.puerto), pin: s.pin });
    setErrores({});
    await lan.guardarDestino({ ip: s.ip, puerto: s.puerto, pin: s.pin, negocio: s.negocio });
  }

  return (
    <SectionCard
      title={t("Sincronización WiFi")}
      icon={Wifi}
      action={<ConexionBadge conexion={lan.conexion} />}
      contentClassName="space-y-4"
    >
      <p className="text-sm text-surface-400">
        {t("Conecta este teléfono con la computadora para enviar las ventas del turno y bajar los cambios del catálogo.")}
      </p>

      {/* Destino guardado y cola pendiente */}
      <div className="grid grid-cols-2 gap-2">
        <div className="rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
          <p className="text-[11px] text-surface-400">{t("Destino guardado")}</p>
          {lan.destino ? (
            <p className="truncate font-mono text-sm text-surface-100">
              {lan.destino.ip}:{lan.destino.puerto}
            </p>
          ) : (
            <p className="text-sm text-surface-500">{t("Sin servidor guardado")}</p>
          )}
        </div>
        <div className="rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
          <p className="text-[11px] text-surface-400">{t("Ventas sin enviar")}</p>
          <p className="font-mono text-sm font-semibold text-surface-50 tabular-nums">
            {pendientesN} · ${fmt2(pendientesTotal)}
          </p>
        </div>
      </div>

      {/* Entrada manual del servidor */}
      <div className="space-y-2">
        <div className="grid grid-cols-2 gap-2">
          <div className="col-span-2">
            <Input
              label={t("IP de la computadora")}
              placeholder="192.168.1.10"
              inputMode="decimal"
              value={form.ip}
              onChange={(e) => setForm({ ...form, ip: e.target.value })}
              error={errores.ip}
            />
          </div>
          <Input
            label={t("Puerto")}
            inputMode="numeric"
            value={form.puerto}
            onChange={(e) => setForm({ ...form, puerto: e.target.value.replace(/\D/g, "") })}
            error={errores.puerto}
          />
          <Input
            label={t("PIN de sesión")}
            inputMode="numeric"
            value={form.pin}
            onChange={(e) => setForm({ ...form, pin: e.target.value })}
            error={errores.pin}
          />
        </div>
        <div className="grid grid-cols-2 gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => {
              const d = validar();
              if (d) lan.probarConexion(d);
            }}
          >
            {t("Probar conexión")}
          </Button>
          <Button
            variant="outline"
            size="sm"
            icon={Save}
            onClick={() => {
              const d = validar();
              if (d) lan.guardarDestino(d);
            }}
          >
            {t("Guardar")}
          </Button>
        </div>
        {lan.conexion?.conectado === true && (
          <p className="text-xs text-success-400">
            {t("Conectado a {negocio}", { negocio: lan.conexion.negocio || "VentaBox" })}
          </p>
        )}
        {lan.conexion?.conectado === false && lan.conexion?.error && (
          <p className="break-words text-xs text-danger-400">{String(lan.conexion.error).slice(0, 160)}</p>
        )}
      </div>

      {/* Acciones sobre la computadora configurada */}
      <div className="grid grid-cols-2 gap-2">
        <Button
          variant="outline"
          size="sm"
          icon={Search}
          onClick={() => lan.buscarServidor({ guardar: false })}
          isLoading={lan.buscando}
          disabled={lan.buscando}
          className="col-span-2"
        >
          {t("Buscar PC en la red")}
        </Button>
        <Button
          size="sm"
          icon={Send}
          onClick={() => {
            const d = validar();
            if (d) lan.enviar(d);
          }}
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
          onClick={() => {
            const d = validar();
            if (d) lan.sincronizarCatalogo(d);
          }}
          isLoading={lan.sincronizando}
          disabled={lan.sincronizando}
          className="col-span-2"
        >
          {t("Sincronizar catálogo")}
        </Button>
      </div>

      {/* Computadoras descubiertas para elegir */}
      {lan.servidoresEncontrados.length > 0 && (
        <div className="space-y-2 rounded-xl border border-surface-700 bg-surface-900/40 p-3">
          <p className="text-xs font-semibold text-surface-200">{t("Computadoras encontradas en la red")}</p>
          {lan.servidoresEncontrados.map((s) => (
            <div
              key={`${s.ip}-${s.puerto}`}
              className="flex items-center justify-between gap-2 border-t border-surface-700 pt-2 first:border-0 first:pt-0"
            >
              <div className="min-w-0 text-xs">
                <p className="truncate text-surface-200">{s.negocio || "VentaBox"}</p>
                <p className="truncate font-mono text-surface-500">
                  {s.ip}:{s.puerto}
                  {s.pin ? ` · ${t("PIN")} ${s.pin}` : ""}
                </p>
              </div>
              <Button size="sm" variant="ghost" onClick={() => usarEncontrado(s)}>
                {t("Usar")}
              </Button>
            </div>
          ))}
        </div>
      )}

      {/* Envío automático (motor en Rust) */}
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

      <p className="rounded-xl border border-warning-500/30 bg-warning-500/5 px-3 py-2 text-xs text-warning-400">
        {t("La PC debe tener el servidor WiFi activo (Configuración → WiFi en la app de escritorio).")}
      </p>
    </SectionCard>
  );
}
