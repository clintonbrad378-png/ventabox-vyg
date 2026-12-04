import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Calendar, Sun, CalendarDays, CalendarRange, RefreshCw, Filter, BarChart3, ClipboardList } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useKeyboardShortcuts } from "@hooks/useKeyboardShortcuts";
import { useLang } from "../i18n";
import { Button, SectionCard, Select, Badge, Input, PageHeader, EmptyState } from "../components/ui";
import { fmt2 } from "../utils/numbers";
import { fechaLocal, primerDiaMesLocal, anioInicioLocal, rangoAnterior } from "../utils/date";
import ExpenseForm from "./components/ExpenseForm";
import ExpenseTable from "./components/ExpenseTable";
import ExpenseKpis from "./components/ExpenseKpis";
import ExpenseCharts from "./components/ExpenseCharts";
import RecurringExpenses from "./components/RecurringExpenses";

const PERIODOS = [
  { key: "day", label: "Hoy", icon: Sun },
  { key: "week", label: "Esta Semana", icon: CalendarDays },
  { key: "month", label: "Este Mes", icon: Calendar },
  { key: "year", label: "Este Año", icon: CalendarRange },
  { key: "custom", label: "Personalizado", icon: Calendar },
];

export default function Gastos() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [activeTab, setActiveTab] = useState("resumen");
  const [periodo, setPeriodo] = useState("month");
  const [fechaDesde, setFechaDesde] = useState("");
  const [fechaHasta, setFechaHasta] = useState("");
  const [expenses, setExpenses] = useState([]);
  const [mermas, setMermas] = useState([]);
  const [loading, setLoading] = useState(true);
  const [netProfit, setNetProfit] = useState(null);
  const [netProfitPrev, setNetProfitPrev] = useState(null);
  const [monthlyEvolution, setMonthlyEvolution] = useState([]);
  const [expensesByCategory, setExpensesByCategory] = useState([]);
  const [expensesByTipo, setExpensesByTipo] = useState([]);
  const [resumenSalarios, setResumenSalarios] = useState(null);
  const [soloSalarios, setSoloSalarios] = useState(false);
  const [showForm, setShowForm] = useState(false);
  const [editingExpense, setEditingExpense] = useState(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const cargarToken = useRef(0);

  const hoy = fechaLocal();
  const inicioMes = primerDiaMesLocal();

  useEffect(() => {
    if (!fechaDesde) setFechaDesde(inicioMes);
    if (!fechaHasta) setFechaHasta(hoy);
  }, []);

  const obtenerFechasPeriodo = useCallback((p) => {
    const now = new Date();
    switch (p) {
      case "day":
        return { desde: hoy, hasta: hoy };
      case "week": {
        const day = now.getDay();
        const diff = now.getDate() - day + (day === 0 ? -6 : 1);
        const lunes = new Date(now.setDate(diff));
        return { desde: fechaLocal(lunes), hasta: hoy };
      }
      case "month":
        return { desde: inicioMes, hasta: hoy };
      case "year":
        return { desde: anioInicioLocal(now), hasta: hoy };
      default:
        return { desde: fechaDesde, hasta: fechaHasta };
    }
  }, [fechaDesde, fechaHasta, hoy, inicioMes]);

  const cargarDatos = useCallback(async (p = periodo, customDesde = fechaDesde, customHasta = fechaHasta) => {
    const token = ++cargarToken.current;
    setLoading(true);
    try {
      const { desde, hasta } = p === "custom" ? { desde: customDesde, hasta: customHasta } : obtenerFechasPeriodo(p);
      if (!desde || !hasta) {
        if (token === cargarToken.current) setLoading(false);
        return;
      }
      const anterior = rangoAnterior(desde, hasta);

      const [expensesData, mermasData, profitData, profitPrevData, evolutionData] = await Promise.all([
        invoke("listar_gastos", { filters: { desde, hasta }, page: 1, pageSize: 1000 }),
        invoke("listar_mermas", { page: 1, pageSize: 1000 }),
        invoke("obtener_ganancia_neta_periodo", { desde, hasta, incluirMermas: true }),
        invoke("obtener_ganancia_neta_periodo", { desde: anterior.desde, hasta: anterior.hasta, incluirMermas: true }),
        invoke("obtener_evolucion_mensual", { meses: 12 }),
      ]);

      if (token !== cargarToken.current) return;

      setExpenses(expensesData.items || []);
      setMermas(mermasData.items || []);
      setNetProfit(profitData);
      setNetProfitPrev(profitPrevData);
      setMonthlyEvolution(evolutionData || []);
      setExpensesByCategory(profitData ? [] : []);
    } catch (err) {
      if (token === cargarToken.current) error(String(err));
    } finally {
      if (token === cargarToken.current) setLoading(false);
    }
  }, [periodo, fechaDesde, fechaHasta, obtenerFechasPeriodo, error]);

  const cargarResumenGastos = useCallback(async (p = periodo, customDesde = fechaDesde, customHasta = fechaHasta) => {
    const { desde, hasta } = p === "custom" ? { desde: customDesde, hasta: customHasta } : obtenerFechasPeriodo(p);
    if (!desde || !hasta) return;
    try {
      const [summary, salarios] = await Promise.all([
        invoke("obtener_resumen_gastos", { desde, hasta }),
        invoke("resumen_salarios", { desde, hasta, negocioId: null }).catch(() => null),
      ]);
      setExpensesByCategory(summary.total_por_categoria || []);
      setExpensesByTipo(summary.total_por_tipo || []);
      setResumenSalarios(salarios);
    } catch (err) {
      console.error("Error cargando resumen gastos:", err);
    }
  }, [periodo, fechaDesde, fechaHasta, obtenerFechasPeriodo]);

  useEffect(() => {
    cargarDatos();
    cargarResumenGastos();
  }, [cargarDatos, cargarResumenGastos]);

  useKeyboardShortcuts({
    "ctrl+g": () => { setActiveTab("resumen"); setShowForm(true); },
    "f5": () => { cargarDatos(); cargarResumenGastos(); },
    "ctrl+f": () => {},
  });

  const handleCreateExpense = useCallback(async (input) => {
    await invoke("crear_gasto", { input });
    success(t("Gasto creado correctamente"));
    setRefreshKey(k => k + 1);
    cargarDatos();
    cargarResumenGastos();
  }, [success, t, cargarDatos, cargarResumenGastos]);

  const handleEditExpense = useCallback(async (input) => {
    await invoke("editar_gasto", { id: editingExpense.id, input });
    success(t("Gasto actualizado correctamente"));
    setRefreshKey(k => k + 1);
    cargarDatos();
    cargarResumenGastos();
  }, [editingExpense, success, t, cargarDatos, cargarResumenGastos]);

  const handleDeleteExpense = useCallback(async (id) => {
    await invoke("eliminar_gasto", { id });
    success(t("Gasto eliminado"));
    setRefreshKey(k => k + 1);
    cargarDatos();
    cargarResumenGastos();
  }, [success, cargarDatos, cargarResumenGastos]);

  const handleToggleInclude = useCallback(async (id, valor) => {
    await invoke("toggle_incluir_en_calculo_gasto", { id, valor });
    setRefreshKey(k => k + 1);
    cargarDatos();
    cargarResumenGastos();
  }, [cargarDatos, cargarResumenGastos]);

  const handleToggleMermaInclude = useCallback(async (id, valor) => {
    await invoke("toggle_incluir_en_calculo_merma", { id, valor });
    setRefreshKey(k => k + 1);
    cargarDatos();
    cargarResumenGastos();
  }, [cargarDatos, cargarResumenGastos]);

  const tabs = [
    { key: "resumen", label: "Resumen", icon: "📊" },
    { key: "detalle", label: "Detalle", icon: "📋" },
    { key: "recurrentes", label: "Recurrentes", icon: "🔄" },
  ];

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <span className="text-2xl">💸</span>
            {t("Gastos del Negocio")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Controla tus gastos operativos y calcula la ganancia neta real")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={RefreshCw} onClick={() => { cargarDatos(); cargarResumenGastos(); }} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => { setEditingExpense(null); setShowForm(true); }}>
            {t("Nuevo Gasto")}
          </Button>
        </div>
      </div>

      <div className="flex gap-2 overflow-x-auto pb-2 shrink-0">
        {PERIODOS.map((p) => (
          <Button
            key={p.key}
            variant={periodo === p.key ? "primary" : "ghost"}
            size="sm"
            onClick={() => setPeriodo(p.key)}
            disabled={loading}
            className="whitespace-nowrap"
          >
            <p.icon size={16} strokeWidth={1.5} />
            {t(p.label)}
          </Button>
        ))}
        {periodo === "custom" && (
          <>
            <div className="flex items-center gap-2 px-2 text-surface-400 text-sm">
              {t("Desde:")}
            </div>
            <Input
              type="date"
              value={fechaDesde}
              onChange={(e) => setFechaDesde(e.target.value)}
              max={hoy}
              className="w-40"
            />
            <Input
              type="date"
              value={fechaHasta}
              onChange={(e) => setFechaHasta(e.target.value)}
              max={hoy}
              className="w-40"
            />
            <Button variant="outline" size="sm" onClick={() => { cargarDatos(); cargarResumenGastos(); }} disabled={loading || !fechaDesde || !fechaHasta}>
              {t("Aplicar")}
            </Button>
          </>
        )}
      </div>

      <div className="flex gap-2 overflow-x-auto pb-2 shrink-0 border-b border-surface-700">
        {tabs.map((tab) => (
          <Button
            key={tab.key}
            variant={activeTab === tab.key ? "primary" : "ghost"}
            size="sm"
            onClick={() => setActiveTab(tab.key)}
            className="whitespace-nowrap"
          >
            <span className="text-lg">{tab.icon}</span> {t(tab.label)}
          </Button>
        ))}
      </div>

      <div className="flex-1 overflow-y-auto min-h-0">
        {activeTab === "resumen" && (
          <div className="space-y-8">
            {netProfit && (
              <div className="space-y-3">
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
                  <div className="rounded-2xl border border-surface-700 bg-surface-800/40 p-4">
                    <p className="text-sm text-surface-400">{t("Entró por ventas")}</p>
                    <p className="text-2xl font-bold font-mono text-surface-50 mt-1">${fmt2(netProfit.total_ventas || 0)}</p>
                  </div>
                  <div className="rounded-2xl border border-warning-500/20 bg-warning-500/5 p-4">
                    <p className="text-sm text-surface-400">{t("Gastos del negocio")}</p>
                    <p className="text-2xl font-bold font-mono text-warning-400 mt-1">${fmt2(netProfit.gastos_negocio || 0)}</p>
                  </div>
                  <div className={`rounded-2xl border p-4 ${(netProfit.ganancia_neta || 0) >= 0 ? "border-success-500/20 bg-success-500/5" : "border-danger-500/20 bg-danger-500/5"}`}>
                    <p className="text-sm text-surface-400">{t("Te quedó (ganancia neta)")}</p>
                    <p className={`text-2xl font-bold font-mono mt-1 ${(netProfit.ganancia_neta || 0) >= 0 ? "text-success-400" : "text-danger-400"}`}>${fmt2(netProfit.ganancia_neta || 0)}</p>
                  </div>
                </div>
                <details className="rounded-xl border border-surface-700 bg-surface-900/30">
                  <summary className="cursor-pointer px-4 py-3 text-sm text-surface-300">{t("Ver más números")}</summary>
                  <div className="p-4 pt-0">
                    <ExpenseKpis
                      gananciaBruta={netProfit.ganancia_bruta}
                      gastosNegocio={netProfit.gastos_negocio}
                      mermasIncluidas={netProfit.mermas_incluidas}
                      gananciaNeta={netProfit.ganancia_neta}
                      margenNetoPct={netProfit.margen_neto_pct}
                      totalVentas={netProfit.total_ventas}
                    />
                  </div>
                </details>
              </div>
            )}

            {resumenSalarios && resumenSalarios.total > 0 && (
              <SectionCard
                title={t("Salarios del periodo")}
                icon="💰"
                action={
                  <Badge variant="warning" size="sm">
                    ${fmt2(resumenSalarios.total)} · {t("{n} empleado(s)", { n: resumenSalarios.num_empleados })}
                  </Badge>
                }
              >
                <div className="space-y-1.5">
                  {(resumenSalarios.por_empleado || []).slice(0, 8).map((s) => (
                    <div key={s.empleado_id ?? "sin"} className="flex items-center justify-between text-sm py-1 border-b border-surface-800 last:border-0">
                      <span className="text-surface-200">{s.nombre}</span>
                      <span className="font-mono text-surface-100">${fmt2(s.total)}</span>
                    </div>
                  ))}
                  {(resumenSalarios.por_empleado || []).length > 8 && (
                    <p className="text-xs text-surface-500">
                      {t("+ {n} más en el detalle", { n: resumenSalarios.por_empleado.length - 8 })}
                    </p>
                  )}
                  {resumenSalarios.sin_asignar > 0 && (
                    <p className="text-xs text-surface-500">
                      {t("Incluye ${monto} en salarios manuales sin empleado asignado", { monto: fmt2(resumenSalarios.sin_asignar) })}
                    </p>
                  )}
                  <Button variant="ghost" size="sm" onClick={() => { setSoloSalarios(true); setActiveTab("detalle"); }}>
                    {t("Ver en el detalle")}
                  </Button>
                </div>
              </SectionCard>
            )}

            <SectionCard title={t("Gráficos y Análisis")} icon={BarChart3} contentClassName="p-6">
              <ExpenseCharts
                monthlyEvolution={monthlyEvolution}
                expensesByCategory={expensesByCategory}
                expensesByTipo={expensesByTipo}
                netProfitData={netProfit}
                previousNetProfit={netProfitPrev}
              />
            </SectionCard>
          </div>
        )}

        {activeTab === "detalle" && (
          <SectionCard
            title={t("Listado de Gastos y Mermas")}
            icon={ClipboardList}
            contentClassName="p-0"
            action={
              <Button
                variant={soloSalarios ? "primary" : "ghost"}
                size="sm"
                onClick={() => setSoloSalarios(!soloSalarios)}
              >
                💰 {t("Solo salarios")}
              </Button>
            }
          >
            <ExpenseTable
              expenses={soloSalarios ? expenses.filter((e) => e.categoria === "salarios") : expenses}
              mermas={mermas}
              onEdit={setEditingExpense}
              onDelete={handleDeleteExpense}
              onToggleInclude={handleToggleInclude}
              onToggleMermaInclude={handleToggleMermaInclude}
              loading={loading}
            />
          </SectionCard>
        )}

        {activeTab === "recurrentes" && (
          <RecurringExpenses
            onRefresh={() => { cargarDatos(); cargarResumenGastos(); }}
            refreshKey={refreshKey}
          />
        )}
      </div>

      <ExpenseForm
        isOpen={showForm}
        onClose={() => { setShowForm(false); setEditingExpense(null); }}
        onSubmit={editingExpense ? handleEditExpense : handleCreateExpense}
        initialData={editingExpense}
        loading={loading}
      />
    </div>
  );
}