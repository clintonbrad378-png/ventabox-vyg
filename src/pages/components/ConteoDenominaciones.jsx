// Grilla para contar billetes/monedas por denominación.
// El estado del conteo vive en la pantalla que la usa (MiCaja), para que la
// misma cuenta alimente la sección "Contabilidad de billetes" y el cierre.
import { fmt2 } from "../../utils/numbers";

// Etiqueta de la pieza: enteros como antes ($ 1000) y centavos con dos
// decimales ($ 0.50, $ 0.05), aunque la cantidad contada siga siendo entera.
function etiquetaDenominacion(d) {
  return Number.isInteger(d) ? String(d) : fmt2(d);
}

export default function ConteoDenominaciones({ denominaciones, conteo, onChange }) {
  return (
    <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
      {denominaciones.map((d) => (
        <label key={d} className="flex items-center gap-2 text-xs text-surface-400">
          <span className="font-mono w-14 shrink-0 text-right">$ {etiquetaDenominacion(d)}</span>
          <input
            type="number"
            min="0"
            step="1"
            inputMode="numeric"
            value={conteo[d] ?? ""}
            onChange={(e) => {
              // Solo enteros no negativos: el total en MiCaja usa parseInt.
              const valor = e.target.value;
              onChange(d, valor === "" ? "" : String(Math.max(0, parseInt(valor, 10) || 0)));
            }}
            className="w-full bg-surface-800 border border-surface-600 rounded-lg px-2 py-1 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
          />
        </label>
      ))}
    </div>
  );
}
