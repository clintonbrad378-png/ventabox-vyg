import { useEffect, useRef, useState } from "react";
import { Copy, Fingerprint } from "lucide-react";
import { useLang } from "../../i18n";

// Huella del equipo en texto monoespaciado con botón de copiar. Si el
// portapapeles no está disponible (WebView sin permiso o contexto no seguro),
// se selecciona el texto para que el usuario lo copie a mano.
export default function LicenciaHuella({ huella }) {
  const { t } = useLang();
  const [copiado, setCopiado] = useState(false);
  const timerRef = useRef(null);
  const textoRef = useRef(null);

  useEffect(() => () => {
    if (timerRef.current) clearTimeout(timerRef.current);
  }, []);

  function seleccionarTexto() {
    const el = textoRef.current;
    if (!el) return;
    const rango = document.createRange();
    rango.selectNodeContents(el);
    const seleccion = window.getSelection();
    if (!seleccion) return;
    seleccion.removeAllRanges();
    seleccion.addRange(rango);
  }

  async function copiar() {
    if (!huella) return;
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(huella);
        setCopiado(true);
        if (timerRef.current) clearTimeout(timerRef.current);
        timerRef.current = setTimeout(() => setCopiado(false), 2000);
        return;
      }
    } catch {
      // Sin permiso de portapapeles: se cae a la selección de texto.
    }
    seleccionarTexto();
  }

  return (
    <div className="flex items-start gap-3 rounded-xl border border-surface-700 bg-surface-900/60 p-3">
      <Fingerprint size={18} className="mt-0.5 shrink-0 text-surface-500" />
      <div className="min-w-0 flex-1">
        <p className="text-xs font-medium text-surface-300">{t("Identificador del equipo")}</p>
        <p
          ref={textoRef}
          className="mt-1 select-all break-all font-mono text-[11px] leading-snug text-surface-400"
        >
          {huella || t("No disponible")}
        </p>
        <button
          type="button"
          onClick={copiar}
          disabled={!huella}
          className="mt-2 inline-flex items-center gap-1.5 rounded-lg border border-surface-700 bg-surface-800 px-3 py-1.5 text-xs font-medium text-surface-300 transition-colors active:bg-surface-700 disabled:opacity-50"
        >
          <Copy size={13} />
          {copiado ? t("Copiado!") : t("Copiar identificador")}
        </button>
      </div>
    </div>
  );
}
