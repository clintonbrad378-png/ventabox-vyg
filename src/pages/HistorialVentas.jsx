import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { BarChart3, ChevronDown, Trash2, RefreshCw, Printer, Download, Undo2, Clock, CheckCircle, Filter, FileSpreadsheet } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { useAuth } from "../context/AuthContext";
import { fmt2 } from "../utils/numbers";
import { Button, SectionCard, Badge, Modal, Select, Input, PageHeader, EmptyState } from "../components/ui";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import { imprimirTicketSistema } from "../utils/ticketPrint";
import { etiquetaMetodo } from "../utils/pagos";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

export default function HistorialVentas() {
  const { success, error, warning } = useToast();
  const { t, lang } = useLang();
  const { modo } = useAuth();
  const [dias, setDias] = useState([]);
  const [expandido, setExpandido] = useState(null);
  const [ventasDia, setVentasDia] = useState([]);
  const [loading, setLoading] = useState(true);
  const [expanding, setExpanding] = useState(null);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [showSalePrint, setShowSalePrint] = useState(null);
  const [showDayPrint, setShowDayPrint] = useState(null);
  const [printing, setPrinting] = useState(false);
  const [exportandoGeneral, setExportandoGeneral] = useState(null); // "pdf" | "excel" | null
  const [exportandoVenta, setExportandoVenta] = useState(null);
  const [exportandoDia, setExportandoDia] = useState(null);
  const [ventasPorDia, setVentasPorDia] = useState({});
  const [businessName, setBusinessName] = useState("VentaBox Inventario");
  const [filtroEstado, setFiltroEstado] = useState("todos"); // todos, completada, pendiente
  const cargaToken = useRef(0);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setDias(await invoke("listar_resumen_dias"));
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  useEffect(() => {
    invoke("get_business_name").then(v => { if (v) setBusinessName(v); }).catch(() => {});
  }, []);

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Vista general del historial: hoja grande (A4).
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  const imprimirTicketVenta = async (venta) => {
    setPrinting(true);
    try {
      const r = await imprimirTicketSistema({
        negocio: businessName,
        id: venta.id,
        fecha: venta.created_at,
        dependiente: venta.dependiente,
        modo_pago: venta.modo_pago,
        monto_transferencia: venta.monto_transferencia,
        monto_efectivo: venta.monto_efectivo,
        metodo_pago: venta.metodo_pago || null,
        referencia_pago: venta.referencia_pago || null,
        comision_pago: venta.comision_pago ?? 0,
        moneda_pago: venta.moneda_pago || null,
        tasa_cambio: venta.tasa_cambio ?? 0,
        monto_moneda_extranjera: venta.monto_moneda_extranjera ?? 0,
        items: (venta.items || []).map((i) => ({
          nombre: i.nombre,
          cantidad: i.cantidad,
          precio_unitario: i.precio_unitario,
          subtotal: i.subtotal,
        })),
        total: venta.total,
      });
      if (r?.via === "escpos") {
        setShowSalePrint(null);
        success(t("Ticket enviado a la impresora"));
      }
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setPrinting(false);
    }
  };

  const imprimirTicketDia = async (dia) => {
    setPrinting(true);
    try {
      const ventas = ventasPorDia[dia.fecha] || [];
      const items = [];
      for (const v of ventas) {
        for (const item of v.items || []) {
          items.push({
            nombre: item.nombre,
            cantidad: item.cantidad,
            precio_unitario: item.precio_unitario,
            subtotal: item.subtotal,
          });
        }
      }
      const r = await imprimirTicketSistema({
        negocio: businessName,
        fecha: `${t("Resumen de ventas")}: ${dia.fecha}`,
        items,
        total: dia.total_ventas,
      });
      if (r?.via === "escpos") {
        setShowDayPrint(null);
        success(t("Ticket enviado a la impresora"));
      }
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setPrinting(false);
    }
  };

  async function printPreview() {
    const token = ++cargaToken.current;
    setShowPrintPreview(true);
    try {
      const entries = await Promise.all(
        dias.map(async (d) => {
          const ventas = await invoke("listar_ventas_del_dia", { fecha: d.fecha });
          return [d.fecha, ventas];
        })
      );
      if (token !== cargaToken.current) return;
      setVentasPorDia(Object.fromEntries(entries));
    } catch (e) {
      if (token !== cargaToken.current) return;
      error(String(e));
      setShowPrintPreview(false);
    }
  }

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadGeneral(ventasMap) {
    const rows = [];
    let totalGeneral = 0;
    for (const d of dias) {
      const ventas = ventasMap[d.fecha] || [];
      for (const v of ventas) {
        for (const item of v.items || []) {
          rows.push([
            d.fecha,
            item.nombre,
            fmt2(item.cantidad),
            `$${item.precio_unitario.toFixed(2)}`,
            `$${item.precio_costo.toFixed(2)}`,
            `$${(item.ganancia || 0).toFixed(2)}`,
            `$${item.subtotal.toFixed(2)}`,
          ]);
          totalGeneral += item.subtotal || 0;
        }
      }
    }
    return {
      title: t("Historial de Ventas"),
      subtitle: new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
      columns: [
        { header: t("Fecha"), align: "left", width: 0.18 },
        { header: t("Producto"), align: "left", width: 0.26 },
        { header: t("Cant"), align: "right", width: 0.1 },
        { header: t("P/Vta"), align: "right", width: 0.12 },
        { header: t("P/Costo"), align: "right", width: 0.12 },
        { header: t("Ganancia"), align: "right", width: 0.1 },
        { header: t("Subtotal"), align: "right", width: 0.12 },
      ],
      rows,
      footer: [t("Total General"), "", "", "", "", "", `$${totalGeneral.toFixed(2)}`],
    };
  }

  async function handleExportGeneral(formato) {
    if (exportandoGeneral) return;
    setExportandoGeneral(formato);
    try {
      const entries = await Promise.all(
        dias.map(async (d) => {
          const ventas = await invoke("listar_ventas_del_dia", { fecha: d.fecha });
          return [d.fecha, ventas];
        })
      );
      const path = await exportarDocumento(formato, construirPayloadGeneral(Object.fromEntries(entries)));
      success(t(claveGuardado(formato), { ruta: path }));
      setShowPrintPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoGeneral(null);
    }
  }

  function construirPayloadVenta(venta) {
    return {
      title: t("Venta #{id}", { id: venta.id }),
      subtitle: `${venta.created_at}${venta.dependiente ? ` — ${t("Dependiente: {nombre}", { nombre: venta.dependiente })}` : ""}`,
      columns: [
        { header: t("Producto"), align: "left", width: 0.35 },
        { header: t("Cant"), align: "right", width: 0.15 },
        { header: t("P/Vta"), align: "right", width: 0.2 },
        { header: t("Subtotal"), align: "right", width: 0.3 },
      ],
      rows: (venta.items || []).map(item => [
        item.nombre,
        fmt2(item.cantidad),
        `$${item.precio_unitario.toFixed(2)}`,
        `$${item.subtotal.toFixed(2)}`,
      ]),
      footer: ["", "", t("Total"), `$${venta.total.toFixed(2)}`],
    };
  }

  async function handleExportVenta(formato, venta) {
    if (!venta || exportandoVenta) return;
    setExportandoVenta(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadVenta(venta));
      success(t(claveGuardado(formato), { ruta: path }));
      setShowSalePrint(null);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoVenta(null);
    }
  }

  function construirPayloadDia(dia, ventas) {
    const rows = [];
    for (const v of ventas) {
      for (const item of v.items || []) {
        rows.push([
          item.nombre,
          fmt2(item.cantidad),
          `$${item.precio_unitario.toFixed(2)}`,
          `$${item.subtotal.toFixed(2)}`,
        ]);
      }
    }
    return {
      title: t("Ventas del {fecha}", { fecha: dia.fecha }),
      subtitle: `${t("{n} venta(s)", { n: dia.cantidad_transacciones })} — ${t("Total")}: $${dia.total_ventas.toFixed(2)}`,
      columns: [
        { header: t("Producto"), align: "left", width: 0.35 },
        { header: t("Cant"), align: "right", width: 0.15 },
        { header: t("P/Vta"), align: "right", width: 0.2 },
        { header: t("Subtotal"), align: "right", width: 0.3 },
      ],
      rows,
      footer: ["", "", t("Total"), `$${dia.total_ventas.toFixed(2)}`],
    };
  }

  async function handleExportDia(formato, dia) {
    if (!dia || exportandoDia) return;
    setExportandoDia(formato);
    try {
      const ventas = await invoke("listar_ventas_del_dia", { fecha: dia.fecha });
      const path = await exportarDocumento(formato, construirPayloadDia(dia, ventas));
      success(t(claveGuardado(formato), { ruta: path }));
      setShowDayPrint(null);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoDia(null);
    }
  }

  async function toggleDia(fecha) {
    if (expanding) return;
    if (expandido === fecha) {
      setExpanding(fecha);
      setTimeout(() => { setExpandido(null); setVentasDia([]); setExpanding(null); }, 150);
      return;
    }
    setExpanding(fecha);
    try {
      const v = await invoke("listar_ventas_del_dia", { fecha });
      setVentasDia(v);
      setExpandido(fecha);
    } catch (e) {
      error(String(e));
    } finally {
      setExpanding(null);
    }
  }

  const getVentasFiltradas = () => {
    if (filtroEstado === "todos") return ventasDia;
    return ventasDia.filter(v => (v.estado || "completada") === filtroEstado);
  };

  const getEstadoBadge = (estado) => {
    if (estado === "pendiente") {
      return <Badge variant="warning" size="sm" className="text-[10px] flex items-center gap-1"><Clock size={8} /> {t("Pendiente")}</Badge>;
    }
    return <Badge variant="success" size="sm" className="text-[10px] flex items-center gap-1"><CheckCircle size={8} /> {t("Completada")}</Badge>;
  };

  async function deshacerVenta(v) {
    if (!confirm(t("¿Deshacer la venta #{id}? Se restaurará el stock de tienda y se retirarán {monto} de la caja.", { id: v.id, monto: `$${v.total.toFixed(2)}` }))) return;
    try {
      const res = await invoke("deshacer_venta", { saleId: v.id });
      if (/aviso/i.test(String(res))) {
        warning(res, 6000);
      } else {
        success(res);
      }
      setExpandido(null);
      setVentasDia([]);
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <BarChart3 size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Historial de Ventas")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Ventas agrupadas por día con detalle de transacciones")}</p>
        </div>
        <div className="flex gap-2 items-center">
          <Select
            value={filtroEstado}
            onChange={(e) => setFiltroEstado(e.target.value)}
            options={[
              { value: "todos", label: t("Todos") },
              { value: "completada", label: t("Completadas") },
              { value: "pendiente", label: t("Pendientes (Crédito)") },
            ]}
            className="w-48"
          />
          <Button variant="outline" icon={Printer} onClick={printPreview} disabled={loading}>
            {t("Imprimir / PDF")}
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="outline" icon={Trash2} onClick={async () => {
            if (!confirm(t("¿Eliminar todo el historial de ventas? Esta acción no se puede deshacer. El stock NO se restaurará."))) return;
            try {
              const res = await invoke("limpiar_historial_ventas");
              success(res);
              setExpandido(null);
              setVentasDia([]);
              cargar();
            } catch (e) { error(String(e)); }
          }}>
            {t("Limpiar")}
          </Button>
        </div>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto">
        <div className="space-y-4">
        {loading ? (
          <div className="space-y-4">
            {[1,2,3].map(i => (
              <div key={i} className="animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50 p-5" />
            ))}
          </div>
        ) : dias.length === 0 ? (
          <SectionCard>
            <div className="text-center py-12">
              <BarChart3 className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
              <p className="text-surface-500">{t("No hay ventas registradas")}</p>
            </div>
          </SectionCard>
        ) : (
          dias.map((d) => (
            <SectionCard key={d.fecha} className="overflow-hidden">
              <button
                onClick={() => toggleDia(d.fecha)}
                className="w-full flex items-center justify-between p-5 hover:bg-surface-800/50 transition-colors"
                disabled={expanding === d.fecha}
              >
                <div className="flex items-center gap-4">
                  <span className="text-primary-500 text-lg font-bold">{d.fecha}</span>
                  <span className="text-surface-500 text-sm">{t("{n} venta(s)", { n: d.cantidad_transacciones })}</span>
                </div>
                <div className="flex items-center gap-3">
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={Printer}
                    onClick={async (e) => { e.stopPropagation(); const token = ++cargaToken.current; try { const v = await invoke("listar_ventas_del_dia", { fecha: d.fecha }); if (token === cargaToken.current) { setVentasPorDia(prev => ({ ...prev, [d.fecha]: v })); setShowDayPrint(d); } } catch (e) { error(String(e)); } }}
                    aria-label={t("Imprimir día")}
                  >
                    {t("Imprimir")}
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={Download}
                    onClick={(e) => { e.stopPropagation(); handleExportDia("pdf", d); }}
                    aria-label={t("Exportar día PDF")}
                    isLoading={exportandoDia === "pdf"}
                    disabled={exportandoDia !== null}
                  >
                    PDF
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    icon={FileSpreadsheet}
                    onClick={(e) => { e.stopPropagation(); handleExportDia("excel", d); }}
                    aria-label={t("Exportar día Excel")}
                    isLoading={exportandoDia === "excel"}
                    disabled={exportandoDia !== null}
                  >
                    Excel
                  </Button>
                  <span className="text-primary-500 font-bold font-mono text-lg">${d.total_ventas.toFixed(2)}</span>
                  <ChevronDown
                    size={16}
                    strokeWidth={1.5}
                    className={`text-surface-500 transition-transform ${expandido === d.fecha ? "rotate-180" : ""}`}
                  />
                </div>
              </button>

              {expandido === d.fecha && (
                <div className="border-t border-surface-700 px-5 py-4 animate-fade-in">
                  <div className="space-y-3">
                    {getVentasFiltradas().map((v) => (
                      <div key={v.id} className="bg-surface-800/50 rounded-xl p-4 border border-surface-700/50">
                          <div className="flex items-center justify-between mb-2">
                            <div className="flex items-center gap-2">
                              <span className="text-primary-500 font-semibold">{t("Venta #{id}", { id: v.id })}</span>
                              {getEstadoBadge(v.estado || "completada")}
                              {v.modo_pago === "mixto" && (
                                <Badge variant="warning" size="sm" className="text-[10px]">
                                  {v.metodo_pago && v.metodo_pago !== "efectivo"
                                    ? t(etiquetaMetodo(v.metodo_pago) || "Mixto")
                                    : t("Mixto")}
                                </Badge>
                              )}
                              {v.dependiente && (
                                <span className="text-surface-500 text-xs ml-1">{t("Dependiente: {nombre}", { nombre: v.dependiente })}</span>
                              )}
                            </div>
                          <div className="flex items-center gap-2">
                            <Button
                              variant="ghost"
                              size="sm"
                              icon={Printer}
                              onClick={() => setShowSalePrint(v)}
                              aria-label={t("Imprimir venta")}
                            >
                              {t("Imprimir")}
                            </Button>
                            <Button
                              variant="ghost"
                              size="sm"
                              icon={Download}
                              onClick={() => handleExportVenta("pdf", v)}
                              aria-label={t("Exportar venta PDF")}
                              isLoading={exportandoVenta === "pdf"}
                              disabled={exportandoVenta !== null}
                            >
                              PDF
                            </Button>
                            <Button
                              variant="ghost"
                              size="sm"
                              icon={FileSpreadsheet}
                              onClick={() => handleExportVenta("excel", v)}
                              aria-label={t("Exportar venta Excel")}
                              isLoading={exportandoVenta === "excel"}
                              disabled={exportandoVenta !== null}
                            >
                              Excel
                            </Button>
                            {modo === "gerente" && (
                              <Button
                                variant="ghost"
                                size="sm"
                                icon={Undo2}
                                onClick={() => deshacerVenta(v)}
                                aria-label={t("Deshacer venta")}
                                className="text-danger-500 hover:bg-danger-500/10 hover:text-danger-400"
                              >
                                {t("Deshacer venta")}
                              </Button>
                            )}
                            <div className="text-right ml-4">
                              <span className="text-surface-500 text-xs block">{v.created_at}</span>
                              <span className="text-primary-500 font-bold font-mono">${v.total.toFixed(2)}</span>
                            </div>
                          </div>
                        </div>
                        {v.modo_pago === "mixto" && (
                          <div className="text-xs text-surface-400 mb-2 flex flex-wrap gap-x-4 gap-y-1">
                            {(v.monto_transferencia ?? 0) > 0 && (
                              <span>{t("Transferencia: {monto} MN", { monto: `$${(v.monto_transferencia ?? 0).toFixed(2)}` })}</span>
                            )}
                            {(v.monto_efectivo ?? 0) > 0 && (
                              <span>{t("Efectivo: {monto} MN", { monto: `$${(v.monto_efectivo ?? 0).toFixed(2)}` })}</span>
                            )}
                            {v.metodo_pago && v.metodo_pago !== "efectivo" && v.metodo_pago !== "transferencia" && (
                              <span>{t("Método:")} {t(etiquetaMetodo(v.metodo_pago) || "Transferencia")}</span>
                            )}
                            {v.referencia_pago && (
                              <span>{t("Referencia:")} <span className="font-mono text-surface-300">{v.referencia_pago}</span></span>
                            )}
                            {(v.comision_pago ?? 0) > 0.005 && (
                              <span>{t("Comisión:")} ${fmt2(v.comision_pago)}</span>
                            )}
                            {(v.monto_moneda_extranjera ?? 0) > 0.005 && (
                              <span>{t("Equivale a:")} ${fmt2(v.monto_moneda_extranjera)} {v.moneda_pago}</span>
                            )}
                          </div>
                        )}
                        <div className="overflow-x-auto">
                          <Table>
                            <TableHeader>
                              <TableRow>
                                <Th className="text-left">{t("Producto")}</Th>
                                <Th className="text-right">{t("Cant")}</Th>
                                <Th className="text-right">{t("P/Vta")}</Th>
                                <Th className="text-right">{t("P/Costo")}</Th>
                                <Th className="text-right">{t("Ganancia")}</Th>
                                <Th className="text-right">{t("Subtotal")}</Th>
                              </TableRow>
                            </TableHeader>
                            <TableBody>
                              {v.items.map((item) => (
                                <TableRow key={item.id}>
                                  <Td>{item.nombre}</Td>
                                  <Td className="text-right font-mono">{fmt2(item.cantidad)}</Td>
                                  <Td className="text-right font-mono">${item.precio_unitario.toFixed(2)}</Td>
                                  <Td className="text-right font-mono">${item.precio_costo.toFixed(2)}</Td>
                                  <Td className="text-right font-mono text-success-500 font-semibold">${(item.ganancia || 0).toFixed(2)}</Td>
                                  <Td className="text-right font-mono text-primary-500">${item.subtotal.toFixed(2)}</Td>
                                </TableRow>
                              ))}
                            </TableBody>
                          </Table>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </SectionCard>
          ))
        )}
        </div>
      </div>

      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — Historial de Ventas")}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Historial de Ventas")}</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}</p>
          </div>
          {dias.map((d) => {
            const ventas = ventasPorDia[d.fecha] || [];
            return (
              <div key={d.fecha} className="mb-6">
                <div className="flex items-center justify-between mb-3 pb-2 border-b border-surface-700">
                  <div className="flex items-center gap-3">
                    <span className="text-primary-500 font-bold">{d.fecha}</span>
                    <span className="text-surface-500 text-sm">{t("{n} venta(s)", { n: d.cantidad_transacciones })}</span>
                  </div>
                  <span className="text-primary-500 font-bold font-mono">${d.total_ventas.toFixed(2)}</span>
                </div>
                {ventas.length === 0 ? (
                  <p className="text-surface-500 text-sm">{t("Cargando...")}</p>
                ) : (
                  ventas.map((v) => (
                    <div key={v.id} className="mb-4 p-4 border border-surface-700/50 rounded-xl">
                      <div className="flex items-center justify-between mb-2">
                        <div className="flex items-center gap-2">
                          <span className="text-primary-500 font-semibold">{t("Venta #{id}", { id: v.id })}</span>
                          {v.modo_pago === "mixto" && (
                            <span className="text-[10px] px-1.5 py-0.5 rounded bg-warning-500/20 text-warning-400 font-medium">
                              {v.metodo_pago && v.metodo_pago !== "efectivo"
                                ? t(etiquetaMetodo(v.metodo_pago) || "Mixto")
                                : t("Mixto")}
                            </span>
                          )}
                          {v.estado === "pendiente" && (
                            <span className="text-[10px] px-1.5 py-0.5 rounded bg-warning-500/20 text-warning-400 font-medium flex items-center gap-1"><Clock size={8} /> {t("Pendiente")}</span>
                          )}
                          {v.estado === "completada" && (
                            <span className="text-[10px] px-1.5 py-0.5 rounded bg-success-500/20 text-success-400 font-medium flex items-center gap-1"><CheckCircle size={8} /> {t("Completada")}</span>
                          )}
                          {v.dependiente && (
                            <span className="text-surface-500 text-xs ml-1">{t("Dependiente: {nombre}", { nombre: v.dependiente })}</span>
                          )}
                        </div>
                        <div className="text-right">
                          <span className="text-surface-500 text-xs block">{v.created_at}</span>
                          <span className="text-primary-500 font-bold font-mono">${v.total.toFixed(2)}</span>
                        </div>
                      </div>
                      {v.modo_pago === "mixto" && (
                        <div className="text-xs text-surface-400 mb-2 flex flex-wrap gap-x-4 gap-y-1">
                          {(v.monto_transferencia ?? 0) > 0 && (
                            <span>{t("Transferencia: {monto} MN", { monto: `$${(v.monto_transferencia ?? 0).toFixed(2)}` })}</span>
                          )}
                          {(v.monto_efectivo ?? 0) > 0 && (
                            <span>{t("Efectivo: {monto} MN", { monto: `$${(v.monto_efectivo ?? 0).toFixed(2)}` })}</span>
                          )}
                          {v.metodo_pago && v.metodo_pago !== "efectivo" && v.metodo_pago !== "transferencia" && (
                            <span>{t("Método:")} {t(etiquetaMetodo(v.metodo_pago) || "Transferencia")}</span>
                          )}
                          {v.referencia_pago && (
                            <span>{t("Referencia:")} <span className="font-mono text-surface-300">{v.referencia_pago}</span></span>
                          )}
                          {(v.comision_pago ?? 0) > 0.005 && (
                            <span>{t("Comisión:")} ${fmt2(v.comision_pago)}</span>
                          )}
                          {(v.monto_moneda_extranjera ?? 0) > 0.005 && (
                            <span>{t("Equivale a:")} ${fmt2(v.monto_moneda_extranjera)} {v.moneda_pago}</span>
                          )}
                        </div>
                      )}
                      <table className="w-full text-sm">
                        <thead>
                          <tr className="border-b border-surface-700">
                            <th className="text-left py-1 text-surface-400 font-medium">{t("Producto")}</th>
                            <th className="text-right py-1 text-surface-400 font-medium">{t("Cant")}</th>
                            <th className="text-right py-1 text-surface-400 font-medium">{t("P/Vta")}</th>
                            <th className="text-right py-1 text-surface-400 font-medium">{t("P/Costo")}</th>
                            <th className="text-right py-1 text-surface-400 font-medium">{t("Ganancia")}</th>
                            <th className="text-right py-1 text-surface-400 font-medium">{t("Subtotal")}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {v.items.map((item) => (
                            <tr key={item.id} className="border-b border-surface-700/50">
                              <td className="py-1 text-surface-50">{item.nombre}</td>
                              <td className="py-1 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                              <td className="py-1 text-right text-surface-300 font-mono">${item.precio_unitario.toFixed(2)}</td>
                              <td className="py-1 text-right text-surface-500 font-mono">${item.precio_costo.toFixed(2)}</td>
                              <td className="py-1 text-right text-success-500 font-mono">${(item.ganancia || 0).toFixed(2)}</td>
                              <td className="py-1 text-right text-primary-500 font-mono">${item.subtotal.toFixed(2)}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  ))
                )}
              </div>
            );
          })}
          <div className="border-t-2 border-surface-700 pt-3 text-right">
            <span className="text-surface-50 font-bold text-lg">
              {t("Total General")}: ${dias.reduce((s, d) => s + d.total_ventas, 0).toFixed(2)}
            </span>
          </div>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPrintPreview(false)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={() => handleExportGeneral("pdf")} isLoading={exportandoGeneral === "pdf"} disabled={exportandoGeneral !== null}>
            {exportandoGeneral === "pdf" ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportGeneral("excel")} isLoading={exportandoGeneral === "excel"} disabled={exportandoGeneral !== null}>
            {exportandoGeneral === "excel" ? t("Generando...") : t("Exportar Excel")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      <Modal
        isOpen={!!showSalePrint}
        onClose={() => setShowSalePrint(null)}
        title={t("Venta #{id}", { id: showSalePrint?.id || "" })}
        size="md"
      >
        {showSalePrint && (
          <div className="print-area-factura">
            <div className="text-center mb-6">
              <h2 className="text-xl font-bold text-surface-50">{businessName}</h2>
              <p className="text-surface-400 text-sm">{showSalePrint.created_at}</p>
              <p className="text-primary-500 font-bold mt-1">{t("Venta #{id}", { id: showSalePrint.id })}</p>
              {showSalePrint.dependiente && (
                <p className="text-surface-500 text-xs">{t("Dependiente: {nombre}", { nombre: showSalePrint.dependiente })}</p>
              )}
              {showSalePrint.estado === "pendiente" && (
                <p className="text-warning-400 text-xs font-medium flex items-center justify-center gap-1 mt-1"><Clock size={10} /> {t("Venta a Crédito - Pendiente de Cobro")}</p>
              )}
              {showSalePrint.estado === "completada" && (
                <p className="text-success-400 text-xs font-medium flex items-center justify-center gap-1 mt-1"><CheckCircle size={10} /> {t("Completada")}</p>
              )}
              {(showSalePrint.monto_transferencia > 0 || showSalePrint.monto_efectivo > 0) && (
                <div className="mt-2 text-xs space-y-0.5">
                  {showSalePrint.modo_pago === "mixto" && (
                    <p className="text-warning-400 font-medium">{t("Pago mixto")}</p>
                  )}
                  {showSalePrint.metodo_pago && showSalePrint.metodo_pago !== "efectivo" && (
                    <p className="text-surface-300">{t("Método:")} {t(etiquetaMetodo(showSalePrint.metodo_pago) || "Transferencia")}</p>
                  )}
                  {showSalePrint.monto_transferencia > 0 && (
                    <p className="text-surface-400">{t("Transferencia: {monto} MN", { monto: `$${(showSalePrint.monto_transferencia ?? 0).toFixed(2)}` })}</p>
                  )}
                  {showSalePrint.monto_efectivo > 0 && (
                    <p className="text-surface-400">{t("Efectivo: {monto} MN", { monto: `$${(showSalePrint.monto_efectivo ?? 0).toFixed(2)}` })}</p>
                  )}
                  {showSalePrint.referencia_pago && (
                    <p className="text-surface-400">{t("Referencia:")} <span className="font-mono">{showSalePrint.referencia_pago}</span></p>
                  )}
                  {(showSalePrint.monto_moneda_extranjera ?? 0) > 0.005 && (
                    <p className="text-surface-400">{t("Equivale a:")} ${fmt2(showSalePrint.monto_moneda_extranjera)} {showSalePrint.moneda_pago}</p>
                  )}
                  {(showSalePrint.comision_pago ?? 0) > 0.005 && (
                    <p className="text-surface-400">{t("Comisión:")} ${fmt2(showSalePrint.comision_pago)}</p>
                  )}
                </div>
              )}
            </div>
            <table className="w-full text-sm mb-4">
              <thead>
                <tr className="border-b border-surface-700">
                  <th className="text-left py-2 text-surface-400 font-medium">{t("Producto")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Cant")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Precio")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Subtotal")}</th>
                </tr>
              </thead>
              <tbody>
                {(showSalePrint.items || []).map((item) => (
                  <tr key={item.id} className="border-b border-surface-700/50">
                    <td className="py-2 text-surface-50">{item.nombre}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">${item.precio_unitario.toFixed(2)}</td>
                    <td className="py-2 text-right text-primary-500 font-mono">${item.subtotal.toFixed(2)}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Total")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${showSalePrint.total.toFixed(2)}</td>
                </tr>
              </tfoot>
            </table>
          </div>
        )}
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700 no-print">
          <Button variant="secondary" onClick={() => setShowSalePrint(null)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={() => handleExportVenta("pdf", showSalePrint)} isLoading={exportandoVenta === "pdf"} disabled={exportandoVenta !== null}>
            {exportandoVenta === "pdf" ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportVenta("excel", showSalePrint)} isLoading={exportandoVenta === "excel"} disabled={exportandoVenta !== null}>
            {exportandoVenta === "excel" ? t("Generando...") : t("Exportar Excel")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={() => imprimirTicketVenta(showSalePrint)} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      <Modal
        isOpen={!!showDayPrint}
        onClose={() => setShowDayPrint(null)}
        title={t("Ventas del {fecha}", { fecha: showDayPrint?.fecha || "" })}
        size="lg"
      >
        {showDayPrint && (
          <div className="print-area-factura">
            <div className="text-center mb-6">
              <h2 className="text-xl font-bold text-surface-50">{businessName}</h2>
              <p className="text-surface-400 text-sm">{t("Resumen de ventas — {fecha}", { fecha: showDayPrint.fecha })}</p>
              <p className="text-surface-500 text-xs mt-1">{t("{n} venta(s)", { n: showDayPrint.cantidad_transacciones })}</p>
            </div>
            <table className="w-full text-sm mb-4">
              <thead>
                <tr className="border-b border-surface-700">
                  <th className="text-left py-2 text-surface-400 font-medium">{t("Producto")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Cant")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Precio")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Subtotal")}</th>
                </tr>
              </thead>
              <tbody>
                {(ventasPorDia[showDayPrint.fecha] || []).map((v) =>
                  (v.items || []).map((item) => (
                    <tr key={item.id} className="border-b border-surface-700/50">
                      <td className="py-2 text-surface-50">{item.nombre}</td>
                      <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                      <td className="py-2 text-right text-surface-300 font-mono">${item.precio_unitario.toFixed(2)}</td>
                      <td className="py-2 text-right text-primary-500 font-mono">${item.subtotal.toFixed(2)}</td>
                    </tr>
                  ))
                )}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Total")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${showDayPrint.total_ventas.toFixed(2)}</td>
                </tr>
              </tfoot>
            </table>
          </div>
        )}
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700 no-print">
          <Button variant="secondary" onClick={() => setShowDayPrint(null)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={() => handleExportDia("pdf", showDayPrint)} isLoading={exportandoDia === "pdf"} disabled={exportandoDia !== null}>
            {exportandoDia === "pdf" ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportDia("excel", showDayPrint)} isLoading={exportandoDia === "excel"} disabled={exportandoDia !== null}>
            {exportandoDia === "excel" ? t("Generando...") : t("Exportar Excel")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={() => imprimirTicketDia(showDayPrint)} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
