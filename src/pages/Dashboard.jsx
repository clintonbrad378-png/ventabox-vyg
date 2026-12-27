import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Target, TrendingUp, RefreshCw, RotateCcw, Lock, Activity, Package, Store, DollarSign, ShoppingCart, AlertTriangle, Wallet, Eye, EyeOff,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../context/AuthContext";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { capitalGeneral } from "../utils/capital";
import { Button, KpiCard, SectionCard, Modal, CollapsibleSection, PageHeader, EmptyState, Badge } from "../components/ui";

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
  const [verTodo, setVerTodo] = useState(false);
  if (!items?.length) {
    return <EmptyState icon={ShoppingCart} title={t("Sin ventas hoy")} message={t("Cuando vendas algo, aparecerá aquí.")} />;
  }
  const visibles = verTodo ? items : items.slice(0, 6);
  return (
    <div className="space-y-1.5 -mx-1">
      {visibles.map((item, i) => (
        <div key={i} className="flex items-center justify-between py-2.5 px-3 rounded-xl border border-transparent hover:bg-surface-800/40">
          <div className="flex items-center gap-3 min-w-0 flex-1">
            <span className="w-2 h-2 rounded-full bg-primary-500 shrink-0" />
            <span className="text-sm sm:text-base text-surface-100 truncate">{item.nombre}</span>
          </div>
          <div className="flex items-center gap-3 shrink-0 ml-3">
            <span className="text-xs text-surface-400 font-mono">{fmt2(item.cantidad)}x</span>
            <span className="text-sm sm:text-base text-primary-400 font-mono font-semibold">${item.subtotal.toFixed(2)}</span>
          </div>
        </div>
      ))}
      {items.length > 6 && (
        <Button variant="ghost" size="sm" className="w-full justify-center" onClick={() => setVerTodo((v) => !v)}>
          {verTodo ? t("Ver menos") : t("Ver {n} más", { n: items.length - 6 })}
        </Button>
      )}
    </div>
  );
}

function ActivityFeed({ movements }) {
  const { t, tr } = useLang();
  const [verTodo, setVerTodo] = useState(false);
  if (!movements?.length) {
    return <EmptyState icon={Activity} title={t("Sin movimientos recientes")} message={t("Aquí verás los últimos cambios del sistema.")} />;
  }
  const visibles = verTodo ? movements : movements.slice(0, 5);
  return (
    <div className="space-y-2 -mx-1">
      {visibles.map((m) => (
        <div key={m.id} className="flex items-center justify-between py-2.5 px-3 rounded-xl hover:bg-surface-800/50 transition-colors border border-transparent hover:border-surface-700">
          <div className="flex items-center gap-3 min-w-0">
            <span className={`w-2 h-2 rounded-full shrink-0 ${tipoColors[m.tipo]?.split(" ")[1] || "bg-primary-500"}`} />
            <span className="text-sm text-surface-200 truncate">{tr(m.descripcion)}</span>
          </div>
          <span className="text-[11px] text-surface-500 font-mono shrink-0 ml-3">
            {m.created_at?.slice(0, 16).replace("T", " ")}
          </span>
        </div>
      ))}
      {movements.length > 5 && (
        <Button variant="ghost" size="sm" className="w-full justify-center" onClick={() => setVerTodo((v) => !v)}>
          {verTodo ? t("Ver menos") : t("Ver {n} más", { n: movements.length - 5 })}
        </Button>
      )}
    </div>
  );
}

function LowStockList({ general = [], tienda = [] }) {
  const { t } = useLang();
  const items = [
    ...(general || []).map((p) => ({ ...p, _origen: t("Almacén") })),
    ...(tienda || []).map((p) => ({ ...p, _origen: t("Tienda") })),
  ];
  if (!items.length) return <EmptyState icon={Package} title={t("Todo bien")} message={t("No hay productos con poco stock.")} />;
  return (
    <div className="space-y-1.5">
      {items.slice(0, 10).map((p, i) => (
        <div key={`${p._origen}-${i}`} className="flex items-center justify-between py-2 px-3 rounded-xl bg-surface-900/30 border border-surface-700/50">
          <div className="min-w-0 flex items-center gap-2">
            <Badge variant={p._origen === t("Tienda") ? "primary" : "secondary"} size="sm">{p._origen}</Badge>
            <span className="text-sm text-surface-200 truncate">{p.nombre}</span>
          </div>
          <span className="text-xs font-mono text-danger-400 shrink-0 ml-3">
            {fmt2(p.cantidad)} / {fmt2(p.stock_minimo)} {p.unidad_medida}
          </span>
        </div>
      ))}
      {items.length > 10 && <p className="text-xs text-surface-500 text-center pt-1">{t("Y {n} más...", { n: items.length - 10 })}</p>}
    </div>
  );
}

function CategoryStats({ categories }) {
  const { t } = useLang();
  if (!categories?.length) {
    return <EmptyState icon={Package} title={t("Sin categorías")} message={t("Cuando agregues productos verás el resumen aquí.")} />;
  }
  return (
    <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-4 gap-3">
      {categories.map((cat) => (
        <div key={cat.categoria} className="bg-surface-800/50 rounded-xl p-3 flex items-center justify-between border border-surface-700 hover:border-primary-500/30 transition-colors">
          <span className="text-sm text-surface-200 font-medium truncate pr-2">{cat.categoria}</span>
          <span className="text-primary-400 font-bold font-mono text-sm bg-primary-500/10 px-2.5 py-0.5 rounded-lg">
            {fmt2(cat.cantidad)}
          </span>
        </div>
      ))}
    </div>
  );
}

export default function Dashboard() {
  const { success, error, warning } = useToast();
  const { t } = useLang();
  const { esGerente } = useAuth();
  const [data, setData] = useState(null);
  const [movements, setMovements] = useState([]);
  const [todaySales, setTodaySales] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showResetConfirm, setShowResetConfirm] = useState(false);
  const [closingDay, setClosingDay] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [kpiPrincipal, setKpiPrincipal] = useState(null);
  const [negociosCadena, setNegociosCadena] = useState([]);
  const [totalMedios, setTotalMedios] = useState(0);
  const [verMas, setVerMas] = useState(false);

  const cargarTodo = useCallback(async () => {
    setLoading(true);
    try {
      const [dash, movs, ventasHoy, dashCadena, mediosTot] = await Promise.all([
        invoke("obtener_dashboard"),
        invoke("listar_movimientos"),
        invoke("listar_ventas_hoy"),
        invoke("obtener_dashboard_cadena"),
        invoke("total_medios"),
      ]);
      setData(dash);
      setMovements((movs || []).slice(0, 10));
      setTodaySales(dash.dia_cerrado ? [] : (ventasHoy || []));
      setKpiPrincipal((dashCadena?.negocios || []).find((n) => n.negocio_id === 0) || null);
      setNegociosCadena(dashCadena?.negocios || []);
      setTotalMedios(Number(mediosTot) || 0);
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargarTodo(); }, [cargarTodo]);

  async function handleReset() {
    if (resetting) return;
    setResetting(true);
    try {
      const res = await invoke("resetear_ventas_dia");
      if (/aviso/i.test(String(res))) {
        warning(res, 6000);
      } else {
        success(res, 4000);
      }
      cargarTodo();
    } catch (e) {
      error(String(e), 4000);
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
      success(t("Día cerrado. Las ventas de hoy se ocultaron del inicio, pero siguen guardadas."), 4000);
      cargarTodo();
    } catch (e) {
      error(String(e), 4000);
    } finally {
      setClosingDay(false);
    }
  }

  if (loading) {
    return (
      <div className="space-y-6 animate-pulse">
        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          {[1,2,3].map(i => <div key={i} className="h-28 bg-surface-800/50 rounded-2xl border border-surface-700" />)}
        </div>
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          <div className="h-64 bg-surface-800/50 rounded-2xl border border-surface-700" />
          <div className="h-64 bg-surface-800/50 rounded-2xl border border-surface-700" />
        </div>
      </div>
    );
  }

  const alertas = (data?.bajo_stock_general_lista?.length || 0) + (data?.bajo_stock_tienda_lista?.length || 0);

  // Capital general a costo: todos los negocios de la cadena + almacenes + medios básicos.
  const capital = capitalGeneral({
    negocios: negociosCadena,
    valorInventarioGeneral: data?.valor_inventario_general,
    totalMedios,
  });

  return (
    <div className="space-y-6">
      <PageHeader
        icon={Target}
        title={t("Inicio")}
        subtitle={t("Lo más importante de tu negocio, en un vistazo")}
        actions={(
          <>
            <Button variant="outline" icon={RefreshCw} onClick={cargarTodo} disabled={loading}>{t("Actualizar")}</Button>
            {esGerente && (
              <Button variant={data?.dia_cerrado ? "ghost" : "secondary"} icon={Lock} onClick={handleCloseDay} disabled={data?.dia_cerrado || loading || closingDay}>
                {data?.dia_cerrado ? t("Día cerrado") : t("Cerrar día")}
              </Button>
            )}
          </>
        )}
      />

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <KpiCard icon={DollarSign} label={t("Vendido hoy")} value={kpiPrincipal?.ventas_hoy ?? 0} variant="success" format="currency" size="lg" />
        <KpiCard icon={TrendingUp} label={t("Ganancia de hoy")} value={kpiPrincipal?.ganancia_hoy ?? 0} variant={(kpiPrincipal?.ganancia_hoy ?? 0) >= 0 ? "success" : "danger"} format="currency" size="lg" />
        <KpiCard icon={AlertTriangle} label={t("Productos con poco stock")} value={alertas} variant={alertas > 0 ? "danger" : "info"} format="number" size="lg" sub={alertas > 0 ? t("Revisa qué falta") : t("Todo en orden")} />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <SectionCard title={t("Ventas de hoy")} icon={ShoppingCart} action={<Badge variant="secondary" size="sm">{todaySales.length}</Badge>}>
          {data?.dia_cerrado ? (
            <EmptyState icon={Lock} title={t("Día cerrado")} message={t("Ya cerraste el día. Las ventas siguen guardadas en el historial.")} />
          ) : (
            <TodaySales items={todaySales} />
          )}
        </SectionCard>
        <SectionCard title={t("Últimos cambios")} icon={Activity}>
          <ActivityFeed movements={movements} />
        </SectionCard>
      </div>

      <CollapsibleSection title={t("Productos con poco stock")} icon={AlertTriangle} defaultOpen={alertas > 0} badge={alertas > 0 ? <Badge variant="danger" size="sm">{alertas}</Badge> : null}>
        <LowStockList general={data?.bajo_stock_general_lista} tienda={data?.bajo_stock_tienda_lista} />
      </CollapsibleSection>

      <div className="flex items-center justify-between gap-3">
        <p className="text-sm text-surface-500">{t("Más detalles (opcional)")}</p>
        <Button variant="ghost" size="sm" icon={verMas ? EyeOff : Eye} onClick={() => setVerMas((v) => !v)}>
          {verMas ? t("Ocultar detalles") : t("Ver más detalles")}
        </Button>
      </div>

      {verMas && (
        <>
          {kpiPrincipal && (
            <CollapsibleSection title={t("Resumen de la tienda")} icon={Store} defaultOpen={true}>
              <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
                <KpiCard icon={Wallet} label={t("Gastos del mes")} value={kpiPrincipal.gastos_mes || 0} variant="warning" format="currency" />
                <KpiCard icon={Wallet} label={t("Ganancia neta del mes")} value={kpiPrincipal.ganancia_neta_mes || 0} variant={(kpiPrincipal.ganancia_neta_mes || 0) >= 0 ? "success" : "danger"} format="currency" />
                <KpiCard icon={Package} label={t("Productos en tienda")} value={kpiPrincipal.num_productos ?? 0} variant="info" format="number" />
                <KpiCard icon={Package} label={t("Valor de inventario")} value={kpiPrincipal.valor_inventario_venta ?? kpiPrincipal.valor_inventario ?? 0} variant="info" format="currency" />
                <KpiCard icon={Wallet} label={t("Capital general")} value={capital} variant="info" format="currency" sub={t("Inventario a costo + medios básicos")} />
              </div>
            </CollapsibleSection>
          )}

          <SectionCard title={t("Productos por categoría")} icon={Package}>
            <CategoryStats categories={data?.productos_por_categoria} />
          </SectionCard>

          <CollapsibleSection title={t("Inventario general (almacén)")} icon={Package} defaultOpen={false}>
            <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
              <KpiCard icon={Package} label={t("Valor en almacén")} value={data?.valor_inventario_general || 0} variant="info" format="currency" />
              <KpiCard icon={Package} label={t("Productos en almacén")} value={data?.productos_almacen || 0} variant="info" format="number" />
              <KpiCard icon={AlertTriangle} label={t("Poco stock en almacén")} value={data?.bajo_stock_general || 0} variant="danger" format="number" />
            </div>
          </CollapsibleSection>

          {esGerente && (
            <div className="flex justify-end">
              <Button variant="danger" icon={RotateCcw} onClick={() => setShowResetConfirm(true)} disabled={data?.dia_cerrado || loading || resetting}>
                {t("Borrar ventas de hoy")}
              </Button>
            </div>
          )}
        </>
      )}

      <Modal isOpen={showResetConfirm} onClose={() => setShowResetConfirm(false)} title={t("¿Borrar ventas de hoy?")} size="sm">
        <div className="space-y-2">
          <p className="text-surface-300 text-sm">
            {t("Esto borrará las ventas de hoy y devolverá los productos a la tienda. No se puede deshacer.")}
          </p>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowResetConfirm(false)} disabled={resetting}>{t("Cancelar")}</Button>
          <Button variant="danger" onClick={handleReset} isLoading={resetting}>{t("Sí, borrar")}</Button>
        </div>
      </Modal>
    </div>
  );
}
