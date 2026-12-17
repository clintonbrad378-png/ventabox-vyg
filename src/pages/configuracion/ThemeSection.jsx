import { useState } from "react";
import { Check, Palette, RotateCcw, SlidersHorizontal } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard } from "../../components/ui";
import {
  TEMAS_PRESET,
  TEMA_DEFECTO,
  obtenerTemaGuardado,
  guardarTema,
  normalizarTema,
  obtenerPaletasTema,
  esPresetActivo,
} from "../../utils/theme";

function MiniaturaTema({ tema }) {
  const { primaria, superficies } = obtenerPaletasTema(tema);
  return (
    <div
      className="rounded-lg border p-2 space-y-1.5"
      style={{ backgroundColor: superficies[950], borderColor: superficies[700] }}
    >
      <div className="flex items-center gap-1.5">
        <span
          className="w-4 h-4 rounded-md shrink-0"
          style={{ backgroundColor: primaria[600] }}
        />
        <span
          className="h-1.5 rounded-full flex-1"
          style={{ backgroundColor: superficies[50], opacity: 0.85 }}
        />
      </div>
      <div className="flex gap-1.5">
        <span
          className="h-5 rounded flex-1"
          style={{ backgroundColor: superficies[800] }}
        />
        <span
          className="h-5 w-5 rounded"
          style={{ backgroundColor: superficies[700] }}
        />
      </div>
    </div>
  );
}

export default function ThemeSection() {
  const { t } = useLang();
  const { success } = useToast();
  const [tema, setTema] = useState(() => obtenerTemaGuardado());

  const elegirPreset = (preset) => {
    const nuevo = guardarTema({
      preset: preset.id,
      primario: preset.primario,
      fondo: preset.fondo,
      claro: preset.claro,
    });
    setTema(nuevo);
    success(t("Tema aplicado"));
  };

  const cambiarColor = (campo, valor) => {
    const nuevo = guardarTema({
      preset: "custom",
      primario: campo === "primario" ? valor : tema.primario,
      fondo: campo === "fondo" ? valor : tema.fondo,
    });
    setTema(nuevo);
  };

  const restablecer = () => {
    const nuevo = guardarTema(TEMA_DEFECTO);
    setTema(nuevo);
    success(t("Tema restablecido"));
  };

  const temaNormalizado = normalizarTema(tema);
  const esPersonalizado = temaNormalizado.preset === "custom";

  return (
    <div className="space-y-4">
      <SectionCard title={t("Temas predefinidos")} icon={Palette}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Elige un tema predefinido o personaliza los colores de la interfaz. Se aplica al instante y se recuerda en este equipo.")}
          </p>
          <div className="grid grid-cols-2 sm:grid-cols-3 gap-3">
            {TEMAS_PRESET.map((preset) => {
              const activo = esPresetActivo(temaNormalizado, preset);
              return (
                <button
                  key={preset.id}
                  type="button"
                  onClick={() => elegirPreset(preset)}
                  aria-pressed={activo}
                  className={`relative rounded-xl border p-2.5 text-left transition-all ${
                    activo
                      ? "border-primary-500 ring-2 ring-primary-500/25 bg-primary-500/10"
                      : "border-surface-700 bg-surface-900/50 hover:border-surface-500"
                  }`}
                >
                  <MiniaturaTema
                    tema={{
                      preset: preset.id,
                      primario: preset.primario,
                      fondo: preset.fondo,
                      claro: preset.claro,
                    }}
                  />
                  <span className="mt-2 flex items-center justify-between gap-1">
                    <span className="text-xs font-medium text-surface-200 truncate">
                      {t(preset.nombre)}
                    </span>
                    {activo && <Check size={14} className="text-primary-500 shrink-0" />}
                  </span>
                </button>
              );
            })}
          </div>
        </div>
      </SectionCard>

      <SectionCard title={t("Colores personalizados")} icon={SlidersHorizontal}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Ajusta el color principal y el fondo. Los demás tonos se calculan automáticamente.")}
          </p>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            <div>
              <label
                htmlFor="tema-color-principal"
                className="block text-xs font-medium text-surface-300 mb-1.5"
              >
                {t("Color principal")}
              </label>
              <div className="flex items-center gap-3">
                <input
                  id="tema-color-principal"
                  type="color"
                  value={temaNormalizado.primario}
                  onChange={(e) => cambiarColor("primario", e.target.value)}
                  className="h-11 w-14 rounded-xl border border-surface-600 bg-surface-900 p-1 cursor-pointer"
                />
                <span className="font-mono text-xs text-surface-300 uppercase">
                  {temaNormalizado.primario}
                </span>
              </div>
            </div>
            <div>
              <label
                htmlFor="tema-color-fondo"
                className="block text-xs font-medium text-surface-300 mb-1.5"
              >
                {t("Color de fondo")}
              </label>
              <div className="flex items-center gap-3">
                <input
                  id="tema-color-fondo"
                  type="color"
                  value={temaNormalizado.fondo}
                  onChange={(e) => cambiarColor("fondo", e.target.value)}
                  className="h-11 w-14 rounded-xl border border-surface-600 bg-surface-900 p-1 cursor-pointer"
                />
                <span className="font-mono text-xs text-surface-300 uppercase">
                  {temaNormalizado.fondo}
                </span>
              </div>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-3">
            <Button variant="outline" size="sm" icon={RotateCcw} onClick={restablecer}>
              {t("Restablecer tema")}
            </Button>
            <span className="text-xs text-surface-500">
              {temaNormalizado.claro
                ? t("Se está usando un tema claro")
                : esPersonalizado
                ? t("Tema personalizado activo")
                : t("Tema predefinido activo")}
            </span>
          </div>
        </div>
      </SectionCard>
    </div>
  );
}
