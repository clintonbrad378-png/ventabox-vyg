import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { KeyRound, RefreshCw, FlaskConical } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard, Badge } from "../../components/ui";

function diasTexto(dias, t) {
  if (dias === null || dias === undefined) return "—";
  if (dias === 0) return t("Vence hoy");
  if (dias === 1) return t("1 día");
  return t("{n} días", { n: dias });
}

export default function LicenseSection() {
  const { t } = useLang();
  const { success, error } = useToast();
  const [estado, setEstado] = useState(null);
  const [cargando, setCargando] = useState(true);
  const [renovando, setRenovando] = useState(false);
  const [generandoDemo, setGenerandoDemo] = useState(false);

  const cargar = useCallback(async () => {
    try {
      setEstado(await invoke("obtener_estado_licencia"));
    } catch (e) {
      error(String(e));
    } finally {
      setCargando(false);
    }
  }, [error]);

  useEffect(() => {
    cargar();
  }, [cargar]);

  const handleRenovar = async () => {
    setRenovando(true);
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: t("Licencia"), extensions: ["lic"] }],
      });
      if (!selected) return;

      const resultado = await invoke("activar_licencia", { ruta: selected });
      if (resultado.activa) {
        success(t("Licencia renovada. Vence el {fecha}.", { fecha: resultado.expira }));
        setEstado(resultado);
      } else {
        error(resultado.error || t("Error desconocido al activar la licencia"));
      }
    } catch (e) {
      error(t("Error al seleccionar archivo: {err}", { err: String(e) }));
    } finally {
      setRenovando(false);
    }
  };

  const handleDemo = async () => {
    setGenerandoDemo(true);
    try {
      const resultado = await invoke("generar_licencia_demo");
      if (resultado.activa) {
        success(t("Prueba activada por 7 días. Vence el {fecha}.", { fecha: resultado.expira }));
        setEstado(resultado);
      } else {
        error(resultado.error || t("Error desconocido al generar la prueba"));
      }
    } catch (e) {
      error(t("Error al generar la prueba: {err}", { err: String(e) }));
    } finally {
      setGenerandoDemo(false);
    }
  };

  const activa = !!estado?.activa;
  const esDemo = !!estado?.es_demo;
  const mostrarDemo = !cargando && !!estado?.demo_disponible && !(activa && !esDemo);

  return (
    <SectionCard
      title={t("Licencia")}
      icon={KeyRound}
      action={
        activa ? (
          <Badge variant={esDemo ? "warning" : "success"}>
            {esDemo ? t("Prueba") : t("Activa")}
          </Badge>
        ) : (
          <Badge variant="danger">{t("Sin licencia")}</Badge>
        )
      }
    >
      {cargando || !estado ? (
        <div className="flex items-center gap-2 text-sm text-surface-400">
          <div className="animate-spin rounded-full h-4 w-4 border-b-2 border-primary-500" />
          {t("Cargando estado de la licencia...")}
        </div>
      ) : (
        <div className="space-y-4">
          {activa && (
            <div className="flex items-end gap-2">
              <span className="text-4xl font-bold text-surface-50">
                {estado.dias_restantes ?? "—"}
              </span>
              <span className="text-sm text-surface-400 pb-1.5">
                {diasTexto(estado.dias_restantes, t)} {t("restantes")}
              </span>
            </div>
          )}

          <dl className="grid grid-cols-2 gap-3 text-sm">
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Cliente")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5 truncate">
                {estado.cliente ?? "—"}
              </dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Tipo")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">
                {esDemo ? t("Prueba 7 días") : t("Completa")}
              </dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Emitida")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">{estado.emitida ?? "—"}</dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Vence")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">{estado.expira ?? "—"}</dd>
            </div>
          </dl>

          {estado.error && !activa && (
            <p className="text-xs text-danger-400">{estado.error}</p>
          )}

          <div className="flex flex-wrap gap-3">
            <Button
              icon={RefreshCw}
              variant="primary"
              onClick={handleRenovar}
              isLoading={renovando}
            >
              {activa ? t("Renovar licencia") : t("Cargar licencia")}
            </Button>
            {mostrarDemo && (
              <Button
                icon={FlaskConical}
                variant="secondary"
                onClick={handleDemo}
                isLoading={generandoDemo}
              >
                {t("Activar prueba 7 días")}
              </Button>
            )}
          </div>

          <p className="text-xs text-surface-500">
            {mostrarDemo
              ? t("La prueba es automática, dura 7 días y solo puede usarse una vez por equipo. Para renovar, carga el archivo .lic que te envíe el desarrollador: reemplaza la vigencia anterior.")
              : t("Para renovar, carga el archivo .lic que te envíe el desarrollador: reemplaza la vigencia anterior.")}
          </p>
        </div>
      )}
    </SectionCard>
  );
}
