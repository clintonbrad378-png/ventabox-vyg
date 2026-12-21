import { useState, useEffect, useCallback, useMemo, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  CalendarDays, ChevronLeft, ChevronRight, Printer, Download,
  RefreshCw, DollarSign, TrendingUp, Wallet, Archive, ShoppingCart,
  Banknote, Smartphone, BarChart3, Store, CalendarRange, FileSpreadsheet,
} from "lucide-react";
import {
  Bar, XAxis, YAxis, CartesianGrid, Tooltip, Legend,
  ResponsiveContainer, ComposedChart, Line,
} from "recharts";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { fechaLocal } from "../utils/date";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import { Button, SectionCard, KpiCard, Input, Select } from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

const MESES_ANALISIS = 12;

function toISO(d) {
  return fechaLocal(d);
}

function parseISO(s) {
  const [y, m, d] = s.split("-").map(Number);
  return new Date(y, m - 1, d);
}

export default function Almanaque() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const hoy = useMemo(() => toISO(new Date()), []);
  const [fecha, setFecha] = useState(hoy);
  const [mesVista, setMesVista] = useState(() => {
    const n = new Date();
    return { y: n.getFullYear(), m: n.getMonth() };
  });

  // ---- Punto de venta: "0" = tienda principal, otro id = negocio de la cadena ----
  const [negocio, setNegocio] = useState("0");
  const [negocios, setNegocios] = useState([]);
  const [nombrePrincipal, setNombrePrincipal] = useState("");

  const [diasConVenta, setDiasConVenta] = useState(new Set());
  const [ventas, setVentas] = useState([]);
  const [gastos, setGastos] = useState([]);
  const [mermas, setMermas] = useState([]);
  const [tot, setTot] = useState({
    ventas: 0, bruta: 0, gastos: 0, mermas: 0, neta: 0,
    n: 0, ticket: 0, efec: 0, transf: 0, nEfec: 0, nMixto: 0, pendientes: 0,
  });
  const [mensual, setMensual] = useState([]);
  const [loading, setLoading] = useState(true);
  const [loadingMes, setLoadingMes] = useState(true);
  const [printing, setPrinting] = useState(false);
  const [exportandoDia, setExportandoDia] = useState(null); // "pdf" | "excel" | null
  const [exportandoPeriodo, setExportandoPeriodo] = useState(null);

  // ---- Resumen por período (semana / mes / año / personalizado) ----
  const [periodo, setPeriodo] = useState("mes");
  const [customDesde, setCustomDesde] = useState("");
  const [customHasta, setCustomHasta] = useState("");
  const [resPeriodo, setResPeriodo] = useState(null);
  const [loadingPeriodo, setLoadingPeriodo] = useState(false);
  const periodoToken = useRef(0);

  const nombreNegocioSel = negocio === "0"
    ? (nombrePrincipal || t("Tienda principal"))
    : (negocios.find((n) => String(n.id) === negocio)?.nombre || t("Negocio"));

  useEffect(() => {
    invoke("listar_negocios")
      .then((lista) => setNegocios((lista || []).filter((n) => !n.bloqueado)))
      .catch(() => setNegocios([]));
    invoke("get_business_name").then((v) => { if (v) setNombrePrincipal(v); }).catch(() => {});
  }, []);

  // Últimos 12 meses hasta el mes de la fecha seleccionada,
  // para que coincidan con el día/período elegido arriba
  const mesesLista = useMemo(() => {
    const out = [];
    const base = parseISO(fecha);
    for (let i = MESES_ANALISIS - 1; i >= 0; i--) {
      const d = new Date(base.getFullYear(), base.getMonth() - i, 1);
      const y = d.getFullYear();
      const m = d.getMonth();
      const last = new Date(y, m + 1, 0).getDate();
      const mm = String(m + 1).padStart(2, "0");
      out.push({
        mes: `${y}-${mm}`,
        desde: `${y}-${mm}-01`,
        hasta: `${y}-${mm}-${String(last).padStart(2, "0")}`,
        etiqueta: d.toLocaleDateString(localeLang(lang), { month: "short", year: "2-digit" }),
      });
    }
    return out;
  }, [lang, fecha]);

  const cargarMarcas = useCallback(async (negocioId) => {
    try {
      if (String(negocioId) === "0") {
        const dias = await invoke("listar_resumen_dias");
        setDiasConVenta(new Set((dias || []).map((d) => d.fecha)));
      } else {
        const todas = await invoke("listar_ventas_negocio", {
          negocioId: parseInt(negocioId), fecha: null, desde: null, hasta: null,
        });
        setDiasConVenta(new Set((todas || []).map((v) => String(v.created_at || "").slice(0, 10))));
      }
    } catch (_) {}
  }, []);

  const cargarDia = useCallback(async (f, negocioId) => {
    setLoading(true);
    try {
      if (String(negocioId) === "0") {
        const [v, profit, g] = await Promise.all([
          invoke("listar_ventas_del_dia", { fecha: f }),
          invoke("obtener_ganancia_neta_periodo", { desde: f, hasta: f, incluirMermas: true }),
          invoke("listar_gastos", { filters: { desde: f, hasta: f }, page: 1, pageSize: 500 }),
        ]);
        let mermasTodas = [];
        try {
          const mp = await invoke("listar_mermas", { page: 1, pageSize: 500 });
          mermasTodas = (mp.items || mp || []).filter((m) => String(m.created_at || "").startsWith(f));
        } catch (_) {}
        const lista = v || [];
        const completadas = lista.filter((x) => (x.estado || "completada") === "completada");
        const totalV = completadas.reduce((s, x) => s + (x.total || 0), 0);
        let transf = 0, efec = 0, nMixto = 0, nEfec = 0;
        for (const x of completadas) {
          transf += x.monto_transferencia || 0;
          efec += x.monto_efectivo || 0;
          if ((x.modo_pago || "efectivo") === "mixto") nMixto += 1;
          else nEfec += 1;
        }
        setVentas(completadas);
        setGastos(g.items || []);
        setMermas(mermasTodas);
        setTot({
          ventas: totalV,
          bruta: profit?.ganancia_bruta ?? 0,
          gastos: profit?.gastos_negocio ?? 0,
          mermas: profit?.mermas_incluidas ?? 0,
          neta: profit?.ganancia_neta ?? 0,
          n: completadas.length,
          ticket: completadas.length ? totalV / completadas.length : 0,
          efec, transf, nEfec, nMixto,
          pendientes: lista.length - completadas.length,
        });
      } else {
        const nid = parseInt(negocioId);
        const mes = f.slice(0, 7);
        const [lista, pagos, resumenG, gList, mList] = await Promise.all([
          invoke("listar_ventas_negocio", { negocioId: nid, fecha: f, desde: null, hasta: null }),
          invoke("obtener_resumen_pagos_negocio", { negocioId: nid, desde: f, hasta: f }),
          invoke("obtener_resumen_gastos_negocio", { negocioId: nid, desde: f, hasta: f }),
          invoke("listar_gastos_negocio", { negocioId: nid, mes }).catch(() => []),
          invoke("listar_mermas_negocio", { negocioId: nid, mes }).catch(() => []),
        ]);
        const listaV = lista || [];
        const bruta = listaV.reduce(
          (s, x) => s + (x.items || []).reduce((a, it) => a + (it.ganancia || 0), 0), 0
        );
        const totalV = pagos?.total_recaudado ?? listaV.reduce((s, x) => s + (x.total || 0), 0);
        const gastosOp = resumenG?.gastos_operativos ?? 0;
        const mermasT = resumenG?.total_mermas ?? 0;
        setVentas(listaV);
        setGastos((gList || []).filter((g) => g.fecha === f));
        setMermas((mList || []).filter((m) => String(m.created_at || "").startsWith(f)));
        setTot({
          ventas: totalV,
          bruta,
          gastos: gastosOp,
          mermas: mermasT,
          neta: bruta - gastosOp - mermasT,
          n: pagos?.total_ventas ?? listaV.length,
          ticket: (pagos?.total_ventas ?? listaV.length) ? totalV / ((pagos?.total_ventas ?? listaV.length) || 1) : 0,
          efec: pagos?.total_efectivo ?? 0,
          transf: pagos?.total_transferencia ?? 0,
          nEfec: pagos?.ventas_efectivo ?? 0,
          nMixto: (pagos?.ventas_mixto ?? 0) + (pagos?.ventas_transferencia ?? 0),
          pendientes: 0,
        });
      }
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  const cargarMensual = useCallback(async (negocioId) => {
    setLoadingMes(true);
    try {
      if (String(negocioId) === "0") {
        const res = await Promise.all(
          mesesLista.map((m) =>
            invoke("obtener_ganancia_neta_periodo", { desde: m.desde, hasta: m.hasta, incluirMermas: true }).catch(() => null)
          )
        );
        setMensual(mesesLista.map((m, i) => ({
          mes: m.mes,
          etiqueta: m.etiqueta,
          ventas: res[i]?.total_ventas || 0,
          bruta: res[i]?.ganancia_bruta || 0,
          gastos: res[i]?.gastos_negocio || 0,
          mermas: res[i]?.mermas_incluidas || 0,
          egresos: (res[i]?.gastos_negocio || 0) + (res[i]?.mermas_incluidas || 0),
          neta: res[i]?.ganancia_neta || 0,
        })));
      } else {
        const nid = parseInt(negocioId);
        const evo = await invoke("obtener_evolucion_mensual_negocio", { negocioId: nid, meses: MESES_ANALISIS }).catch(() => []);
        const pagos = await Promise.all(
          mesesLista.map((m) =>
            invoke("obtener_resumen_pagos_negocio", { negocioId: nid, desde: m.desde, hasta: m.hasta }).catch(() => null)
          )
        );
        const mapEvo = new Map((evo || []).map((e) => [e.mes, e]));
        setMensual(mesesLista.map((m, i) => {
          const e = mapEvo.get(m.mes);
          const gastosOp = e?.gastos_operativos || 0;
          const merm = e?.mermas || 0;
          return {
            mes: m.mes,
            etiqueta: m.etiqueta,
            ventas: pagos[i]?.total_recaudado || 0,
            bruta: e?.ganancia_bruta || 0,
            gastos: gastosOp,
            mermas: merm,
            egresos: gastosOp + merm,
            neta: e?.ganancia_neta || 0,
          };
        }));
      }
    } finally {
      setLoadingMes(false);
    }
  }, [mesesLista]);

  useEffect(() => { cargarMarcas(negocio); }, [negocio, cargarMarcas]);
  useEffect(() => { cargarDia(fecha, negocio); }, [fecha, negocio, cargarDia]);
  useEffect(() => { cargarMensual(negocio); }, [negocio, cargarMensual]);

  // Rango del período elegido (la semana/mes/año contienen el día seleccionado)
  const rangoPeriodo = useMemo(() => {
    const d = parseISO(fecha);
    const y = d.getFullYear();
    const m = d.getMonth();
    if (periodo === "semana") {
      const off = (d.getDay() + 6) % 7; // lunes = 0
      const lun = new Date(d);
      lun.setDate(d.getDate() - off);
      const dom = new Date(lun);
      dom.setDate(lun.getDate() + 6);
      return { desde: toISO(lun), hasta: toISO(dom) };
    }
    if (periodo === "anio") {
      return { desde: `${y}-01-01`, hasta: `${y}-12-31` };
    }
    if (periodo === "custom") {
      if (customDesde && customHasta) return { desde: customDesde, hasta: customHasta };
      const last = new Date(y, m + 1, 0).getDate();
      const mm = String(m + 1).padStart(2, "0");
      return { desde: `${y}-${mm}-01`, hasta: `${y}-${mm}-${String(last).padStart(2, "0")}` };
    }
    const last = new Date(y, m + 1, 0).getDate();
    const mm = String(m + 1).padStart(2, "0");
    return { desde: `${y}-${mm}-01`, hasta: `${y}-${mm}-${String(last).padStart(2, "0")}` };
  }, [periodo, fecha, customDesde, customHasta]);

  const etiquetaTipoPeriodo = periodo === "semana" ? t("Semana")
    : periodo === "anio" ? t("Año")
    : periodo === "custom" ? t("Período") : t("Mes");

  const nombrePeriodo = useMemo(() => {
    try {
      const d = parseISO(rangoPeriodo.desde);
      if (periodo === "mes") return d.toLocaleDateString(localeLang(lang), { month: "long", year: "numeric" });
      if (periodo === "anio") return String(d.getFullYear());
    } catch (_) {}
    return null;
  }, [rangoPeriodo, periodo, lang]);

  const cargarPeriodo = useCallback(async (desde, hasta, negocioId) => {
    if (!desde || !hasta || desde > hasta) { setResPeriodo(null); return; }
    const tk = ++periodoToken.current;
    setLoadingPeriodo(true);
    try {
      if (String(negocioId) === "0") {
        const data = await invoke("obtener_reporte", { params: { periodo: "custom", desde, hasta } });
        if (tk !== periodoToken.current) return;
        const ventas = data.total_recaudado || 0;
        const n = data.pago?.total_ventas || 0;
        const gastos = data.gastos || 0;
        const mermas = data.mermas || 0;
        setResPeriodo({
          ventas,
          bruta: data.total_ganancia || 0,
          gastos,
          mermas,
          egresos: gastos + mermas,
          neta: data.ganancia_neta_real ?? data.total_ganancia ?? 0,
          n,
          ticket: n ? ventas / n : 0,
          efec: data.pago?.total_efectivo_cobrado || 0,
          transf: data.pago?.total_transferido || 0,
          items: (data.items || []).map((it) => ({
            nombre: it.nombre,
            cantidad: it.cantidad_vendida || 0,
            total: it.total_recaudado || 0,
            ganancia: it.ganancia_neta || 0,
          })),
        });
      } else {
        const nid = parseInt(negocioId);
        const [lista, pagos, resumenG] = await Promise.all([
          invoke("listar_ventas_negocio", { negocioId: nid, fecha: null, desde, hasta }),
          invoke("obtener_resumen_pagos_negocio", { negocioId: nid, desde, hasta }),
          invoke("obtener_resumen_gastos_negocio", { negocioId: nid, desde, hasta }),
        ]);
        if (tk !== periodoToken.current) return;
        const map = new Map();
        let bruta = 0;
        for (const v of lista || []) {
          for (const it of v.items || []) {
            bruta += it.ganancia || 0;
            const cur = map.get(it.nombre) || { nombre: it.nombre, cantidad: 0, total: 0, ganancia: 0 };
            cur.cantidad += it.cantidad || 0;
            cur.total += it.subtotal || 0;
            cur.ganancia += it.ganancia || 0;
            map.set(it.nombre, cur);
          }
        }
        const ventas = pagos?.total_recaudado ?? 0;
        const n = pagos?.total_ventas ?? (lista || []).length;
        const gastosOp = resumenG?.gastos_operativos || 0;
        const merm = resumenG?.total_mermas || 0;
        setResPeriodo({
          ventas,
          bruta,
          gastos: gastosOp,
          mermas: merm,
          egresos: gastosOp + merm,
          neta: bruta - gastosOp - merm,
          n,
          ticket: n ? ventas / n : 0,
          efec: pagos?.total_efectivo || 0,
          transf: pagos?.total_transferencia || 0,
          items: [...map.values()].sort((a, b) => b.total - a.total),
        });
      }
    } catch (e) {
      if (tk !== periodoToken.current) return;
      error(String(e));
      setResPeriodo(null);
    } finally {
      if (tk === periodoToken.current) setLoadingPeriodo(false);
    }
  }, [error]);

  useEffect(() => { cargarPeriodo(rangoPeriodo.desde, rangoPeriodo.hasta, negocio); }, [rangoPeriodo, negocio, cargarPeriodo]);

  function moverDia(delta) {
    const d = parseISO(fecha);
    d.setDate(d.getDate() + delta);
    const iso = toISO(d);
    setFecha(iso);
    setMesVista({ y: d.getFullYear(), m: d.getMonth() });
  }

  // Mueve el período completo (semana ±7d, mes ±1m, año ±1a) cambiando la
  // fecha del almanaque, para que día, período, mensual y calendario
  // se mantengan en concordancia. No permite ir más allá de hoy.
  function moverPeriodo(dir) {
    if (periodo === "custom") return;
    const d = parseISO(fecha);
    let nd;
    if (periodo === "semana") {
      nd = new Date(d.getFullYear(), d.getMonth(), d.getDate() + dir * 7);
    } else if (periodo === "anio") {
      const last = new Date(d.getFullYear() + dir, d.getMonth() + 1, 0).getDate();
      nd = new Date(d.getFullYear() + dir, d.getMonth(), Math.min(d.getDate(), last));
    } else {
      const last = new Date(d.getFullYear(), d.getMonth() + dir + 1, 0).getDate();
      nd = new Date(d.getFullYear(), d.getMonth() + dir, Math.min(d.getDate(), last));
    }
    let iso = `${nd.getFullYear()}-${String(nd.getMonth() + 1).padStart(2, "0")}-${String(nd.getDate()).padStart(2, "0")}`;
    if (iso > hoy) iso = hoy;
    const f = parseISO(iso);
    setFecha(iso);
    setMesVista({ y: f.getFullYear(), m: f.getMonth() });
  }

  // Calendario del mes en vista
  const celdas = useMemo(() => {
    const { y, m } = mesVista;
    const primero = new Date(y, m, 1);
    // Semana empieza en lunes
    const offset = (primero.getDay() + 6) % 7;
    const diasMes = new Date(y, m + 1, 0).getDate();
    const out = [];
    for (let i = 0; i < offset; i++) out.push(null);
    for (let d = 1; d <= diasMes; d++) {
      const iso = `${y}-${String(m + 1).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
      out.push({ dia: d, iso });
    }
    return out;
  }, [mesVista]);

  const nombreMes = useMemo(() => {
    try {
      return new Date(mesVista.y, mesVista.m, 1).toLocaleDateString(localeLang(lang), { month: "long", year: "numeric" });
    } catch { return `${mesVista.m + 1}/${mesVista.y}`; }
  }, [mesVista, lang]);

  const fechaLarga = useMemo(() => {
    try {
      return parseISO(fecha).toLocaleDateString(localeLang(lang), { weekday: "long", year: "numeric", month: "long", day: "numeric" });
    } catch { return fecha; }
  }, [fecha, lang]);

  const totalesMes = useMemo(() => mensual.reduce(
    (a, m) => ({
      ventas: a.ventas + m.ventas,
      egresos: a.egresos + m.egresos,
      bruta: a.bruta + m.bruta,
      neta: a.neta + m.neta,
    }),
    { ventas: 0, egresos: 0, bruta: 0, neta: 0 }
  ), [mensual]);

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Hoja grande (A4): resumen del día + análisis mensual para impresora de oficina.
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadDia() {
    const rows = [];
    for (const v of ventas) {
      for (const item of v.items || []) {
        rows.push([
          `#${v.id} ${(v.created_at || "").slice(11, 16)}`,
          item.nombre,
          fmt2(item.cantidad),
          `$${Number(item.precio_unitario || 0).toFixed(2)}`,
          `$${Number(item.subtotal || 0).toFixed(2)}`,
        ]);
      }
    }
    if (rows.length === 0) rows.push([t("Sin ventas"), "", "", "", ""]);
    return {
      title: `${t("Almanaque")} — ${fecha} (${nombreNegocioSel})`,
      subtitle: `${t("Ventas")}: $${tot.ventas.toFixed(2)} | ${t("Gastos")}: $${tot.gastos.toFixed(2)} | ${t("Mermas")}: $${tot.mermas.toFixed(2)} | ${t("Neta")}: $${tot.neta.toFixed(2)}`,
      columns: [
        { header: t("Venta"), align: "left", width: 0.24 },
        { header: t("Producto"), align: "left", width: 0.34 },
        { header: t("Cant"), align: "right", width: 0.1 },
        { header: t("P/Vta"), align: "right", width: 0.14 },
        { header: t("Subtotal"), align: "right", width: 0.18 },
      ],
      rows,
      footer: [t("Total ventas"), "", "", "", `$${tot.ventas.toFixed(2)}`],
    };
  }

  async function handleExportDia(formato) {
    if (exportandoDia) return;
    setExportandoDia(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadDia());
      success(t(claveGuardado(formato), { ruta: path }));
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoDia(null);
    }
  }

  const negocioOptions = [
    { value: "0", label: nombrePrincipal || t("Tienda principal") },
    ...negocios.map((n) => ({ value: String(n.id), label: n.nombre })),
  ];

  function construirPayloadPeriodo() {
    const rows = resPeriodo.items.slice(0, 300).map((it) => [
      it.nombre,
      fmt2(it.cantidad),
      `$${it.total.toFixed(2)}`,
      `$${it.ganancia.toFixed(2)}`,
    ]);
    if (rows.length === 0) rows.push([t("Sin ventas"), "", "", ""]);
    return {
      title: `${t("Resumen")} ${etiquetaTipoPeriodo} ${rangoPeriodo.desde} — ${rangoPeriodo.hasta} (${nombreNegocioSel})`,
      subtitle: `${t("Ventas")}: $${resPeriodo.ventas.toFixed(2)} (${resPeriodo.n}) | ${t("Egresos")}: $${resPeriodo.egresos.toFixed(2)} | ${t("Neta")}: $${resPeriodo.neta.toFixed(2)}`,
      columns: [
        { header: t("Producto"), align: "left", width: 0.4 },
        { header: t("Cant"), align: "right", width: 0.14 },
        { header: t("Total"), align: "right", width: 0.23 },
        { header: t("Ganancia"), align: "right", width: 0.23 },
      ],
      rows,
      footer: [t("Totales"), `${resPeriodo.n} ${t("ventas")}`, `$${resPeriodo.ventas.toFixed(2)}`, `$${resPeriodo.bruta.toFixed(2)}`],
    };
  }

  async function handleExportPeriodo(formato) {
    if (!resPeriodo || exportandoPeriodo) return;
    setExportandoPeriodo(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadPeriodo());
      success(t(claveGuardado(formato), { ruta: path }));
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoPeriodo(null);
    }
  }

  return (
    <div className="space-y-8 pb-10">
      <div className="flex flex-col xl:flex-row xl:items-center xl:justify-between gap-4 no-print">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <CalendarDays size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Almanaque")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Elige un día y un punto de venta para ver sus ventas, ingresos y egresos")}</p>
        </div>
        <div className="flex flex-col sm:flex-row gap-2 sm:items-end">
          <Select
            label={t("Punto de venta")}
            value={negocio}
            onChange={(e) => setNegocio(e.target.value)}
            options={negocioOptions}
            className="w-full sm:w-64"
          />
          <div className="flex gap-2">
            <Button variant="outline" icon={RefreshCw} onClick={() => { cargarDia(fecha, negocio); cargarMarcas(negocio); cargarMensual(negocio); cargarPeriodo(rangoPeriodo.desde, rangoPeriodo.hasta, negocio); }} disabled={loading}>
              {t("Actualizar")}
            </Button>
            <Button variant="secondary" icon={Download} onClick={() => handleExportDia("pdf")} isLoading={exportandoDia === "pdf"} disabled={loading || exportandoDia !== null}>
              {exportandoDia === "pdf" ? t("Generando...") : t("Exportar PDF")}
            </Button>
            <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportDia("excel")} isLoading={exportandoDia === "excel"} disabled={loading || exportandoDia !== null}>
              {exportandoDia === "excel" ? t("Generando...") : t("Exportar Excel")}
            </Button>
            <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing} disabled={loading}>
              {printing ? t("Preparando...") : t("Imprimir")}
            </Button>
          </div>
        </div>
      </div>

      <div className="flex flex-col 2xl:flex-row gap-8 items-start">
        {/* Calendario + selector */}
        <SectionCard className="w-full max-w-md 2xl:w-80 2xl:max-w-none shrink-0 no-print" contentClassName="p-5">
          <div className="flex items-center gap-2 mb-4">
            <Button variant="ghost" size="icon" onClick={() => moverDia(-1)} aria-label={t("Día anterior")}>
              <ChevronLeft size={16} />
            </Button>
            <Input type="date" value={fecha} max={hoy} onChange={(e) => {
              if (e.target.value) {
                setFecha(e.target.value);
                const d = parseISO(e.target.value);
                setMesVista({ y: d.getFullYear(), m: d.getMonth() });
              }
            }} className="flex-1" />
            <Button variant="ghost" size="icon" onClick={() => moverDia(1)} aria-label={t("Día siguiente")}>
              <ChevronRight size={16} />
            </Button>
          </div>
          <div className="flex gap-2 mb-4">
            <Button variant="outline" size="sm" className="flex-1 justify-center" onClick={() => { setFecha(hoy); const n = new Date(); setMesVista({ y: n.getFullYear(), m: n.getMonth() }); }}>
              {t("Hoy")}
            </Button>
            <Button variant="outline" size="sm" className="flex-1 justify-center" onClick={() => moverDia(-1)}>
              {t("Ayer")}
            </Button>
          </div>
          <div className="flex items-center justify-between mb-3">
            <Button variant="ghost" size="icon" onClick={() => setMesVista((p) => ({ y: p.m - 1 < 0 ? p.y - 1 : p.y, m: (p.m + 11) % 12 }))} aria-label={t("Mes anterior")}>
              <ChevronLeft size={14} />
            </Button>
            <p className="text-sm font-semibold text-surface-200 capitalize">{nombreMes}</p>
            <Button variant="ghost" size="icon" onClick={() => setMesVista((p) => ({ y: p.m + 1 > 11 ? p.y + 1 : p.y, m: (p.m + 1) % 12 }))} aria-label={t("Mes siguiente")}>
              <ChevronRight size={14} />
            </Button>
          </div>
          <div className="grid grid-cols-7 gap-1.5 text-center text-[11px] text-surface-500 mb-2">
            {[t("Lu"), t("Ma"), t("Mi"), t("Ju"), t("Vi"), t("Sá"), t("Do")].map((d) => (
              <span key={d} className="py-1 font-medium">{d}</span>
            ))}
          </div>
          <div className="grid grid-cols-7 gap-1.5">
            {celdas.map((c, i) => c === null ? <span key={i} /> : (
              <button
                key={c.iso}
                onClick={() => setFecha(c.iso)}
                className={`relative aspect-square rounded-lg text-sm transition-colors ${
                  c.iso === fecha
                    ? "bg-primary-500 text-white font-bold"
                    : "text-surface-200 hover:bg-surface-800"
                }`}
              >
                {c.dia}
                {diasConVenta.has(c.iso) && (
                  <span className={`absolute bottom-1 left-1/2 -translate-x-1/2 w-1.5 h-1.5 rounded-full ${c.iso === fecha ? "bg-white" : "bg-success-500"}`} />
                )}
              </button>
            ))}
          </div>
          <p className="text-xs text-surface-500 mt-4 flex items-center gap-1.5">
            <span className="w-1.5 h-1.5 rounded-full bg-success-500 inline-block" />
            {t("Días con ventas")}
          </p>
        </SectionCard>

        {/* Resumen del día + análisis mensual (esto es lo que se imprime en A4) */}
        <div className="flex-1 w-full min-w-0 space-y-10">
          <div className="print-area space-y-10">
            <div className="text-center">
              <h3 className="text-xl font-bold text-surface-50 capitalize">{fechaLarga}</h3>
              <p className="text-surface-500 text-sm font-mono mt-1">{fecha}</p>
              <p className="text-primary-500 text-sm font-semibold mt-1 flex items-center justify-center gap-1.5">
                <Store size={14} /> {nombreNegocioSel}
              </p>
            </div>

            {loading ? (
              <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 animate-pulse">
                {[1, 2, 3, 4].map((i) => (
                  <div key={i} className="h-32 bg-surface-800/50 rounded-2xl border border-surface-700" />
                ))}
              </div>
            ) : (
              <>
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
                  <KpiCard icon={DollarSign} label={t("Ingresos (ventas)")} value={tot.ventas} variant="success" format="currency" size="lg" />
                  <KpiCard icon={Wallet} label={t("Egresos (gastos)")} value={tot.gastos} variant="warning" format="currency" size="lg" />
                  <KpiCard icon={Archive} label={t("Mermas")} value={tot.mermas} variant="danger" format="currency" size="lg" />
                  <KpiCard icon={TrendingUp} label={t("Ganancia neta del día")} value={tot.neta} variant={tot.neta >= 0 ? "success" : "danger"} format="currency" size="lg" />
                </div>
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 mt-6">
                  <KpiCard icon={ShoppingCart} label={t("Nº ventas")} value={tot.n} variant="info" format="number" size="lg" />
                  <KpiCard icon={DollarSign} label={t("Ticket promedio")} value={tot.ticket} variant="info" format="currency" size="lg" />
                  <KpiCard icon={Banknote} label={t("Efectivo cobrado")} value={tot.efec} variant="info" format="currency" size="lg" />
                  <KpiCard icon={Smartphone} label={t("Transferencia")} value={tot.transf} variant="info" format="currency" size="lg" />
                </div>
                <p className="text-xs text-surface-500 mt-4">
                  {t("Ganancia bruta")}: ${tot.bruta.toFixed(2)} · {t("Solo efectivo")}: {tot.nEfec} · {t("Mixto/Transf")}: {tot.nMixto}
                  {tot.pendientes > 0 && ` · ${t("Pendientes (crédito, no suman)")}: ${tot.pendientes}`}
                </p>

                <SectionCard title={`${t("Ventas del día")} (${tot.n})`} icon={ShoppingCart} contentClassName="p-0" className="mt-8">
                  {ventas.length === 0 ? (
                    <p className="text-center text-surface-500 text-sm py-8">{t("No hubo ventas este día")}</p>
                  ) : (
                    <div className="overflow-x-auto">
                      <Table>
                        <TableHeader>
                          <TableRow>
                            <Th className="text-left">{t("Venta")}</Th>
                            <Th className="text-left">{t("Producto")}</Th>
                            <Th className="text-right">{t("Cant")}</Th>
                            <Th className="text-right">{t("P/Vta")}</Th>
                            <Th className="text-right">{t("Subtotal")}</Th>
                          </TableRow>
                        </TableHeader>
                        <TableBody>
                          {ventas.map((v) =>
                            (v.items || []).map((item) => (
                              <TableRow key={`${v.id}-${item.id}`}>
                                <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">#{v.id} {(v.created_at || "").slice(11, 16)}</Td>
                                <Td>{item.nombre}</Td>
                                <Td className="text-right font-mono">{fmt2(item.cantidad)}</Td>
                                <Td className="text-right font-mono">${Number(item.precio_unitario || 0).toFixed(2)}</Td>
                                <Td className="text-right font-mono text-primary-500">${Number(item.subtotal || 0).toFixed(2)}</Td>
                              </TableRow>
                            ))
                          )}
                        </TableBody>
                      </Table>
                    </div>
                  )}
                </SectionCard>

                <div className="grid grid-cols-1 xl:grid-cols-2 gap-6 mt-8">
                  <SectionCard title={`${t("Egresos: gastos")} ($${tot.gastos.toFixed(2)})`} icon={Wallet} contentClassName="p-0">
                    {gastos.length === 0 ? (
                      <p className="text-center text-surface-500 text-sm py-8">{t("Sin gastos este día")}</p>
                    ) : (
                      <div className="overflow-x-auto max-h-72 overflow-y-auto">
                        <Table>
                          <TableHeader>
                            <TableRow>
                              <Th className="text-left">{t("Categoría")}</Th>
                              <Th className="text-left">{t("Descripción")}</Th>
                              <Th className="text-right">{t("Monto")}</Th>
                            </TableRow>
                          </TableHeader>
                          <TableBody>
                            {gastos.map((g) => (
                              <TableRow key={g.id}>
                                <Td className="text-surface-400 text-xs">{g.categoria}</Td>
                                <Td className="text-surface-300 text-xs">{g.descripcion || "—"}</Td>
                                <Td className="text-right font-mono text-warning-500">${Number(g.monto || 0).toFixed(2)}</Td>
                              </TableRow>
                            ))}
                          </TableBody>
                        </Table>
                      </div>
                    )}
                  </SectionCard>
                  <SectionCard title={`${t("Egresos: mermas")} ($${tot.mermas.toFixed(2)})`} icon={Archive} contentClassName="p-0">
                    {mermas.length === 0 ? (
                      <p className="text-center text-surface-500 text-sm py-8">{t("Sin mermas este día")}</p>
                    ) : (
                      <div className="overflow-x-auto max-h-72 overflow-y-auto">
                        <Table>
                          <TableHeader>
                            <TableRow>
                              <Th className="text-left">{t("Producto")}</Th>
                              <Th className="text-right">{t("Cant")}</Th>
                              <Th className="text-right">{t("Costo")}</Th>
                            </TableRow>
                          </TableHeader>
                          <TableBody>
                            {mermas.map((m) => (
                              <TableRow key={m.id}>
                                <Td className="text-surface-300 text-xs">{m.nombre}</Td>
                                <Td className="text-right font-mono text-xs">{fmt2(m.cantidad)}</Td>
                                <Td className="text-right font-mono text-danger-500 text-xs">${Number((m.cantidad || 0) * (m.precio_costo || 0)).toFixed(2)}</Td>
                              </TableRow>
                            ))}
                          </TableBody>
                        </Table>
                      </div>
                    )}
                  </SectionCard>
                </div>
              </>
            )}

            {/* ---- Resumen por período (semana / mes / año / personalizado) ---- */}
            <SectionCard
              title={`${t("Resumen por período")} — ${nombreNegocioSel}`}
              icon={CalendarRange}
              contentClassName="p-5 sm:p-6"
              className="mt-10"
              action={(
                <div className="no-print">
                  <Button variant="secondary" size="sm" icon={Download} onClick={() => handleExportPeriodo("pdf")} isLoading={exportandoPeriodo === "pdf"} disabled={!resPeriodo || loadingPeriodo || exportandoPeriodo !== null}>
                    {exportandoPeriodo === "pdf" ? t("Generando...") : t("Resumen PDF")}
                  </Button>
                  <Button variant="secondary" size="sm" icon={FileSpreadsheet} onClick={() => handleExportPeriodo("excel")} isLoading={exportandoPeriodo === "excel"} disabled={!resPeriodo || loadingPeriodo || exportandoPeriodo !== null}>
                    {exportandoPeriodo === "excel" ? t("Generando...") : t("Resumen Excel")}
                  </Button>
                </div>
              )}
            >
              <div className="flex flex-wrap items-center gap-2 mb-5 no-print">
                {[
                  { key: "semana", label: t("Semana") },
                  { key: "mes", label: t("Mes") },
                  { key: "anio", label: t("Año") },
                  { key: "custom", label: t("Personalizado") },
                ].map((p) => (
                  <Button
                    key={p.key}
                    variant={periodo === p.key ? "primary" : "ghost"}
                    size="sm"
                    onClick={() => setPeriodo(p.key)}
                    className="whitespace-nowrap"
                  >
                    {p.label}
                  </Button>
                ))}
                {periodo === "custom" && (
                  <>
                    <span className="text-sm text-surface-400 ml-2">{t("Desde:")}</span>
                    <Input type="date" value={customDesde} max={hoy} onChange={(e) => setCustomDesde(e.target.value)} className="w-40" />
                    <span className="text-sm text-surface-400">{t("Hasta:")}</span>
                    <Input type="date" value={customHasta} max={hoy} min={customDesde || undefined} onChange={(e) => setCustomHasta(e.target.value)} className="w-40" />
                  </>
                )}
                {periodo !== "custom" && (
                  <span className="flex items-center gap-1 ml-auto">
                    <Button variant="ghost" size="icon" onClick={() => moverPeriodo(-1)} aria-label={t("Período anterior")}>
                      <ChevronLeft size={14} />
                    </Button>
                    <Button variant="ghost" size="icon" onClick={() => moverPeriodo(1)} aria-label={t("Período siguiente")}>
                      <ChevronRight size={14} />
                    </Button>
                  </span>
                )}
              </div>
              <p className="text-sm text-surface-400 mb-6">
                {etiquetaTipoPeriodo}{nombrePeriodo ? ` — ${nombrePeriodo}` : ""}: <span className="font-mono text-surface-200">{rangoPeriodo.desde} — {rangoPeriodo.hasta}</span>
              </p>
              {loadingPeriodo ? (
                <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 animate-pulse">
                  {[1, 2, 3, 4].map((i) => (
                    <div key={i} className="h-32 bg-surface-800/50 rounded-2xl border border-surface-700" />
                  ))}
                </div>
              ) : !resPeriodo ? (
                <p className="text-center text-surface-500 text-sm py-8">{t("Elige un rango válido para ver el resumen")}</p>
              ) : (
                <>
                  <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
                    <KpiCard icon={DollarSign} label={`${t("Vendido")} (${resPeriodo.n})`} value={resPeriodo.ventas} variant="success" format="currency" size="lg" />
                    <KpiCard icon={Wallet} label={t("Egresos (gastos + mermas)")} value={resPeriodo.egresos} variant="warning" format="currency" size="lg" />
                    <KpiCard icon={TrendingUp} label={t("Ganancia bruta")} value={resPeriodo.bruta} variant="info" format="currency" size="lg" />
                    <KpiCard icon={BarChart3} label={`${t("Ganancia neta")} ${etiquetaTipoPeriodo.toLowerCase()}`} value={resPeriodo.neta} variant={resPeriodo.neta >= 0 ? "success" : "danger"} format="currency" size="lg" />
                  </div>
                  <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 mt-6">
                    <KpiCard icon={ShoppingCart} label={t("Nº ventas")} value={resPeriodo.n} variant="info" format="number" size="lg" />
                    <KpiCard icon={DollarSign} label={t("Ticket promedio")} value={resPeriodo.ticket} variant="info" format="currency" size="lg" />
                    <KpiCard icon={Banknote} label={t("Efectivo")} value={resPeriodo.efec} variant="info" format="currency" size="lg" />
                    <KpiCard icon={Smartphone} label={t("Transferencia")} value={resPeriodo.transf} variant="info" format="currency" size="lg" />
                  </div>
                  <div className="overflow-x-auto mt-8">
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <Th className="text-left">{t("Producto")}</Th>
                          <Th className="text-right">{t("Cant")}</Th>
                          <Th className="text-right">{t("Total")}</Th>
                          <Th className="text-right">{t("Ganancia")}</Th>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {resPeriodo.items.length === 0 ? (
                          <TableRow>
                            <Td colSpan={4} className="py-8 text-center text-surface-500">{t("Sin ventas en este rango")}</Td>
                          </TableRow>
                        ) : (
                          <>
                            {resPeriodo.items.slice(0, 100).map((it) => (
                              <TableRow key={it.nombre}>
                                <Td className="font-medium">{it.nombre}</Td>
                                <Td className="text-right font-mono">{fmt2(it.cantidad)}</Td>
                                <Td className="text-right font-mono text-primary-500 font-semibold">${it.total.toFixed(2)}</Td>
                                <Td className="text-right font-mono text-success-500 font-semibold">${it.ganancia.toFixed(2)}</Td>
                              </TableRow>
                            ))}
                            <TableRow className="bg-surface-800/50 border-t-2 border-surface-700 font-bold">
                              <Td>{t("Totales")}</Td>
                              <Td className="text-right font-mono">—</Td>
                              <Td className="text-right font-mono text-primary-500">${resPeriodo.ventas.toFixed(2)}</Td>
                              <Td className="text-right font-mono text-success-500">${resPeriodo.bruta.toFixed(2)}</Td>
                            </TableRow>
                          </>
                        )}
                      </TableBody>
                    </Table>
                  </div>
                  {resPeriodo.items.length > 100 && (
                    <p className="text-xs text-surface-500 mt-2">{t("Mostrando los primeros 100 productos en pantalla; el PDF incluye hasta 300.")}</p>
                  )}
                </>
              )}
            </SectionCard>

            {/* ---- Análisis global por mes ---- */}
            <SectionCard
              title={`${t("Análisis por mes")} — ${nombreNegocioSel}`}
              icon={BarChart3}
              contentClassName="p-5 sm:p-6"
              className="mt-8"
            >
              <p className="text-sm text-surface-400 mb-6">
                {t("12 meses hasta")} <span className="font-mono text-surface-200 capitalize">{mesesLista.length ? mesesLista[mesesLista.length - 1].etiqueta : ""}</span>
              </p>
              {loadingMes ? (
                <div className="animate-pulse space-y-3">
                  <div className="h-56 bg-surface-800/50 rounded-xl" />
                  <div className="h-10 bg-surface-800/50 rounded-xl" />
                </div>
              ) : mensual.length === 0 ? (
                <p className="text-center text-surface-500 text-sm py-8">{t("Sin datos mensuales")}</p>
              ) : (
                <>
                  <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 mb-8">
                    <KpiCard icon={DollarSign} label={t("Vendido (12 meses)")} value={totalesMes.ventas} variant="success" format="currency" size="lg" />
                    <KpiCard icon={Wallet} label={t("Egresos (12 meses)")} value={totalesMes.egresos} variant="warning" format="currency" size="lg" />
                    <KpiCard icon={TrendingUp} label={t("Ganancia bruta (12 meses)")} value={totalesMes.bruta} variant="info" format="currency" size="lg" />
                    <KpiCard icon={BarChart3} label={t("Ganancia neta (12 meses)")} value={totalesMes.neta} variant={totalesMes.neta >= 0 ? "success" : "danger"} format="currency" size="lg" />
                  </div>
                  <div className="h-80 mb-8 no-print">
                    <ResponsiveContainer width="100%" height="100%">
                      <ComposedChart data={mensual} margin={{ top: 5, right: 10, bottom: 5, left: 0 }}>
                        <CartesianGrid strokeDasharray="3 3" stroke="#374151" />
                        <XAxis dataKey="etiqueta" tick={{ fill: "#9ca3af", fontSize: 11 }} axisLine={{ stroke: "#374151" }} tickLine={{ stroke: "#374151" }} minTickGap={20} />
                        <YAxis tick={{ fill: "#9ca3af", fontSize: 11 }} axisLine={{ stroke: "#374151" }} tickLine={{ stroke: "#374151" }} tickFormatter={(v) => `$${fmt2(v)}`} width={70} />
                        <Tooltip
                          contentStyle={{ backgroundColor: "#0f172a", border: "1px solid #334155", borderRadius: 12 }}
                          labelStyle={{ color: "#f8fafc" }}
                          formatter={(value) => [`$${fmt2(value)}`, ""]}
                        />
                        <Legend wrapperStyle={{ paddingTop: 10 }} />
                        <Bar dataKey="ventas" name={t("Vendido")} fill="#22c55e" radius={[4, 4, 0, 0]} />
                        <Bar dataKey="egresos" name={t("Egresos")} fill="#ef4444" radius={[4, 4, 0, 0]} />
                        <Line type="monotone" dataKey="neta" name={t("Ganancia neta")} stroke="#3b82f6" strokeWidth={3} dot={false} activeDot={{ r: 5 }} />
                      </ComposedChart>
                    </ResponsiveContainer>
                  </div>
                  <div className="overflow-x-auto">
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <Th className="text-left">{t("Mes")}</Th>
                          <Th className="text-right">{t("Vendido")}</Th>
                          <Th className="text-right">{t("Egresos")}</Th>
                          <Th className="text-right">{t("G. bruta")}</Th>
                          <Th className="text-right">{t("G. neta")}</Th>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {mensual.map((m) => (
                          <TableRow key={m.mes}>
                            <Td className="font-mono text-xs capitalize">{m.etiqueta}</Td>
                            <Td className="text-right font-mono text-success-500">${m.ventas.toFixed(2)}</Td>
                            <Td className="text-right font-mono text-danger-500">${m.egresos.toFixed(2)}</Td>
                            <Td className="text-right font-mono text-surface-300">${m.bruta.toFixed(2)}</Td>
                            <Td className={`text-right font-mono font-semibold ${m.neta >= 0 ? "text-primary-500" : "text-danger-500"}`}>
                              ${m.neta.toFixed(2)}
                            </Td>
                          </TableRow>
                        ))}
                        <TableRow className="bg-surface-800/50 border-t-2 border-surface-700 font-bold">
                          <Td>{t("Total 12 meses")}</Td>
                          <Td className="text-right font-mono text-success-500">${totalesMes.ventas.toFixed(2)}</Td>
                          <Td className="text-right font-mono text-danger-500">${totalesMes.egresos.toFixed(2)}</Td>
                          <Td className="text-right font-mono text-surface-100">${totalesMes.bruta.toFixed(2)}</Td>
                          <Td className={`text-right font-mono ${totalesMes.neta >= 0 ? "text-primary-500" : "text-danger-500"}`}>
                            ${totalesMes.neta.toFixed(2)}
                          </Td>
                        </TableRow>
                      </TableBody>
                    </Table>
                  </div>
                </>
              )}
            </SectionCard>
          </div>
        </div>
      </div>
    </div>
  );
}
