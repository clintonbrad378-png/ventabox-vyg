import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { KeyRound, Upload, AlertCircle, CheckCircle2, Fingerprint, Copy, QrCode } from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";

function ActivacionLicencia({ onActivada, errorInicial }) {
  const [fingerprint, setFingerprint] = useState("");
  const [cargando, setCargando] = useState(true);
  const [activando, setActivando] = useState(false);
  const [error, setError] = useState(errorInicial || null);

  useEffect(() => {
    invoke("obtener_fingerprint")
      .then((fp) => setFingerprint(fp))
      .catch((e) => setError("No se pudo obtener el identificador del equipo: " + e))
      .finally(() => setCargando(false));
  }, []);

  const handleSeleccionarLicencia = async () => {
    setActivando(true);
    setError(null);

    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "Licencia", extensions: ["lic"] }],
      });

      if (!selected) {
        setActivando(false);
        return;
      }

      const resultado = await invoke("activar_licencia", { ruta: selected });

      if (resultado.activa) {
        onActivada();
      } else {
        setError(resultado.error || "Error desconocido al activar la licencia");
      }
    } catch (e) {
      setError("Error al seleccionar archivo: " + e);
    }

    setActivando(false);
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
          <h1 className="text-2xl font-bold text-surface-50">VentaBox Inventario</h1>
          <p className="text-surface-400 mt-1">Activa tu licencia para continuar</p>
        </div>

        <div className="bg-surface-900 rounded-xl p-6 space-y-6 border border-surface-700/50">
          <div className="flex items-start gap-3 p-3 bg-surface-800/50 rounded-lg">
            <Fingerprint className="w-5 h-5 text-surface-400 mt-0.5 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-medium text-surface-300">Identificador del equipo</p>
              <p className="text-xs font-mono text-surface-500 break-all mt-1 select-all">
                {fingerprint || "No disponible"}
              </p>
              <p className="text-xs text-surface-500 mt-2">
                Envía este identificador al desarrollador para generar tu licencia.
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
                Escanea este código QR desde tu celular para copiar el identificador
              </p>
              <button
                onClick={() => {
                  navigator.clipboard.writeText(fingerprint).then(() => {
                    const btn = document.getElementById("copy-fp-btn");
                    if (btn) {
                      btn.textContent = "Copiado!";
                      setTimeout(() => { btn.textContent = "Copiar identificador"; }, 2000);
                    }
                  }).catch(() => {});
                }}
                id="copy-fp-btn"
                className="flex items-center gap-2 px-4 py-2 bg-surface-800 hover:bg-surface-700 text-surface-300 hover:text-surface-100 text-sm font-medium rounded-lg transition-colors border border-surface-600"
              >
                <Copy className="w-4 h-4" />
                Copiar identificador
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
                Validando licencia...
              </>
            ) : (
              <>
                <Upload className="w-4 h-4" />
                Seleccionar archivo de licencia
              </>
            )}
          </button>
        </div>

        <p className="text-center text-xs text-surface-600 mt-6">
          &copy; {new Date().getFullYear()} VentaBox. Todos los derechos reservados.
        </p>
      </div>
    </div>
  );
}

export default ActivacionLicencia;
