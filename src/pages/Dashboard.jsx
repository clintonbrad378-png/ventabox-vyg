import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Target, TrendingUp, RefreshCw, RotateCcw, Lock, Activity, Package, Store, DollarSign, ShoppingCart, AlertTriangle, Wallet,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../context/AuthContext";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { Button, KpiCard, SectionCard, Modal, CollapsibleSection } from "../components/ui";

const tipoLabels = {
  create: "Creación", edit: "Edición", delete: "Eliminación",
  transfer: "Transferencia", sale: "Venta", stock_adjust: "Ajuste Stock",
  stock_entry: "Entrada", reset: "Reinicio",
};

const tipoColors = {
  create: "bg-primary-100/30 text-primary-600 dark:bg-primary-900/30 dark:text-primary-400 border-primary-200 dark:border-primary-800",
  edit: "bg-blue-100/30 text-blue-600 dark:bg-blue-900/30 dark:text-blue-400 border-blue-200 dark:border-blue-800",
  delete: "bg-danger-100/30 text-danger-600 dark:bg-danger-900/30 dark:text-danger-400 border-danger-200 dark:border-danger-800",
  transfer: "bg-warning-100/30 text-warning-600 dark:bg-warning-900/30 dark:text-warning-400 border-warning-200 dark:border-warning-800",
  sale: "bg-success-100/30 text-success-600 dark:bg-success-900/30 dark:text-success-400 border-success-200 dark:border-success-800",
  stock_adjust: "bg-purple-100/30 text-purple-600 dark:bg-purple-900/30 dark:text-purple-400 border-purple-200 dark:border-purple-800",
  stock_entry: "bg-teal-100/30 text-teal-600 dark:bg-teal-900/30 dark:text-teal-400 border-teal-200 dark:border-teal-800",
  reset: "bg-surface-100/30 text-surface-600 dark:bg-surface-900/30 dark:text-surface-400 border-surface-200 dark:border-surface-800",
};

function TodaySales({ items }) {
  const { t } = useLang();
  if (!items?.length) {
    return (
      <div className="text-center py-8">
        <ShoppingCart className="w-12 h-12 text-surface-600 mx-auto mb-3 opacity-50" />
        <p className="text-surface-500 text-sm">{t("Sin ventas hoy")}</p>
      </div>
    );
  }
  return (
    <div className="space-y-1.5 -mx-1">
      {items.map((item, i) => (
        <div
          key={i}
          className="flex items-center justify-between py-2 px-3 rounded-xl border border-transparent"
        >
          <div className="flex items-center gap-3 min-w-0 flex-1">
            <span className="w-1.5 h-1.5 rounded-full bg-primary-500 shrink-0" />
            <span className="text-sm text-surface-200 truncate">{item.nombre}</span>
          </div>
          <div className="flex items-center gap-3 shrink-0 ml-3">
            <span className="text-xs text-surface-500 font-mono">{fmt2(item.cantidad)}x</span>
            <span className="text-sm text-primary-500 font-mono font-semibold">${item.subtotal.toFixed(2)}</span>
          </div>
        </div>
      ))}
    </div>
  );
}

function ActivityFeed({ movements }) {
  const { t, tr } = useLang();
  if (!movements?.length) {
    return (
      <div className="text-center py-8">
        <Activity className="w-12 h-12 text-surface-600 mx-auto mb-3 opacity-50" />
        <p className="text-surface-500 text-sm">{t("Sin movimientos recientes")}</p>
      </div>
    );
  }
  return (
    <div className="space-y-2 -mx-1">
      {movements.map((m) => (
        <div
          key={m.id}
          className="flex items-center justify-between py-2.5 px-3 rounded-xl hover:bg-surface-800/50 transition-colors border border-transparent hover:border-surface-700"
        >
          <div className="flex items-center gap-3 min-w-0">
            <span className={`w-2 h-2 rounded-full shrink-0 ${tipoColors[m.tipo]?.split(" ")[1] || "bg-primary-500"}`} />
            <span className="text-sm text-surface-300 truncate">{tr(m.descripcion)}</span>
          </div>
          <span className="text-[11px] text-surface-500 font-mono shrink-0 ml-3">
            {m.created_at?.slice(0, 16).replace("T", " ")}
          </span>
        </div>
      ))}
    </div>
  );
}

function LowStockList({ items, titulo }) {
  if (!items?.length) return null;
  return (
    <div className="mb-3 last:mb-0">
      <h4 className="text-xs font-semibold uppercase tracking-wider text-surface-500 mb-2">{titulo}</h4>
      <div className="space-y-1.5">
        {items.map((p, i) => (
          <div key={i} className="flex items-center justify-between py-1.5 px-3 rounded-xl bg-surface-900/30 border border-surface-700/50">
            <span className="text-sm text-surface-200 truncate">{p.nombre}</span>
            <span className="text-xs font-mono text-danger-500 shrink-0 ml-3">
              {fmt2(p.cantidad)} / {fmt2(p.stock_minimo)} {p.unidad_medida}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

function CategoryStats({ categories }) {
  const { t } = useLang();
  if (!categories?.length) {
    return (
      <div className="text-center py-6">
        <Package className="w-10 h-10 text-surface-600 mx-auto mb-2 opacity-50" />
        <p className="text-surface-500 text-sm">{t("No hay categorías registradas")}</p>
      </div>
    );
  }
  return (
    <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-3">
      {categories.map((cat) => (
        <div
          key={cat.categoria}
          className="bg-surface-800/50 rounded-xl p-3 flex items-center justify-between border border-surface-700 hover:border-primary-500/30 transition-colors"
        >
          <span className="text-sm text-surface-200 font-medium truncate pr-2">{cat.categoria}</span>
          <span className="text-primary-500 font-bold font-mono text-sm bg-primary-500/10 px-2.5 py-0.5 rounded-lg">
            {fmt2(cat.cantidad)}
          </span>
        </div>
      ))}
    </div>
  );
}

export default function Dashboard() {
  const { success, error } = useToast();
  const { t } = useLang();
  const { esGerente } = useAuth();
  const [data, setData] = useState(null);
  const [movements, setMovements] = useState([]);
  const [todaySales, setTodaySales] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showResetConfirm, setShowResetConfirm] = useState(false);
  const [closingDay, setClosingDay] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [gananciaNetaHoy, setGananciaNetaHoy] = useState(null);
  const [kpiPrincipal, setKpiPrincipal] = useState(null);

  const cargarTodo = useCallback(async () => {
    setLoading(true);
    try {
      const [dash, movs, ventasHoy, dashCadena] = await Promise.all([
        invoke("obtener_dashboard"),
        invoke("listar_movimientos"),
        invoke("listar_ventas_hoy"),
        invoke("obtener_dashboard_cadena"),
      ]);
      setData(dash);
      setMovements(movs.slice(0, 6));
      setTodaySales(dash.dia_cerrado ? [] : ventasHoy);
      setKpiPrincipal((dashCadena?.negocios || []).find((n) => n.negocio_id === 0) || null);
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargarTodo(); }, [cargarTodo]);

  const showTimedToast = useCallback((type, message) => {
    type(message, 4000);
  }, []);

  async function handleReset() {
    if (resetting) return;
    setResetting(true);
    try {
      const res = await invoke("resetear_ventas_dia");
      showTimedToast(success, res);
      cargarTodo();
    } catch (e) {
      showTimedToast(error, String(e));
    } finally {
      setResetting(false);
      setShowResetConfirm(false);
    }
  }

  async function handleCloseDay() {
    if (closingDay) return;
    setClosingDay(true);
    try {
      await invoke("cerrar_dia");
      showTimedToast(success, t("Día cerrado. Las ventas de hoy están ocultas del Dashboard pero siguen en el historial."));
      cargarTodo();
    } catch (e) {
      showTimedToast(error, String(e));
    } finally {
      setClosingDay(false);
    }
  }

  if (loading) {
    return (
      <div className="space-y-6 animate-pulse">
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {[1,2].map(i => (
            <div key={i} className="h-28 bg-surface-800/50 rounded-2xl border border-surface-700" />
          ))}
        </div>
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <div className="h-64 bg-surface-800/50 rounded-2xl border border-surface-700" />
          <div className="h-64 bg-surface-800/50 rounded-2xl border border-surface-700" />
        </div>
      </div>
    );
  }

  // Solo lo del almacén general: lo de tienda vive en la sección del negocio principal.
  const kpis = [
    { key: "valor_inventario_general", label: t("Valor Inventario General"), icon: Package, variant: "info" },
    { key: "productos_almacen", label: t("Productos en Almacén"), icon: Package, variant: "info", format: "number" },
    { key: "bajo_stock_general", label: t("Stock Bajo (Gral)"), icon: AlertTriangle, variant: "danger" },
  ];

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Target className="w-7 h-7 text-primary-500" />
            {t("Dashboard")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Resumen general de tu negocio")}</p>
        </div>
        <div className="flex gap-2">
          <Button
            variant="outline"
            icon={RefreshCw}
            onClick={cargarTodo}
            disabled={loading}
            aria-label={t("Actualizar datos")}
          >
            {t("Actualizar")}
          </Button>
          {esGerente && (
            <Button
              variant="danger"
              icon={RotateCcw}
              onClick={() => setShowResetConfirm(true)}
              disabled={data?.dia_cerrado || loading || resetting}
            >
              {t("Resetear Ventas")}
            </Button>
          )}
          {esGerente && (
            <Button
              variant={data?.dia_cerrado ? "ghost" : "secondary"}
              icon={Lock}
              onClick={handleCloseDay}
              disabled={data?.dia_cerrado || loading || closingDay}
            >
              {data?.dia_cerrado ? t("Día Cerrado") : t("Cerrar Día")}
            </Button>
          )}
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
        {kpis.map((k) => (
          <KpiCard
            key={k.key}
            icon={k.icon}
            label={k.label}
            value={data?.[k.key] || 0}
            variant={k.variant}
            format={k.format || "currency"}
          />
        ))}
      </div>

      {kpiPrincipal && (
        <CollapsibleSection
          title={kpiPrincipal.nombre || t("Tienda principal")}
          icon={Store}
          defaultOpen={true}
          badge={<span className="text-[10px] px-1.5 py-0.5 rounded bg-primary-500/20 text-primary-400 font-medium">{t("Principal")}</span>}
        >
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
            <KpiCard icon={DollarSign} label={t("Ventas Hoy")} value={kpiPrincipal.ventas_hoy} variant="success" format="currency" />
            <KpiCard icon={TrendingUp} label={t("Ganancia Hoy")} value={kpiPrincipal.ganancia_hoy} variant="success" format="currency" />
            <KpiCard icon={Wallet} label={t("Gastos Mes")} value={kpiPrincipal.gastos_mes} variant="warning" format="currency" />
            <KpiCard icon={Wallet} label={t("Ganancia Neta Mes")} value={kpiPrincipal.ganancia_neta_mes} variant={kpiPrincipal.ganancia_neta_mes >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Package} label={t("Valor Inv. Costo")} value={kpiPrincipal.valor_inventario_costo ?? 0} variant="info" format="currency" />
            <KpiCard icon={Package} label={t("Valor Inv. Venta")} value={kpiPrincipal.valor_inventario_venta ?? kpiPrincipal.valor_inventario} variant="info" format="currency" />
            <KpiCard icon={TrendingUp} label={t("Ganancia Bruta Potencial")} value={kpiPrincipal.ganancia_bruta_potencial ?? 0} variant={(kpiPrincipal.ganancia_bruta_potencial ?? 0) >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Wallet} label={t("Ganancia Neta Potencial")} value={kpiPrincipal.ganancia_neta_potencial_mes ?? 0} variant={(kpiPrincipal.ganancia_neta_potencial_mes ?? 0) >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Package} label={t("Productos")} value={kpiPrincipal.num_productos ?? 0} variant="info" format="number" />
            <KpiCard icon={AlertTriangle} label={t("Bajo Stock")} value={kpiPrincipal.productos_bajo_stock} variant="danger" format="number" />
          </div>
        </CollapsibleSection>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <SectionCard title={t("Ventas de Hoy")} icon={ShoppingCart}>
          {data?.dia_cerrado ? (
            <div className="text-center py-8">
              <Lock className="w-12 h-12 text-surface-600 mx-auto mb-3 opacity-50" />
              <p className="text-surface-500 text-sm">{t("Día cerrado")}</p>
            </div>
          ) : (
            <TodaySales items={todaySales} />
          )}
        </SectionCard>
        <SectionCard title={t("Actividad Reciente")} icon={Activity}>
          <ActivityFeed movements={movements} />
        </SectionCard>
      </div>

      <SectionCard title={t("Productos por Categoría")} icon={Package}>
        <CategoryStats categories={data?.productos_por_categoria} />
      </SectionCard>

      <SectionCard title={t("Productos con Stock Bajo")} icon={AlertTriangle}>
        {!data?.bajo_stock_general_lista?.length && !data?.bajo_stock_tienda_lista?.length ? (
          <div className="text-center py-8">
            <AlertTriangle className="w-10 h-10 text-surface-600 mx-auto mb-2 opacity-50" />
            <p className="text-surface-500 text-sm">{t("No hay productos con stock bajo")}</p>
          </div>
        ) : (
          <>
            <LowStockList items={data?.bajo_stock_general_lista} titulo={t("Inventario General")} />
            <LowStockList items={data?.bajo_stock_tienda_lista} titulo={t("Tienda")} />
          </>
        )}
      </SectionCard>

      <Modal
        isOpen={showResetConfirm}
        onClose={() => setShowResetConfirm(false)}
        title={t("¿Resetear ventas del día?")}
        size="sm"
      >
        <div className="space-y-2">
          <p className="text-surface-300 text-sm">
            {t("Se eliminarán todas las ventas de hoy y los productos volverán al inventario de la tienda. Esta acción no se puede deshacer.")}
          </p>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowResetConfirm(false)} disabled={resetting}>
            {t("Cancelar")}
          </Button>
          <Button variant="danger" onClick={handleReset} isLoading={resetting}>
            {t("Sí, Resetear")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}