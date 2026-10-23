import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Calculator, Lock, RefreshCcw } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Select, SectionCard } from "../../components/ui";

export default function PonderacionSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [config, setConfig] = useState({ activa: false, modo: "simple" });
  const [saving, setSaving] = useState(false);
  const [recalculando, setRecalculando] = useState(false);
  const esGerente = auth.modo === "gerente";

  useEffect(() => {
    invoke("get_ponderar_costo")
      .then(setConfig)
      .catch(() => {});
  }, []);

  async function guardar(activa, modo) {
    setSaving(true);
    try {
      await invoke("set_ponderar_costo", { activa, modo });
      setConfig({ activa, modo });
      success(t("Ajuste de ponderación de costos guardado"));
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function recalcular() {
    setRecalculando(true);
    try {
      const r = await invoke("recalcular_costos_ponderados");
      if (r.productos_actualizados === 0 && r.sin_historial > 0) {
        success(t("Sin cambios: los productos aún no tienen historial de costos"));
      } else {
        success(
          t("Costos actualizados: {n} producto(s) recalculado(s)", {
            n: r.productos_actualizados,
          })
        );
      }
    } catch (e) {
      error(String(e));
    } finally {
      setRecalculando(false);
    }
  }

  return (
    <SectionCard title={t("Ponderación del precio de costo")} icon={Calculator}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t(
            "Cada vez que cambia el costo de un producto (editar, entradas de mercancía o compras a distribuidores), se guarda en su historial. Con la ponderación activada, el costo vigente pasa a ser el promedio de esos costos en lugar del último registrado."
          )}
        </p>

        <div className="flex flex-wrap items-end gap-3">
          <Select
            label={t("Estado de la ponderación")}
            value={config.activa ? "on" : "off"}
            onChange={(e) => guardar(e.target.value === "on", config.modo)}
            disabled={!esGerente || saving}
            className="w-56"
            options={[
              { value: "off", label: t("Desactivada (último costo)") },
              { value: "on", label: t("Activada (promedio de costos)") },
            ]}
          />
          <Select
            label={t("Modo del promedio")}
            value={config.modo}
            onChange={(e) => guardar(config.activa, e.target.value)}
            disabled={!esGerente || saving || !config.activa}
            className="w-64"
            options={[
              { value: "simple", label: t("Simple: media de todos los costos") },
              { value: "ponderado", label: t("Ponderado: pesa por cantidad comprada") },
            ]}
          />
        </div>

        {esGerente && (
          <Button
            variant="secondary"
            icon={RefreshCcw}
            onClick={recalcular}
            isLoading={recalculando}
            disabled={recalculando || !config.activa}
          >
            {t("Recalcular costos desde el historial")}
          </Button>
        )}

        <p className="text-xs text-surface-500">
          {config.activa
            ? t("Las ventas nuevas usarán el costo promedio en sus cálculos de ganancia.")
            : t("Las ventas usan el último costo registrado (comportamiento actual).")}
        </p>

        {!esGerente && (
          <p className="text-xs text-surface-500 flex items-center gap-1">
            <Lock size={12} /> {t("Solo el gerente puede modificar esta opción")}
          </p>
        )}
      </div>
    </SectionCard>
  );
}
