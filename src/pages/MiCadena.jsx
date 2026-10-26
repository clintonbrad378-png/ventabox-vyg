import { useState, useEffect, useCallback, useMemo } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import {
  Building2, TrendingUp, DollarSign, Wallet, Package,
  Trophy, Sun, CalendarDays, Calendar, CalendarRange,
  RefreshCw, Store,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { fechaLocal, primerDiaMesLocal, anioInicioLocal } from "../utils/date";
import { Button, KpiCard, SectionCard, Input, CollapsibleSection } from "../components/ui";
import CadenaCharts from "./components/CadenaCharts";
import WifiPuntos from "./components/WifiPuntos";

const PERIODOS_CADENA = [
  { key: "day", label: "Hoy", icon: Sun },
  { key: "week", label: "Esta Semana", icon: CalendarDays },
  { key: "month", label: "Este Mes", icon: Calendar },
  { key: "year", label: "Este Año", icon: CalendarRange },
  { key: "custom", label: "Personalizado", icon: Calendar },
];

function CadenaSummaryBar({ data }) {
  const { t } = useLang();
  const kpis = [
    { key: "total_ventas_hoy", label: t("Ventas Hoy (Consolidado)"), icon: DollarSign, variant: "success", format: "currency" },
    { key: "total_ganancia_hoy", label: t("Ganancia Hoy (Consolidado)"), icon: TrendingUp, variant: "success", format: "currency" },
    { key: "total_gastos_mes", label: t("Gastos Mes (Consolidado)"), icon: Wallet, variant: "warning", format: "currency" },
    { key: "total_ganancia_neta_mes", label: t("Ganancia Neta Mes (Consolidado)"), icon: Wallet, variant: "info", format: "currency" },
    { key: "total_valor_inventario", label: t("Valor Inventario Total"), icon: Package, variant: "info", format: "currency" },
  ];

  return (
    <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 gap-5 mb-8">
      {kpis.map((k) => (
        <KpiCard
          key={k.key}
          icon={k.icon}
          label={k.label}
          value={data?.[k.key] || 0}
          variant={k.variant}
          format={k.format}
          size="lg"
        />
      ))}
    </div>
  );
}

export default function MiCadena() {
  const { error } = useToast();
  const { t } = useLang();
  const navigate = useNavigate();
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);

  // Período de la analítica global (gráficos consolidados)
  const [periodo, setPeriodo] = useState("month");
  const [fechaDesde, setFechaDesde] = useState("");
  const [fechaHasta, setFechaHasta] = useState("");
  const [analitica, setAnalitica] = useState(null);
  const [loadingAnalitica, setLoadingAnalitica] = useState(false);
  const [incluirPrincipal, setIncluirPrincipal] = useState(true);

  const hoy = fechaLocal();
  const inicioMes = primerDiaMesLocal();

  const rangoAnalitica = (() => {
    const now = new Date();
    switch (periodo) {
      case "day":
        return { desde: hoy, hasta: hoy };
      case "week": {
        const day = now.getDay();
        const diff = now.getDate() - day + (day === 0 ? -6 : 1);
        const lunes = new Date(now);
        lunes.setDate(diff);
        return { desde: fechaLocal(lunes), hasta: hoy };
      }
      case "year":
        return { desde: anioInicioLocal(now), hasta: hoy };
      case "custom":
        return { desde: fechaDesde || inicioMes, hasta: fechaHasta || hoy };
      default:
        return { desde: inicioMes, hasta: hoy };
    }
  })();

  const cargarAnalitica = useCallback(async () => {
    setLoadingAnalitica(true);
    try {
      const data = await invoke("obtener_analitica_cadena", {
        desde: rangoAnalitica.desde,
        hasta: rangoAnalitica.hasta,
        incluirPrincipal: incluirPrincipal,
      });
      setAnalitica(data);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingAnalitica(false);
    }
  }, [error, periodo, fechaDesde, fechaHasta, incluirPrincipal]);

  useEffect(() => { cargarAnalitica(); }, [cargarAnalitica]);

  const masProspero = (analitica?.ventas_por_negocio || [])[0] || null;
  // El que más dinero mueve (mayor total vendido, no necesariamente el más rentable).
  const masVentas = (analitica?.ventas_por_negocio || []).reduce(
    (best, n) => (!best || n.total_ventas > best.total_ventas ? n : best),
    null
  );
  const mismoLider = masProspero && masVentas && masProspero.negocio_id === masVentas.negocio_id;
  const mostrarProspero = masProspero && masProspero.ganancia_neta !== 0;
  const mostrarVentas = masVentas && masVentas.total_ventas > 0 && !mismoLider;
  const principalPeriodo = (analitica?.ventas_por_negocio || []).find((n) => n.negocio_id === 0) || null;

  // Nombre visible (la tienda principal, id 0, usa el configurado en Ajustes)
  const nombreCadena = (n) => (n.negocio_id === 0 ? (n.nombre || t("Tienda principal")) : n.nombre);
  const analiticaView = useMemo(() => {
    if (!analitica) return null;
    return {
      ...analitica,
      ventas_por_negocio: (analitica.ventas_por_negocio || []).map((n) => ({
        ...n,
        nombre: n.negocio_id === 0 ? (n.nombre || t("Tienda principal")) : n.nombre,
      })),
    };
  }, [analitica, t]);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const res = await invoke("obtener_dashboard_cadena");
      setData(res);
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  if (loading) {
    return (
      <div className="space-y-6 animate-pulse">
        <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-3 gap-5">
          {[1,2,3,4,5].map(i => <div key={i} className="h-36 bg-surface-800/50 rounded-2xl border border-surface-700" />)}
        </div>
        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-5">
          {[1,2,3].map(i => <div key={i} className="h-72 bg-surface-800/50 rounded-2xl border border-surface-700" />)}
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Building2 size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Mi Cadena")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Consolidado y analítica global de tu cadena")}</p>
        </div>
        <Button variant="outline" onClick={() => navigate("/negocios")} icon={Store}>
          {t("Mis Negocios")}
        </Button>
      </div>

      {data && <CadenaSummaryBar data={data} />}

      {/* Período + gráficos globales de la cadena */}
      <SectionCard title={t("Analítica Global")} icon={TrendingUp}>
        <div className="flex flex-wrap items-center gap-2 mb-2">
          {PERIODOS_CADENA.map((p) => (
            <Button
              key={p.key}
              variant={periodo === p.key ? "primary" : "ghost"}
              size="sm"
              onClick={() => setPeriodo(p.key)}
              disabled={loadingAnalitica}
              className="whitespace-nowrap"
            >
              <p.icon size={16} strokeWidth={1.5} />
              {t(p.label)}
            </Button>
          ))}
          <Button variant="outline" size="sm" icon={RefreshCw} onClick={cargarAnalitica} disabled={loadingAnalitica}>
            {t("Actualizar")}
          </Button>
          <label className="flex items-center gap-2 cursor-pointer text-xs text-surface-400 hover:text-surface-200 ml-auto" title={t("Incluir la tienda principal en gráficos y totales")}>
            <input
              type="checkbox"
              checked={incluirPrincipal}
              onChange={(e) => setIncluirPrincipal(e.target.checked)}
              className="accent-primary-500 w-4 h-4 cursor-pointer"
            />
            {t("Incluir principal")}
          </label>
        </div>
        {periodo === "custom" && (
          <div className="flex flex-wrap items-center gap-2 mb-4">
            <span className="text-sm text-surface-400">{t("Desde:")}</span>
            <Input type="date" value={fechaDesde} onChange={(e) => setFechaDesde(e.target.value)} max={hoy} className="w-40" />
            <span className="text-sm text-surface-400">{t("Hasta:")}</span>
            <Input type="date" value={fechaHasta} onChange={(e) => setFechaHasta(e.target.value)} max={hoy} className="w-40" />
            <Button variant="outline" size="sm" onClick={cargarAnalitica} disabled={loadingAnalitica}>
              {t("Aplicar")}
            </Button>
          </div>
        )}

        {/* Todo lo del negocio principal, separado del resto */}
        {principalPeriodo && (
          <CollapsibleSection
            title={`${t("Negocio principal")}: ${principalPeriodo.nombre || t("Tienda principal")}`}
            icon={Store}
            defaultOpen={false}
            className="mb-6"
          >
            <div className="grid grid-cols-2 md:grid-cols-4 gap-3">
              <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3">
                <p className="text-xs text-surface-500">{t("Ventas")}</p>
                <p className="font-mono font-bold text-surface-50">${fmt2(principalPeriodo.total_ventas)}</p>
                <p className="text-xs text-surface-500 mt-1">{t("{n} venta(s)", { n: principalPeriodo.num_ventas })}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3">
                <p className="text-xs text-surface-500">{t("Ganancia Neta")}</p>
                <p className={`font-mono font-bold ${principalPeriodo.ganancia_neta >= 0 ? "text-success-500" : "text-danger-500"}`}>${fmt2(principalPeriodo.ganancia_neta)}</p>
                <p className="text-xs text-surface-500 mt-1">{t("Bruta")}: ${fmt2(principalPeriodo.ganancia_bruta)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3">
                <p className="text-xs text-surface-500">{t("Gastos")}</p>
                <p className="font-mono font-bold text-warning-500">${fmt2(principalPeriodo.gastos)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3">
                <p className="text-xs text-surface-500">{t("Efectivo / Transf.")}</p>
                <p className="font-mono font-bold text-surface-50">${fmt2(principalPeriodo.efectivo)} <span className="text-surface-500 font-normal">/</span> ${fmt2(principalPeriodo.transferencia)}</p>
              </div>
            </div>
            {!incluirPrincipal && (
              <p className="text-xs text-warning-500 mt-3">{t("Excluido de los gráficos y totales globales.")}</p>
            )}
          </CollapsibleSection>
        )}

        {(mostrarProspero || mostrarVentas) && (
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 mb-6">            {mostrarProspero && (
              <div className="rounded-2xl border border-warning-500/30 bg-warning-500/5 p-5 flex items-center gap-4">
                <div className="w-12 h-12 rounded-2xl bg-warning-500/15 flex items-center justify-center shrink-0">
                  <Trophy size={24} className="text-warning-500" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs uppercase tracking-wider text-surface-500 font-semibold">{t("Negocio más próspero")}</p>
                  <p className="text-xl font-bold text-surface-50 truncate">{nombreCadena(masProspero)}</p>
                  <p className="text-sm text-surface-400">
                    {t("Ganancia neta: {monto} • Ventas: {ventas}", { monto: `$${fmt2(masProspero.ganancia_neta)}`, ventas: `$${fmt2(masProspero.total_ventas)}` })}
                    {mismoLider && ` • ${t("también el que más vende")}`}
                  </p>
                </div>
              </div>
            )}
            {mostrarVentas && (
              <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-5 flex items-center gap-4">
                <div className="w-12 h-12 rounded-2xl bg-success-500/15 flex items-center justify-center shrink-0">
                  <DollarSign size={24} className="text-success-500" />
                </div>
                <div className="min-w-0">
                  <p className="text-xs uppercase tracking-wider text-surface-500 font-semibold">{t("Negocio con más ventas")}</p>
                  <p className="text-xl font-bold text-surface-50 truncate">{nombreCadena(masVentas)}</p>
                  <p className="text-sm text-surface-400">
                    {t("Ventas: {monto} • {n} venta(s)", { monto: `$${fmt2(masVentas.total_ventas)}`, n: masVentas.num_ventas })}
                  </p>
                </div>
              </div>
            )}
          </div>
        )}

        {loadingAnalitica ? (
          <div className="space-y-4">
            <div className="h-80 animate-pulse bg-surface-800/50 rounded-2xl border border-surface-700" />
            <div className="h-72 animate-pulse bg-surface-800/50 rounded-2xl border border-surface-700" />
          </div>
        ) : (
          <CadenaCharts analitica={analiticaView} desde={rangoAnalitica.desde} hasta={rangoAnalitica.hasta} />
        )}
      </SectionCard>

      <WifiPuntos />
    </div>
  );
}