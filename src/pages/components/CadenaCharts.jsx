import { useMemo } from "react";
import {
  Line, Area, Bar, Pie, Cell,
  XAxis, YAxis, CartesianGrid, Tooltip, Legend, ResponsiveContainer,
  ComposedChart, PieChart, BarChart,
} from "recharts";
import { TrendingUp, PieChart as PieChartIcon, BarChart3, Wallet } from "lucide-react";
import { useLang } from "../../i18n";
import { SectionCard } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

const COLORS = {
  ventas: "#22c55e",
  gastos: "#ef4444",
  flujo: "#3b82f6",
  ganancia: "#22c55e",
  neta: "#8b5cf6",
  efectivo: "#22c55e",
  transferencia: "#3b82f6",
};

const COLORS_CAT = [
  "#22c55e", "#3b82f6", "#f59e0b", "#ef4444", "#8b5cf6", "#ec4899", "#06b6d4", "#84cc16",
];

const COLORS_NEG = [
  "#22c55e", "#3b82f6", "#f59e0b", "#8b5cf6", "#ec4899", "#06b6d4", "#84cc16", "#ef4444",
];

// Rellena los días sin datos con ceros para que la evolución sea continua.
export function rellenarDias(desde, hasta, evolucion) {
  const map = new Map((evolucion || []).map((d) => [d.fecha, d]));
  const out = [];
  const ini = new Date(`${desde}T00:00:00`);
  const fin = new Date(`${hasta}T00:00:00`);
  for (let d = new Date(ini); d <= fin; d.setDate(d.getDate() + 1)) {
    const f = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    const e = map.get(f) || {};
    const ventas = e.ventas || 0;
    const gastos = e.gastos || 0;
    out.push({
      fecha: f.slice(5),
      ventas,
      gastos,
      ganancia: e.ganancia || 0,
      efectivo: e.efectivo || 0,
      transferencia: e.transferencia || 0,
      flujo: ventas - gastos,
    });
  }
  let acc = 0;
  for (const p of out) {
    acc += p.flujo;
    p.flujoAcumulado = acc;
  }
  return out;
}

export default function CadenaCharts({ analitica = null, desde = "", hasta = "" }) {
  const { t } = useLang();

  const evolucion = useMemo(
    () => rellenarDias(desde, hasta, analitica?.evolucion),
    [desde, hasta, analitica]
  );

  const ranking = useMemo(() => (analitica?.ventas_por_negocio || []).map((n, i) => ({
    nombre: n.nombre,
    ventas: n.total_ventas,
    gananciaNeta: n.ganancia_neta,
    color: COLORS_NEG[i % COLORS_NEG.length],
  })), [analitica]);

  const categorias = useMemo(() => (analitica?.gastos_por_categoria || []).map((c, i) => ({
    categoria: t(c.categoria),
    total: c.total,
    color: COLORS_CAT[i % COLORS_CAT.length],
  })), [analitica, t]);

  const pagos = useMemo(() => {
    const tot = analitica?.totales;
    if (!tot) return [];
    return [
      { tipo: t("Efectivo"), total: tot.efectivo, color: COLORS.efectivo },
      { tipo: t("Transferencia"), total: tot.transferencia, color: COLORS.transferencia },
    ].filter((p) => p.total > 0);
  }, [analitica, t]);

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

  const hayDatos = evolucion.some((d) => d.ventas > 0 || d.gastos > 0)
    || ranking.length > 0 || categorias.length > 0;

  if (!hayDatos) {
    return (
      <SectionCard title={t("Gráficos de la Cadena")} icon={TrendingUp}>
        <div className="text-center py-12">
          <p className="text-surface-500">{t("Sin datos para mostrar")}</p>
        </div>
      </SectionCard>
    );
  }

  return (
    <div className="space-y-6">
      <SectionCard title={t("Flujo de Caja (Ingresos vs Egresos)")} icon={TrendingUp}>
        <div className="h-80">
          <ResponsiveContainer width="100%" height="100%">
            <ComposedChart data={evolucion}>
              <CartesianGrid strokeDasharray="3 3" stroke="#374151" />
              <XAxis
                dataKey="fecha"
                tick={{ fill: "#9ca3af", fontSize: 11 }}
                axisLine={{ stroke: "#374151" }}
                tickLine={{ stroke: "#374151" }}
                minTickGap={30}
              />
              <YAxis
                tick={{ fill: "#9ca3af", fontSize: 11 }}
                axisLine={{ stroke: "#374151" }}
                tickLine={{ stroke: "#374151" }}
                tickFormatter={(value) => `$${fmt2(value)}`}
              />
              <Tooltip content={<CustomTooltip />} />
              <Legend wrapperStyle={{ paddingTop: 20 }} formatter={(value) => value} />
              <Bar dataKey="ventas" name={t("Ventas")} fill={COLORS.ventas} radius={[4, 4, 0, 0]} />
              <Bar dataKey="gastos" name={t("Gastos")} fill={COLORS.gastos} radius={[4, 4, 0, 0]} />
              <Line
                type="monotone"
                dataKey="flujoAcumulado"
                name={t("Flujo acumulado")}
                stroke={COLORS.flujo}
                strokeWidth={3}
                dot={false}
                activeDot={{ r: 6 }}
              />
            </ComposedChart>
          </ResponsiveContainer>
        </div>
      </SectionCard>

      <SectionCard title={t("Ventas y Ganancia por Negocio")} icon={BarChart3}>
        <div className="h-80">
          <ResponsiveContainer width="100%" height="100%">
            <BarChart data={ranking} layout="vertical" margin={{ left: 10, right: 20 }}>
              <CartesianGrid strokeDasharray="3 3" stroke="#374151" vertical={false} />
              <XAxis type="number" tick={{ fill: "#9ca3af", fontSize: 11 }} tickFormatter={(value) => `$${fmt2(value)}`} />
              <YAxis type="category" dataKey="nombre" tick={{ fill: "#9ca3af", fontSize: 11 }} width={110} />
              <Tooltip content={<CustomTooltip />} />
              <Legend wrapperStyle={{ paddingTop: 10 }} formatter={(value) => value} />
              <Bar dataKey="ventas" name={t("Ventas")} radius={[0, 4, 4, 0]}>
                {ranking.map((entry, index) => (
                  <Cell key={`cell-${index}`} fill={entry.color} />
                ))}
              </Bar>
              <Bar dataKey="gananciaNeta" name={t("Ganancia Neta")} fill={COLORS.neta} radius={[0, 4, 4, 0]} />
            </BarChart>
          </ResponsiveContainer>
        </div>
      </SectionCard>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <SectionCard title={t("Efectivo vs Transferencia")} icon={Wallet}>
          <div className="h-72">
            {pagos.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-8">{t("Sin datos para mostrar")}</p>
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <PieChart>
                  <Pie
                    data={pagos}
                    cx="50%"
                    cy="50%"
                    innerRadius={60}
                    outerRadius={100}
                    paddingAngle={2}
                    dataKey="total"
                    nameKey="tipo"
                    label={({ tipo, percent }) => `${tipo} ${(percent * 100).toFixed(0)}%`}
                    labelLine={false}
                    stroke="#0d1117"
                    strokeWidth={2}
                  >
                    {pagos.map((entry, index) => (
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

        <SectionCard title={t("Gastos por Categoría (Global)")} icon={PieChartIcon}>
          <div className="h-72">
            {categorias.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-8">{t("Sin datos para mostrar")}</p>
            ) : (
              <ResponsiveContainer width="100%" height="100%">
                <PieChart>
                  <Pie
                    data={categorias}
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
                    {categorias.map((entry, index) => (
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
      </div>

    </div>
  );
}
