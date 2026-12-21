import { AlertCircle } from "lucide-react";
import { Input } from "../../components/ui";
import { useLang } from "../../i18n";
import { a2, fmt2 } from "../../utils/numbers";
import {
  METODOS_ELECTRONICOS,
  etiquetaMetodo,
  monedaBase,
  monedaDeMetodo,
  tasaDeMetodo,
  comisionPct,
} from "../../utils/pagos";

// Subformulario compartido por el POS y el cobro de crédito: método de pago
// electrónico, referencia, equivalente en moneda extranjera y comisión.
// No decide montos: el padre le pasa lo que se va a transferir.
export default function MetodoPagoElectronico({
  metodo,
  onMetodo,
  referencia,
  onReferencia,
  monto,
  configPagos = {},
  configMoneda = {},
  limite = null,
}) {
  const { t } = useLang();
  const base = monedaBase(configMoneda);
  const moneda = monedaDeMetodo(metodo, base);
  const tasa = tasaDeMetodo(metodo, configMoneda);
  const montoNum = Number(monto) || 0;
  const requiereTasa = montoNum > 0.005 && moneda !== base;
  const tasaFaltante = requiereTasa && !(tasa > 0);
  const equivalente = tasa > 0 ? a2(montoNum / tasa) : 0;
  const pct = comisionPct(configPagos, metodo);
  const comision = a2((montoNum * pct) / 100);
  const referenciaRequerida = metodo !== "transferencia" && montoNum > 0.005;

  return (
    <div className="space-y-3">
      <div>
        <label className="mb-1.5 block text-xs text-surface-400">{t("Método de pago")}</label>
        <div className="grid grid-cols-2 gap-2">
          {METODOS_ELECTRONICOS.map((m) => (
            <button
              key={m}
              type="button"
              onClick={() => {
                onMetodo(m);
                onReferencia("");
              }}
              className={`min-h-11 rounded-xl border px-3 py-2 text-sm font-medium transition-colors ${
                metodo === m
                  ? "border-primary-500 bg-primary-500/15 text-primary-300"
                  : "border-surface-700 bg-surface-900/60 text-surface-300 active:bg-surface-700"
              }`}
            >
              {t(etiquetaMetodo(m))}
            </button>
          ))}
        </div>
      </div>

      {limite != null && (
        <p className="text-[11px] text-surface-500">
          {t("Máx. transferencia: {limite} MN", { limite })}
        </p>
      )}

      {montoNum > 0.005 && (
        <div className="space-y-2">
          {requiereTasa && tasa > 0 && (
            <div className="rounded-xl border border-primary-500/30 bg-primary-500/10 px-3 py-2">
              <p className="text-sm text-surface-100">
                {t("Equivale a:")}{" "}
                <span className="font-mono font-bold text-primary-300">
                  ${fmt2(equivalente)} {moneda}
                </span>
              </p>
              <p className="mt-0.5 text-[11px] text-surface-400">
                {t("Tasa: 1 {moneda} = ${tasa} {base}", {
                  moneda,
                  tasa: fmt2(tasa),
                  base,
                })}
              </p>
            </div>
          )}
          {comision > 0 && (
            <p className="text-xs text-warning-400">
              {t("Comisión estimada ({pct}%): ${monto}", {
                pct: fmt2(pct),
                monto: fmt2(comision),
              })}
            </p>
          )}
          {tasaFaltante && (
            <p className="flex items-center gap-1 text-xs text-danger-400">
              <AlertCircle size={12} />{" "}
              {t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda })}
            </p>
          )}
          <Input
            label={
              referenciaRequerida
                ? t("Referencia de pago (obligatoria)")
                : t("Referencia de pago (opcional)")
            }
            value={referencia}
            onChange={(e) => onReferencia(e.target.value)}
            placeholder={t("Ej: folio de la transferencia")}
            maxLength={120}
          />
        </div>
      )}
    </div>
  );
}
