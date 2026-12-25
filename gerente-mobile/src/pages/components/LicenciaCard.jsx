import { useRef, useState } from "react";
import { AlertCircle, KeyRound, RefreshCw, ShieldCheck } from "lucide-react";
import { Badge, Button, SectionCard } from "../../components/ui";
import { useToast } from "../../hooks/useToast";
import { useLang } from "../../i18n";
import { useLicencia } from "../../hooks/useLicencia";
import LicenciaHuella from "./LicenciaHuella";

// Tarjeta «Licencia» de Ajustes: estado actual del dispositivo, huella y
// cambio/renovación del archivo .lic. La licencia se emite con VentaBox
// Licencias a partir de la huella de este equipo.
export default function LicenciaCard() {
  const { t } = useLang();
  const { success } = useToast();
  const lic = useLicencia();
  const [seleccionando, setSeleccionando] = useState(false);
  // Guarda síncrona: el estado no se aplica hasta el siguiente render.
  const seleccionandoRef = useRef(false);

  const estado = lic.estado;
  const activa = !!estado?.activa;
  const esDemo = !!estado?.es_demo;
  const etiquetaEstado = activa ? (esDemo ? t("Prueba") : t("Activa")) : t("Sin licencia");
  const varianteEstado = activa ? (esDemo ? "warning" : "success") : "danger";

  async function renovar() {
    if (seleccionandoRef.current) return;
    seleccionandoRef.current = true;
    setSeleccionando(true);
    try {
      const ruta = await lic.seleccionarArchivo();
      if (!ruta) return;
      const resultado = await lic.activar(ruta);
      if (resultado?.activa) {
        success(t("Licencia actualizada: vence el {fecha}.", { fecha: resultado.expira || "—" }));
      }
    } finally {
      seleccionandoRef.current = false;
      setSeleccionando(false);
    }
  }

  return (
    <SectionCard
      title={t("Licencia")}
      icon={KeyRound}
      action={
        <div className="flex items-center gap-2">
          <Badge variant={varianteEstado} size="sm">{etiquetaEstado}</Badge>
          <button
            type="button"
            onClick={() => {
              lic.cargarEstado();
              lic.cargarFingerprint();
            }}
            disabled={lic.cargando}
            aria-label={t("Actualizar")}
            className="rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700 disabled:opacity-50"
          >
            <RefreshCw size={16} className={lic.cargando ? "animate-spin" : ""} />
          </button>
        </div>
      }
    >
      <div className="space-y-3">
        {lic.cargando && !estado ? (
          <div className="flex items-center gap-2 text-sm text-surface-400">
            <span className="h-4 w-4 animate-spin rounded-full border-b-2 border-primary-500" />
            {t("Cargando estado de la licencia...")}
          </div>
        ) : (
          <>
            {estado ? (
              <dl className="grid grid-cols-2 gap-2 text-xs">
                <div className="min-w-0 rounded-lg bg-surface-800/60 p-2.5">
                  <dt className="text-surface-500">{t("Cliente")}</dt>
                  <dd className="mt-0.5 truncate font-medium text-surface-200">{estado.cliente || "—"}</dd>
                </div>
                <div className="rounded-lg bg-surface-800/60 p-2.5">
                  <dt className="text-surface-500">{t("Vence")}</dt>
                  <dd className="mt-0.5 font-medium text-surface-200">{estado.expira || "—"}</dd>
                </div>
                {activa && (
                  <div className="col-span-2 flex items-center justify-between rounded-lg bg-surface-800/60 p-2.5">
                    <dt className="text-surface-500">{t("Días restantes")}</dt>
                    <dd className="font-semibold text-surface-100">{estado.dias_restantes ?? "—"}</dd>
                  </div>
                )}
              </dl>
            ) : (
              <p className="text-sm text-surface-400">
                {t("No se pudo leer el estado de la licencia.")}
              </p>
            )}
          </>
        )}

        <LicenciaHuella huella={lic.fingerprint} />

        {lic.error && (
          <div className="flex items-start gap-2 rounded-xl border border-danger-500/20 bg-danger-500/10 p-3">
            <AlertCircle size={16} className="mt-0.5 shrink-0 text-danger-500" />
            <p className="min-w-0 break-words text-xs text-danger-400">{lic.error}</p>
          </div>
        )}

        <Button
          variant="primary"
          size="sm"
          icon={ShieldCheck}
          onClick={renovar}
          disabled={seleccionando || lic.activando}
          isLoading={lic.activando}
          className="w-full justify-center"
        >
          {activa ? t("Cambiar / renovar licencia") : t("Cargar licencia")}
        </Button>

        <p className="text-xs text-surface-500">
          {t("La licencia se emite con VentaBox Licencias.")}
        </p>
      </div>
    </SectionCard>
  );
}
