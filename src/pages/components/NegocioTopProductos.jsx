import { useMemo } from "react";
import { Star, TrendingUp, Award } from "lucide-react";
import { useLang } from "../../i18n";
import { SectionCard, Badge } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

// Estrella = mayor ingreso; tops por cantidad vendida y por ganancia.
export default function NegocioTopProductos({ items = [] }) {
  const { t } = useLang();

  const estrella = useMemo(() => {
    if (!items.length) return null;
    return [...items].sort((a, b) => b.total - a.total)[0];
  }, [items]);

  const topVendidos = useMemo(
    () => [...items].sort((a, b) => b.cantidad - a.cantidad).slice(0, 5),
    [items]
  );

  const topGanancia = useMemo(
    () => [...items].sort((a, b) => b.ganancia - a.ganancia).slice(0, 5),
    [items]
  );

  if (!items.length) {
    return (
      <SectionCard title={t("Top Productos")} icon={Award}>
        <p className="text-center text-surface-500 text-sm py-8">{t("Sin ventas en el período")}</p>
      </SectionCard>
    );
  }

  const fila = (p, i, metric) => (
    <div key={p.product_id} className="flex items-center gap-3 rounded-xl border border-surface-700/60 bg-surface-900/40 px-3 py-2.5">
      <span className={`w-7 h-7 rounded-lg flex items-center justify-center text-xs font-bold shrink-0 ${i === 0 ? "bg-warning-500/20 text-warning-400" : "bg-surface-800 text-surface-400"}`}>
        {i + 1}
      </span>
      <div className="flex-1 min-w-0">
        <p className="text-sm font-medium text-surface-100 truncate">{p.nombre}</p>
        <p className="text-xs text-surface-500">{t("{cant} {unidad} vendidos", { cant: fmt2(p.cantidad), unidad: p.unidad_medida })}</p>
      </div>
      <div className="text-right shrink-0">
        <p className="font-mono font-semibold text-sm text-primary-400">${fmt2(metric === "ganancia" ? p.ganancia : p.total)}</p>
        <p className="text-[11px] text-surface-500">{metric === "ganancia" ? t("ganancia") : t("ingreso")}</p>
      </div>
    </div>
  );

  return (
    <div className="space-y-6">
      {estrella && (
        <div className="rounded-2xl border border-warning-500/30 bg-warning-500/5 p-5 flex items-center gap-4">
          <div className="w-12 h-12 rounded-2xl bg-warning-500/15 flex items-center justify-center shrink-0">
            <Star size={24} className="text-warning-500" />
          </div>
          <div className="min-w-0 flex-1">
            <p className="text-xs uppercase tracking-wider text-surface-500 font-semibold flex items-center gap-2">
              {t("Producto Estrella")} <Badge variant="warning" size="sm">{t("Mayor ingreso")}</Badge>
            </p>
            <p className="text-xl font-bold text-surface-50 truncate">{estrella.nombre}</p>
            <p className="text-sm text-surface-400">
              {t("{cant} {unidad} • {ingreso} ingreso • {gan} ganancia", {
                cant: fmt2(estrella.cantidad),
                unidad: estrella.unidad_medida,
                ingreso: `$${fmt2(estrella.total)}`,
                gan: `$${fmt2(estrella.ganancia)}`,
              })}
            </p>
          </div>
        </div>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <SectionCard title={t("Top 5 Más Vendidos")} icon={Award}>
          <div className="space-y-2">
            {topVendidos.map((p, i) => fila(p, i, "total"))}
          </div>
        </SectionCard>
        <SectionCard title={t("Top 5 Mayor Ganancia")} icon={TrendingUp}>
          <div className="space-y-2">
            {topGanancia.map((p, i) => fila(p, i, "ganancia"))}
          </div>
        </SectionCard>
      </div>
    </div>
  );
}
