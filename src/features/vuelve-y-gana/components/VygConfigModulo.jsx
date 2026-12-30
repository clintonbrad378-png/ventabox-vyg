import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CheckCircle2, Settings, XCircle } from "lucide-react";
import { useLang } from "../../../i18n";
import { useToast } from "../../../hooks/useToast";
import { parseNum } from "../../../utils/numbers";
import { Badge, Button, Input, SectionCard } from "../../../components/ui";
import { useVygConfig } from "../VygConfigContext";
import { esErrorSesionVyg } from "../utils";

// Configuración del módulo (solo dueño): activar/desactivar, nombre editable
// y porcentaje de pérdida. Se usa en el panel del dueño y en la vista cuando
// el módulo está desactivado.
export default function VygConfigModulo({ config, onConfigurada, onSesionInvalida }) {
  const { t } = useLang();
  const { success, error } = useToast();
  const { recargarConfig } = useVygConfig();

  const [nombre, setNombre] = useState(() => config?.nombre || "");
  const [porcentaje, setPorcentaje] = useState(() =>
    config?.porcentaje_perdida === null || config?.porcentaje_perdida === undefined
      ? ""
      : String(config.porcentaje_perdida)
  );
  const [guardando, setGuardando] = useState(null);

  const nombreActual = config?.nombre || "";
  const porcentajeActual = config?.porcentaje_perdida;

  useEffect(() => {
    if (!config) return;
    setNombre(config.nombre || "");
    setPorcentaje(
      config.porcentaje_perdida === null || config.porcentaje_perdida === undefined
        ? ""
        : String(config.porcentaje_perdida)
    );
  }, [config?.nombre, config?.porcentaje_perdida]);

  if (!config) return null;

  async function aplicar(cambios, clave, mensaje) {
    if (guardando) return;
    setGuardando(clave);
    try {
      await invoke("vyg_configurar_modulo", cambios);
      success(t(mensaje));
      await recargarConfig();
      if (onConfigurada) onConfigurada(cambios);
    } catch (e) {
      const msg = String(e?.message || e);
      if (onSesionInvalida && esErrorSesionVyg(msg)) {
        onSesionInvalida();
      }
      error(msg);
    } finally {
      setGuardando(null);
    }
  }

  function alternarActivo() {
    const nuevo = !config.activo;
    aplicar(
      { activo: nuevo },
      "activo",
      nuevo ? "Módulo activado" : "Módulo desactivado"
    );
  }

  function guardarNombre() {
    const limpio = nombre.trim();
    if (!limpio) {
      error(t("El nombre del módulo no puede estar vacío"));
      return;
    }
    aplicar({ nombre: limpio }, "nombre", "Nombre del módulo actualizado");
  }

  function guardarPorcentaje() {
    const num = parseNum(porcentaje);
    if (!Number.isFinite(num) || num < 0) {
      error(t("El porcentaje debe ser un número mayor o igual a 0"));
      return;
    }
    aplicar({ porcentajePerdida: num }, "porcentaje", "Porcentaje de pérdida actualizado");
  }

  const pctNum = parseNum(porcentaje);
  const pctIgual =
    Number.isFinite(pctNum) &&
    Number.isFinite(Number(porcentajeActual)) &&
    Math.abs(pctNum - Number(porcentajeActual)) < 1e-9;
  const nombreIgual = nombre.trim() === String(nombreActual).trim();

  return (
    <SectionCard title={t("Configuración del módulo")} icon={Settings}>
      <div className="space-y-5">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between rounded-xl border border-surface-700 bg-surface-800/40 p-4">
          <div className="min-w-0">
            <p className="text-sm font-medium text-surface-100 flex items-center gap-2">
              {t("Estado del módulo")}
              <Badge variant={config.activo ? "success" : "secondary"}>
                {config.activo ? t("Activo") : t("Inactivo")}
              </Badge>
            </p>
            <p className="text-xs text-surface-500 mt-1">
              {config.activo
                ? t("Los clientes suman puntos en las ventas.")
                : t("Con el módulo desactivado la app funciona como antes.")}
            </p>
          </div>
          <Button
            variant={config.activo ? "danger" : "success"}
            icon={config.activo ? XCircle : CheckCircle2}
            onClick={alternarActivo}
            isLoading={guardando === "activo"}
            disabled={!!guardando}
            className="shrink-0"
          >
            {config.activo ? t("Desactivar módulo") : t("Activar módulo")}
          </Button>
        </div>

        <div>
          <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
            <div className="flex-1">
              <Input
                label={t("Nombre del módulo")}
                value={nombre}
                onChange={(e) => setNombre(e.target.value)}
                disabled={!!guardando}
              />
            </div>
            <Button
              variant="secondary"
              onClick={guardarNombre}
              isLoading={guardando === "nombre"}
              disabled={!!guardando || nombreIgual}
              className="shrink-0"
            >
              {t("Guardar nombre")}
            </Button>
          </div>
          <p className="text-xs text-surface-500 mt-1.5">
            {t("Se muestra en el menú y en el título de esta sección.")}
          </p>
        </div>

        <div>
          <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
            <div className="flex-1">
              <Input
                label={t("Porcentaje de pérdida (%)")}
                type="number"
                min="0"
                step="0.01"
                inputMode="decimal"
                value={porcentaje}
                onChange={(e) => setPorcentaje(e.target.value)}
                disabled={!!guardando}
              />
            </div>
            <Button
              variant="secondary"
              onClick={guardarPorcentaje}
              isLoading={guardando === "porcentaje"}
              disabled={!!guardando || pctIgual}
              className="shrink-0"
            >
              {t("Guardar porcentaje")}
            </Button>
          </div>
          <p className="text-xs text-surface-500 mt-1.5">
            {t("Se usa para estimar la pérdida al sacar el saldo de transferencia (25 % por defecto).")}
          </p>
        </div>
      </div>
    </SectionCard>
  );
}
