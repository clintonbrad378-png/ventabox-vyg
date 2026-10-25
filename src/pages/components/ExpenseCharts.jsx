import { useMemo } from "react";
import {
  LineChart, Line, AreaChart, Area, BarChart, Bar, PieChart, Pie, Cell,
  XAxis, YAxis, CartesianGrid, Tooltip, Legend, ResponsiveContainer,
  ComposedChart
} from "recharts";
import { TrendingUp, PieChart as PieChartIcon, BarChart3, Scale } from "lucide-react";
import { useLang } from "../../i18n";
import { SectionCard } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

const COLORS = {
  gananciaBruta: "#22c55e",
  gastos: "#f59e0b",
  mermas: "#ef4444",
  gananciaNeta: "#3b82f6",
};

const COLORS_CAT = [
  "#22c55e", "#3b82f6", "#f59e0b", "#ef4444", "#8b5cf6", "#ec4899", "#06b6d4", "#84cc16"
];

function formatTooltip(value, name) {
  const labels = {
    gananciaBruta: "Ganancia Bruta",
    gastos: "Gastos",
    mermas: "Mermas",
    gananciaNeta: "Ganancia Neta",
  };
  return [`$${fmt2(value)}`, labels[name] || name];
}

export default function ExpenseCharts({
  monthlyEvolution = [],
  expensesByCategory = [],
  expensesByTipo = [],
  netProfitData = null,
  previousNetProfit = null,
}) {
  const { t } = useLang();

  const chartData = useMemo(() => monthlyEvolution.map(m => ({
    mes: m.mes,
    gananciaBruta: m.ganancia_bruta,
    gastos: m.gastos,
    mermas: m.mermas,
    gananciaNeta: m.ganancia_neta,
  })), [monthlyEvolution]);

  const categoryData = useMemo(() => expensesByCategory.map((c, i) => ({
    categoria: t(c.categoria),
    total: c.total,
    color: COLORS_CAT[i % COLORS_CAT.length],
  })), [expensesByCategory, t]);

  const tipoData = useMemo(() => expensesByTipo.map((t_, i) => ({
    tipo: t(t_.tipo === "recurring" ? "Recurrente" : "Puntual"),
    total: t_.total,
    color: COLORS_CAT[i % COLORS_CAT.length],
  })), [expensesByTipo, t]);

  // Comparativo con el período inmediatamente anterior, calculado en el
  // backend con datos reales (nunca estimado a partir del período actual).
  const comparativoData = useMemo(() => {
    if (!netProfitData) return [];
    const prev = previousNetProfit || {};
    return [
      {
        periodo: t("Actual"),
        gananciaBruta: netProfitData.ganancia_bruta,
        gastos: netProfitData.gastos_negocio,
        mermas: netProfitData.mermas_incluidas,
        gananciaNeta: netProfitData.ganancia_neta,
      },
      {
        periodo: t("Anterior"),
        gananciaBruta: prev.ganancia_bruta || 0,
        gastos: prev.gastos_negocio || 0,
        mermas: prev.mermas_incluidas || 0,
        gananciaNeta: prev.ganancia_neta || 0,
      },
    ];
  }, [netProfitData, previousNetProfit, t]);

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
      <div className="space-y-6">
        <SectionCard title={t("Evolución Mensual")} icon={TrendingUp}>
          <div className="text-center py-12 h-64">
            <p className="text-surface-500">{t("Sin datos para mostrar")}</p>
          </div>
        </SectionCard>
      </div>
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
                formatter={(value) => t(value)}
              />
              <Area
                type="monotone"
                dataKey="gananciaBruta"
                name="gananciaBruta"
                stroke={COLORS.gananciaBruta}
                fill={COLORS.gananciaBruta}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Area
                type="monotone"
                dataKey="gastos"
                name="gastos"
                stroke={COLORS.gastos}
                fill={COLORS.gastos}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Area
                type="monotone"
                dataKey="mermas"
                name="mermas"
                stroke={COLORS.mermas}
                fill={COLORS.mermas}
                fillOpacity={0.1}
                strokeWidth={2}
              />
              <Line
                type="monotone"
                dataKey="gananciaNeta"
                name="gananciaNeta"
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
                  formatter={(value) => t(value)}
                />
              </PieChart>
            </ResponsiveContainer>
          </div>
        </SectionCard>

        <SectionCard title={t("Gastos por Tipo")} icon={BarChart3}>
          <div className="h-72">
            <ResponsiveContainer width="100%" height="100%">
              <BarChart data={tipoData} layout="vertical">
                <CartesianGrid strokeDasharray="3 3" stroke="#374151" vertical={false} />
                <XAxis type="number" tick={{ fill: "#9ca3af", fontSize: 11 }} tickFormatter={(value) => `$${fmt2(value)}`} />
                <YAxis type="category" dataKey="tipo" tick={{ fill: "#9ca3af", fontSize: 11 }} width={100} />
                <Tooltip content={<CustomTooltip />} />
                <Bar dataKey="total" name="total" radius={[0, 4, 4, 0]}>
                  {tipoData.map((entry, index) => (
                    <Cell key={`cell-${index}`} fill={entry.color} />
                  ))}
                </Bar>
              </BarChart>
            </ResponsiveContainer>
          </div>
        </SectionCard>
      </div>

      <SectionCard title={t("Comparativo Período Actual vs Anterior")} icon={Scale}>
        <div className="h-64">
          {comparativoData.length > 0 && (
            <ResponsiveContainer width="100%" height="100%">
              <BarChart
                data={comparativoData}
                layout="vertical"
              >
                <CartesianGrid strokeDasharray="3 3" stroke="#374151" vertical={false} />
                <XAxis type="number" tick={{ fill: "#9ca3af", fontSize: 11 }} tickFormatter={(value) => `$${fmt2(value)}`} />
                <YAxis type="category" dataKey="periodo" tick={{ fill: "#9ca3af", fontSize: 11 }} width={80} />
                <Tooltip content={<CustomTooltip />} />
                <Legend wrapperStyle={{ paddingTop: 10 }} />
                <Bar dataKey="gananciaBruta" name="gananciaBruta" stackId="a" fill={COLORS.gananciaBruta} radius={[0, 4, 4, 0]} />
                <Bar dataKey="gastos" name="gastos" stackId="a" fill={COLORS.gastos} radius={[0, 4, 4, 0]} />
                <Bar dataKey="mermas" name="mermas" stackId="a" fill={COLORS.mermas} radius={[0, 4, 4, 0]} />
              </BarChart>
            </ResponsiveContainer>
          )}
        </div>
      </SectionCard>
    </div>
  );
}