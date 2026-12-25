import { useRef, useState } from "react";
import {
  AlertCircle,
  FileCheck2,
  FlaskConical,
  KeyRound,
  RefreshCw,
  Upload,
} from "lucide-react";
import { Badge, Button, ConfirmDialog } from "../components/ui";
import { useLang } from "../i18n";
import { useLicencia } from "../hooks/useLicencia";
import LicenciaHuella from "./components/LicenciaHuella";

// Nombre del archivo elegido, solo para mostrarlo. En Android el selector
// devuelve un URI content:// sin un nombre legible: en ese caso se muestra un
// texto genérico. Esta cadena NUNCA se usa para activar: la ruta original se
// pasa tal cual a activar_licencia.
function nombreArchivo(ruta) {
  if (!ruta || ruta.startsWith("content://")) return "";
  const sinQuery = ruta.split("?")[0];
  const partes = sinQuery.split("/");
  const ultimo = partes[partes.length - 1] || sinQuery;
  try {
    return decodeURIComponent(ultimo);
  } catch {
    return ultimo;
  }
}

// Pantalla de activación del mini app: se muestra cuando el equipo no tiene
// una licencia válida. Mobile-first, con la huella del equipo y activación por
// archivo .lic (o demo de 7 días si está disponible).
export default function ActivacionLicencia({ onActivada, errorInicial }) {
  const { t } = useLang();
  const lic = useLicencia();
  const [confirmarDemo, setConfirmarDemo] = useState(false);
  const [ocultarErrorInicial, setOcultarErrorInicial] = useState(false);
  // Guarda síncrona contra doble toque: el estado de React se aplica después
  // del handler y dos toques rápidos podrían lanzar dos activaciones.
  const activandoRef = useRef(false);
  const demoRef = useRef(false);

  const estado = lic.estado;
  const activa = !!estado?.activa;
  const esDemo = !!estado?.es_demo;

  const etiquetaEstado = activa ? (esDemo ? t("Prueba") : t("Activa")) : t("Sin licencia");
  const varianteEstado = activa ? (esDemo ? "warning" : "success") : "danger";
  const mensajeError = lic.error || (ocultarErrorInicial ? null : errorInicial);
  const nombreElegido = nombreArchivo(lic.rutaSeleccionada);

  async function reintentar() {
    setOcultarErrorInicial(true);
    await Promise.all([lic.cargarEstado(), lic.cargarFingerprint()]);
  }

  async function activarLicencia() {
    if (activandoRef.current) return;
    activandoRef.current = true;
    try {
      const resultado = await lic.activar();
      // Solo se abre el gate con una licencia realmente activa; si falla,
      // useLicencia deja el error visible en esta misma pantalla.
      if (resultado?.activa) await onActivada?.();
    } finally {
      activandoRef.current = false;
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center bg-surface-950 pt-safe pb-safe">
      <div className="w-full max-w-md space-y-4 p-4 py-6">
        <header className="text-center">
          <div className="mx-auto mb-3 inline-flex h-14 w-14 items-center justify-center rounded-2xl bg-primary-500/10">
            <KeyRound className="h-7 w-7 text-primary-500" />
          </div>
          <h1 className="text-xl font-bold tracking-tight text-surface-50">{t("VentaBox Gerente")}</h1>
          <p className="mt-1 text-sm text-surface-400">{t("Activa tu licencia para continuar")}</p>
        </header>

        <div className="space-y-4 rounded-2xl border border-surface-700 bg-surface-900 p-4">
          {/* Estado de la licencia del equipo */}
          <section className="space-y-2">
            <div className="flex items-center justify-between gap-2">
              <p className="text-sm font-semibold text-surface-100">{t("Estado de la licencia")}</p>
              {lic.cargando && !estado ? (
                <span className="inline-flex items-center gap-1.5 text-xs text-surface-500">
                  <span className="h-3 w-3 animate-spin rounded-full border-b-2 border-primary-500" />
                  {t("Cargando...")}
                </span>
              ) : (
                <Badge variant={varianteEstado} size="sm">{etiquetaEstado}</Badge>
              )}
            </div>

            {estado && (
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
                    <dd className="font-semibold text-surface-100">
                      {estado.dias_restantes ?? "—"}
                    </dd>
                  </div>
                )}
              </dl>
            )}
          </section>

          <LicenciaHuella huella={lic.fingerprint} />

          <p className="-mt-2 text-xs text-surface-500">
            {t("Envía este identificador al desarrollador para generar tu licencia.")}
          </p>

          {mensajeError && (
            <div className="flex items-start gap-2 rounded-xl border border-danger-500/20 bg-danger-500/10 p-3">
              <AlertCircle size={16} className="mt-0.5 shrink-0 text-danger-500" />
              <div className="min-w-0 flex-1">
                <p className="break-words text-xs text-danger-400">{mensajeError}</p>
                <button
                  type="button"
                  onClick={reintentar}
                  className="mt-1.5 inline-flex items-center gap-1 text-xs font-medium text-surface-300 underline underline-offset-2 active:text-surface-100"
                >
                  <RefreshCw size={12} />
                  {t("Reintentar")}
                </button>
              </div>
            </div>
          )}

          {/* Activación por archivo .lic */}
          <div className="space-y-2">
            <Button
              variant="secondary"
              icon={Upload}
              fullWidth
              onClick={lic.seleccionarArchivo}
              disabled={lic.activando}
            >
              {t("Seleccionar archivo .lic")}
            </Button>
            <p className="truncate text-center text-xs text-surface-500">
              {!lic.rutaSeleccionada
                ? t("Ningún archivo seleccionado")
                : nombreElegido
                  ? t("Archivo seleccionado: {nombre}", { nombre: nombreElegido })
                  : t("Archivo seleccionado")}
            </p>
            <Button
              variant="primary"
              icon={FileCheck2}
              fullWidth
              onClick={activarLicencia}
              disabled={!lic.rutaSeleccionada}
              isLoading={lic.activando}
            >
              {t("Activar licencia")}
            </Button>
          </div>

          {/* Demo de 7 días: solo si el backend la tiene disponible */}
          {estado?.demo_disponible && (
            <>
              <div className="flex items-center gap-3 text-surface-600">
                <div className="h-px flex-1 bg-surface-800" />
                <span className="text-xs">{t("o")}</span>
                <div className="h-px flex-1 bg-surface-800" />
              </div>
              <div className="space-y-2">
                <Button
                  variant="outline"
                  icon={FlaskConical}
                  fullWidth
                  onClick={() => setConfirmarDemo(true)}
                  disabled={lic.activando || lic.generandoDemo}
                >
                  {t("Generar licencia demo")}
                </Button>
                <p className="text-center text-xs text-surface-500">
                  {t("La prueba genera una licencia de 7 días atada a este equipo y solo puede usarse una vez.")}
                </p>
              </div>
            </>
          )}
        </div>

        <p className="text-center text-xs text-surface-600">
          &copy; {new Date().getFullYear()} VentaBox. {t("Todos los derechos reservados.")}
        </p>
      </div>

      <ConfirmDialog
        isOpen={confirmarDemo}
        onClose={() => setConfirmarDemo(false)}
        onConfirm={async () => {
          if (demoRef.current) return;
          demoRef.current = true;
          try {
            const resultado = await lic.generarDemo();
            setConfirmarDemo(false);
            if (resultado?.activa) await onActivada?.();
          } finally {
            demoRef.current = false;
          }
        }}
        title={t("Generar licencia demo")}
        message={t("La prueba genera una licencia de 7 días atada a este equipo y solo puede usarse una vez.")}
        confirmText={t("Generar licencia demo")}
        variant="info"
        icon={FlaskConical}
        isLoading={lic.generandoDemo}
      />
    </div>
  );
}
