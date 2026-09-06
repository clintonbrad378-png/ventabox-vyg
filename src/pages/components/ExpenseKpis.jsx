import { DollarSign, TrendingUp, TrendingDown, Minus, Wallet, Percent } from "lucide-react";
import { useLang } from "../../i18n";
import { KpiCard } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

export default function ExpenseKpis({
  gananciaBruta = 0,
  gastosNegocio = 0,
  mermasIncluidas = 0,
  gananciaNeta = 0,
  margenNetoPct = 0,
  totalVentas = 0,
}) {
  const { t } = useLang();

  const kpis = [
    {
      key: "totalVentas",
      label: t("Total Ventas"),
      value: totalVentas,
      icon: DollarSign,
      variant: "info",
      format: "currency",
    },
    {
      key: "gananciaBruta",
      label: t("Ganancia Bruta"),
      value: gananciaBruta,
      icon: TrendingUp,
      variant: "success",
      format: "currency",
    },
    {
      key: "gastosNegocio",
      label: t("Gastos Negocio"),
      value: gastosNegocio,
      icon: Wallet,
      variant: "warning",
      format: "currency",
    },
    {
      key: "mermasIncluidas",
      label: t("Mermas Incluidas"),
      value: mermasIncluidas,
      icon: Minus,
      variant: "danger",
      format: "currency",
    },
    {
      key: "gananciaNeta",
      label: t("Ganancia Neta"),
      value: gananciaNeta,
      icon: gananciaNeta >= 0 ? TrendingUp : TrendingDown,
      variant: gananciaNeta >= 0 ? "success" : "danger",
      format: "currency",
    },
    {
      key: "margenNetoPct",
      label: t("Margen Neto %"),
      value: margenNetoPct,
      icon: Percent,
      variant: margenNetoPct >= 0 ? "success" : "danger",
      format: "percent",
    },
  ];

  return (
    <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 gap-5">
      {kpis.map((kpi) => (
        <KpiCard
          key={kpi.key}
          icon={kpi.icon}
          label={kpi.label}
          value={kpi.value}
          variant={kpi.variant}
          format={kpi.format}
          size="lg"
        />
      ))}
    </div>
  );
}