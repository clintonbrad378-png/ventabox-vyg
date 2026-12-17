import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { KeyRound, Upload, AlertCircle, CheckCircle2, Fingerprint, Copy, QrCode, FlaskConical } from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";
import { useLang } from "../i18n";
import { registrarErrorApp } from "../utils/errorLog";

function ActivacionLicencia({ onActivada, errorInicial }) {
  const { t } = useLang();
  const [fingerprint, setFingerprint] = useState("");
  const [cargando, setCargando] = useState(true);
  const [activando, setActivando] = useState(false);
  const [generandoDemo, setGenerandoDemo] = useState(false);
  const [error, setError] = useState(errorInicial || null);

  // El motivo del rechazo puede llegar después del montaje (poll horario
  // de App mientras estamos en esta pantalla): hay que reflejarlo.
  useEffect(() => {
    if (errorInicial) setError(errorInicial);
  }, [errorInicial]);

  useEffect(() => {
    invoke("obtener_fingerprint")
      .then((fp) => setFingerprint(fp))
      .catch((e) => {
        registrarErrorApp("activacion", String(e));
        setError(t("No se pudo obtener el identificador del equipo: {err}", { err: String(e) }));
      })
      .finally(() => setCargando(false));
  }, [t]);

  const handleSeleccionarLicencia = async () => {
    setActivando(true);
    setError(null);

    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: t("Licencia"), extensions: ["lic"] }],
      });

      if (!selected) {
        setActivando(false);
        return;
      }

      const resultado = await invoke("activar_licencia", { ruta: selected });

      if (resultado.activa) {
        onActivada();
      } else {
        setError(resultado.error || t("Error desconocido al activar la licencia"));
      }
    } catch (e) {
      registrarErrorApp("activacion", String(e));
      setError(t("Error al seleccionar archivo: {err}", { err: String(e) }));
    }

    setActivando(false);
  };

  const handleGenerarDemo = async () => {
    setGenerandoDemo(true);
    setError(null);

    try {
      const resultado = await invoke("generar_licencia_demo");

      if (resultado.activa) {
        onActivada();
      } else {
        setError(resultado.error || t("Error desconocido al generar la prueba"));
      }
    } catch (e) {
      registrarErrorApp("activacion/demo", String(e));
      setError(t("Error al generar la prueba: {err}", { err: String(e) }));
    }

    setGenerandoDemo(false);
  };

  if (cargando) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  return (
    <div className="flex items-center justify-center min-h-screen bg-surface-950 p-4">
      <div className="w-full max-w-md">
        <div className="text-center mb-8">
          <div className="inline-flex items-center justify-center w-16 h-16 rounded-2xl bg-primary-500/10 mb-4">
            <KeyRound className="w-8 h-8 text-primary-500" />
          </div>
          <h1 className="text-2xl font-bold text-surface-50">{t("VentaBox Inventario")}</h1>
          <p className="text-surface-400 mt-1">{t("Activa tu licencia para continuar")}</p>
        </div>

        <div className="bg-surface-900 rounded-xl p-6 space-y-6 border border-surface-700/50">
          <div className="flex items-start gap-3 p-3 bg-surface-800/50 rounded-lg">
            <Fingerprint className="w-5 h-5 text-surface-400 mt-0.5 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-medium text-surface-300">{t("Identificador del equipo")}</p>
              <p className="text-xs font-mono text-surface-500 break-all mt-1 select-all">
                {fingerprint || t("No disponible")}
              </p>
              <p className="text-xs text-surface-500 mt-2">
                {t("Envía este identificador al desarrollador para generar tu licencia.")}
              </p>
            </div>
          </div>

          {fingerprint && (
            <div className="flex flex-col items-center gap-3 p-4 bg-surface-800/30 rounded-lg border border-surface-700/50">
              <QrCode className="w-5 h-5 text-surface-400" />
              <div className="bg-white p-2 rounded-lg">
                <QRCodeCanvas value={fingerprint} size={160} level="M" />
              </div>
              <p className="text-xs text-surface-500 text-center">
                {t("Escanea este código QR desde tu celular para copiar el identificador")}
              </p>
              <button
                onClick={() => {
                  navigator.clipboard.writeText(fingerprint).then(() => {
                    const btn = document.getElementById("copy-fp-btn");
                    if (btn) {
                      btn.textContent = t("Copiado!");
                      setTimeout(() => { btn.textContent = t("Copiar identificador"); }, 2000);
                    }
                  }).catch(() => {});
                }}
                id="copy-fp-btn"
                className="flex items-center gap-2 px-4 py-2 bg-surface-800 hover:bg-surface-700 text-surface-300 hover:text-surface-100 text-sm font-medium rounded-lg transition-colors border border-surface-600"
              >
                <Copy className="w-4 h-4" />
                {t("Copiar identificador")}
              </button>
            </div>
          )}

          {error && (
            <div className="flex items-start gap-3 p-3 bg-danger-500/10 border border-danger-500/20 rounded-lg">
              <AlertCircle className="w-5 h-5 text-danger-500 mt-0.5 shrink-0" />
              <p className="text-sm text-danger-400">{error}</p>
            </div>
          )}

          <button
            onClick={handleSeleccionarLicencia}
            disabled={activando}
            className="w-full flex items-center justify-center gap-2 px-4 py-3 bg-primary-600 hover:bg-primary-500 disabled:opacity-50 disabled:cursor-not-allowed text-white font-medium rounded-lg transition-colors"
          >
            {activando ? (
              <>
                <div className="animate-spin rounded-full h-4 w-4 border-b-2 border-white" />
                {t("Validando licencia...")}
              </>
            ) : (
              <>
                <Upload className="w-4 h-4" />
                {t("Seleccionar archivo de licencia")}
              </>
            )}
          </button>

          <div className="flex items-center gap-3 text-surface-600">
            <div className="flex-1 h-px bg-surface-700/60" />
            <span className="text-xs">{t("o")}</span>
            <div className="flex-1 h-px bg-surface-700/60" />
          </div>

          <button
            onClick={handleGenerarDemo}
            disabled={activando || generandoDemo}
            className="w-full flex items-center justify-center gap-2 px-4 py-3 bg-surface-800 hover:bg-surface-700 disabled:opacity-50 disabled:cursor-not-allowed text-surface-100 font-medium rounded-lg transition-colors border border-surface-600"
          >
            {generandoDemo ? (
              <>
                <div className="animate-spin rounded-full h-4 w-4 border-b-2 border-surface-100" />
                {t("Generando prueba...")}
              </>
            ) : (
              <>
                <FlaskConical className="w-4 h-4" />
                {t("Probar 7 días gratis")}
              </>
            )}
          </button>
          <p className="text-xs text-surface-500 text-center -mt-3">
            {t("Prueba automática de 7 días en este equipo, una sola vez. Sin archivo de licencia.")}
          </p>
        </div>

        <p className="text-center text-xs text-surface-600 mt-6">
          &copy; {new Date().getFullYear()} VentaBox. {t("Todos los derechos reservados.")}
        </p>
      </div>
    </div>
  );
}

export default ActivacionLicencia;
