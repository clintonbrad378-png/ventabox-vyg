import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { RefreshCcw } from "lucide-react";
import { useLang } from "../../i18n";
import { useToast } from "@hooks/useToast";
import { INTERVALOS_AUTO } from "@hooks/useLanWifi";
import { Badge, Button, Select } from "../../components/ui";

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

// Controles del envío automático de ventas: al detectar la conexión con la
// computadora o cada periodo fijo (motor en Rust, vive en segundo plano).
// Es autocontenido: no depende del componente padre ni del hook de MiCaja.
export default function WifiAutoControls() {
  const { t } = useLang();
  const { success, error: fallo } = useToast();

  const [auto, setAuto] = useState({ activo: false, intervalo: 5 });
  const [conexion, setConexion] = useState(null);
  const [ultimoEnvio, setUltimoEnvio] = useState(null);
  const [dispositivos, setDispositivos] = useState([]);

  const refrescar = () => {
    invoke("lan_obtener_auto").then(setAuto).catch(() => {});
    invoke("lan_dispositivos_conectados").then(setDispositivos).catch(() => {});
  };

  useEffect(() => {
    refrescar();
    const quitar = [
      listen("lan-conexion-cambiada", (e) => setConexion(e.payload ?? null)),
      listen("lan-dispositivo-conectado", () => {
        invoke("lan_dispositivos_conectados").then(setDispositivos).catch(() => {});
      }),
      listen("lan-envio-auto", (e) => {
        setUltimoEnvio(e.payload || null);
      }),
    ];
    return () => { quitar.forEach((p) => p.then((fn) => fn()).catch(() => {})); };
  }, []);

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

  const conectado = conexion?.conectado === true;

  return (
    <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-3">
      <div className="flex flex-wrap items-center gap-3 justify-between">
        <div className="flex flex-wrap items-center gap-3">
          <Switch
            activo={auto.activo}
            onToggle={() => guardarAuto({ ...auto, activo: !auto.activo })}
            label={t("Envío automático de ventas")}
          />
          {auto.activo && (
            <Select
              value={String(auto.intervalo)}
              onChange={(e) => guardarAuto({ ...auto, intervalo: Number(e.target.value) })}
              options={INTERVALOS_AUTO.map((n) => ({ value: String(n), label: t("Cada {n} min", { n }) }))}
              className="w-32"
            />
          )}
        </div>
        <div className="flex items-center gap-2">
          {conectado ? (
            <Badge variant="success" dot size="sm">{t("WiFi conectado")}</Badge>
          ) : (
            <Badge variant="secondary" dot size="sm">{t("WiFi en espera")}</Badge>
          )}
          <Button variant="ghost" size="sm" icon={RefreshCcw} onClick={refrescar} title={t("Actualizar")} />
        </div>
      </div>
      <p className="text-xs text-surface-500">
        {auto.activo
          ? conectado
            ? t("Conectado: la cola se envió y se repetirá cada {n} min", { n: auto.intervalo })
            : t("Activo: en cuanto la computadora se conecte se manda la cola, y luego cada {n} min.", { n: auto.intervalo })
          : t("Actívalo para mandar la cola de ventas ni bien la computadora se conecte, y repetirlo cada periodo.")}
      </p>
      {dispositivos.length > 0 && (
        <p className="text-xs text-surface-500">
          {t("Dispositivos detectados en esta sesión")}: {dispositivos.map((d) => d.nombre || d.id).join(", ")}
        </p>
      )}
      {ultimoEnvio?.enviadas > 0 && (
        <p className="text-xs text-success-500">
          {t("Envío automático: {n} venta(s) nueva(s) importada(s)", { n: ultimoEnvio.enviadas })}
        </p>
      )}
      {ultimoEnvio?.error && (
        <p className="text-xs text-danger-400">
          {t("El envío automático falló: {error}", { error: String(ultimoEnvio.error).slice(0, 120) })}
        </p>
      )}
    </div>
  );
}
