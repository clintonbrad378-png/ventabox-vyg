import { useMemo } from "react";
import {
  Line, Area, Bar, Pie, Cell,
  XAxis, YAxis, CartesianGrid, Tooltip, Legend, ResponsiveContainer,
  ComposedChart, PieChart, BarChart,
} from "recharts";
import { TrendingUp, PieChart as PieChartIcon, BarChart3 } from "lucide-react";
import { useLang } from "../../i18n";
import { SectionCard } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

const COLORS = {
  gananciaBruta: "#22c55e",
  operativos: "#f59e0b",
  mermas: "#ef4444",
  gananciaNeta: "#3b82f6",
};

const COLORS_CAT = [
  "#22c55e", "#3b82f6", "#f59e0b", "#ef4444", "#8b5cf6", "#ec4899", "#06b6d4", "#84cc16",
];

export default function NegocioCharts({
  monthlyEvolution = [],
  expensesByCategory = [],
  totales = null,
}) {
  const { t } = useLang();

  const chartData = useMemo(() => monthlyEvolution.map((m) => ({
    mes: m.mes,
    gananciaBruta: m.ganancia_bruta,
    operativos: m.gastos_operativos,
    mermas: m.mermas,
    gananciaNeta: m.ganancia_neta,
  })), [monthlyEvolution]);

  const categoryData = useMemo(() => expensesByCategory.map((c, i) => ({
    categoria: t(c.categoria),
    total: c.total,
    color: COLORS_CAT[i % COLORS_CAT.length],
  })), [expensesByCategory, t]);

  const CustomTooltip = ({ active, payload, label }) => {
    if (active && payload && payload.length) {
      return (
        <div className="bg-surface-900 border border-surface-700 rounded-lg p-3 shadow-lg">
          <p className="font-medium text-surface-50 mb-2">{label}</p>
          {payload.map((entry, index) => (
            <p key={index} className="flex items-center gap-2 text-sm" style={{ color: entry.color }}>
              <span className="w-2 h-2 rounded-full" style={{ backgroundColor: entry.color }} />
              <span className="text-surface-300">{entry.name}: </span>
              <span className="font-mono font-semibold text-primary-500">${fmt2(entry.value)}</span>
            </p>
          ))}
        </div>
      );
    }
    return null;
  };

  if (chartData.length === 0 && categoryData.length === 0) {
    return (
      <SectionCard title={t("Gráficos del Negocio")} icon={TrendingUp}>
        <div className="text-center py-12">
          <p className="text-surface-500">{t("Sin datos para mostrar")}</p>
        </div>
      </SectionCard>
    );
  }

  return (
    <div className="space-y-6">
      <SectionCard title={t("Evolución Mensual (Últimos 12 meses)")} icon={TrendingUp}>
        <div className="h-80">
          <ResponsiveContainer width="100%" height="100%">
            <ComposedChart data={chartData}>
              <CartesianGrid strokeDasharray="3 3" stroke="#374151" />
              <XAxis
                dataKey="mes"
                tick={{ fill: "#9ca3af", fontSize: 11 }}
                axisLine={{ stroke: "#374151" }}
                tickLine={{ stroke: "#374151" }}
              />
              <YAxis
                tick={{ fill: "#9ca3af", fontSize: 11 }}
                axisLine={{ stroke: "#374151" }}
                tickLine={{ stroke: "#374151" }}
                tickFormatter={(value) => `$${fmt2(value)}`}
              />
              <Tooltip content={<CustomTooltip />} />
              <Legend
                wrapperStyle={{ paddingTop: 20 }}
                formatter={(value) => value}
              />
              <Area
                type="monotone"
                dataKey="gananciaBruta"
                name={t("Ganancia Bruta")}
                stroke={COLORS.gananciaBruta}
                fill={COLORS.gananciaBruta}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Area
                type="monotone"
                dataKey="operativos"
                name={t("Operativos")}
                stroke={COLORS.operativos}
                fill={COLORS.operativos}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Area
                type="monotone"
                dataKey="mermas"
                name={t("Mermas")}
                stroke={COLORS.mermas}
                fill={COLORS.mermas}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Line
                type="monotone"
                dataKey="gananciaNeta"
                name={t("Ganancia Neta")}
                stroke={COLORS.gananciaNeta}
                strokeWidth={3}
                dot={false}
                activeDot={{ r: 6 }}
              />
            </ComposedChart>
          </ResponsiveContainer>
        </div>
      </SectionCard>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <SectionCard title={t("Gastos por Categoría")} icon={PieChartIcon}>
          <div className="h-72">
            {categoryData.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-8">{t("Sin datos para mostrar")}</p>
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <PieChart>
                  <Pie
                    data={categoryData}
                    cx="50%"
                    cy="50%"
                    innerRadius={60}
                    outerRadius={100}
                    paddingAngle={2}
                    dataKey="total"
                    nameKey="categoria"
                    label={({ categoria, percent }) => `${categoria} ${(percent * 100).toFixed(0)}%`}
                    labelLine={false}
                    stroke="#0d1117"
                    strokeWidth={2}
                  >
                    {categoryData.map((entry, index) => (
                      <Cell key={`cell-${index}`} fill={entry.color} />
                    ))}
                  </Pie>
                  <Tooltip
                    content={<CustomTooltip />}
                    formatter={(value) => [`$${fmt2(value)}`, t("Total")]}
                  />
                  <Legend
                    layout="vertical"
                    align="right"
                    verticalAlign="middle"
                    wrapperStyle={{ paddingRight: 20 }}
                    formatter={(value) => value}
                  />
                </PieChart>
              </ResponsiveContainer>
            )}
          </div>
        </SectionCard>

        <SectionCard title={t("Operativos vs Mermas")} icon={BarChart3}>
          <div className="h-72">
            {totales ? (
              <ResponsiveContainer width="100%" height="100%">
                <BarChart
                  data={[
                    { tipo: t("Operativos"), total: totales.operativos },
                    { tipo: t("Mermas"), total: totales.mermas },
                  ]}
                  layout="vertical"
                >
                  <CartesianGrid strokeDasharray="3 3" stroke="#374151" vertical={false} />
                  <XAxis type="number" tick={{ fill: "#9ca3af", fontSize: 11 }} tickFormatter={(value) => `$${fmt2(value)}`} />
                  <YAxis type="category" dataKey="tipo" tick={{ fill: "#9ca3af", fontSize: 11 }} width={100} />
                  <Tooltip content={<CustomTooltip />} />
                  <Bar dataKey="total" name="total" radius={[0, 4, 4, 0]}>
                    <Cell fill={COLORS.operativos} />
                    <Cell fill={COLORS.mermas} />
                  </Bar>
                </BarChart>
              </ResponsiveContainer>
            ) : (
              <p className="text-center text-surface-500 text-sm py-8">{t("Sin datos para mostrar")}</p>
            )}
          </div>
        </SectionCard>
      </div>
    </div>
  );
}
