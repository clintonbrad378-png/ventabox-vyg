import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FileText, Calendar, Sun, CalendarDays, Printer, Download, RefreshCw, Warehouse, Banknote, Smartphone } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { Button, SectionCard, Badge, Modal, Select } from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

const tabs = [
  { key: "day", label: "Hoy", icon: Sun },
  { key: "week", label: "Esta Semana", icon: CalendarDays },
  { key: "month", label: "Este Mes", icon: Calendar },
];

export default function Reportes() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const [periodo, setPeriodo] = useState("day");
  const [categoria, setCategoria] = useState("");
  const [categorias, setCategorias] = useState([]);
  const [almacenes, setAlmacenes] = useState([]);
  const [warehouseId, setWarehouseId] = useState("");
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(false);
  const [showPreview, setShowPreview] = useState(false);
  const cargarToken = useRef(0);

  const cargar = useCallback(async (p, cat, whId) => {
    const token = ++cargarToken.current;
    setLoading(true);
    try {
      setPeriodo(p);
      const params = { periodo: p };
      if (cat) params.categoria = cat;
      if (whId) params.warehouse_id = parseInt(whId);
      const result = await invoke("obtener_reporte", { params });
      if (token === cargarToken.current) setData(result);
    } catch (e) {
      if (token === cargarToken.current) error(String(e));
    } finally {
      if (token === cargarToken.current) setLoading(false);
    }
  }, [error]);

  useEffect(() => {
    invoke("listar_categorias").then(setCategorias).catch(() => {});
    invoke("listar_almacenes").then(setAlmacenes).catch(() => {});
  }, []);

  useEffect(() => { cargar(periodo, categoria, warehouseId); }, [cargar, periodo, categoria, warehouseId]);

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      window.print();
      setPrinting(false);
    }, 100);
  };

  function printPreview() {
    setShowPreview(true);
  }

  async function handleExportPdf() {
    if (!data?.items) return;
    setExportando(true);
    try {
      const path = await invoke("exportar_pdf", {
        input: {
          title: t("Reporte de Ventas"),
          subtitle: `${t(currentTab?.label || periodo)} — ${new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}`,
          columns: [
            { header: t("Producto"), align: "left", width: 0.3 },
            { header: t("Unidad"), align: "left", width: 0.15 },
            { header: t("Cant."), align: "right", width: 0.15 },
            { header: t("Total"), align: "right", width: 0.2 },
            { header: t("Ganancia"), align: "right", width: 0.2 },
          ],
          rows: data.items.map(item => [
            item.nombre,
            item.unidad_medida || "—",
            String(item.cantidad_vendida),
            `$${item.total_recaudado.toFixed(2)}`,
            `$${item.ganancia_neta.toFixed(2)}`,
          ]),
          footer: [t("Totales"), "", "", `$${data.total_recaudado.toFixed(2)}`, `$${data.total_ganancia.toFixed(2)}`],
        },
      });
      success(t("PDF guardado en: {ruta}", { ruta: path }));
      setShowPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportando(false);
    }
  }

  const currentTab = tabs.find(t => t.key === periodo);

  return (
    <div className="space-y-6 print-area h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <FileText size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Reportes")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Resumen de ventas por período")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={Download} onClick={printPreview} disabled={loading} className="hidden sm:inline-flex">
            {t("Imprimir / PDF")}
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={() => cargar(periodo, categoria, warehouseId)} disabled={loading} className="sm:hidden">
            {t("Actualizar")}
          </Button>
        </div>
      </div>

      <div className="flex gap-2 overflow-x-auto pb-2 sm:pb-0">
        {tabs.map((tab) => (
          <Button
            key={tab.key}
            variant={periodo === tab.key ? "primary" : "ghost"}
            size="sm"
            onClick={() => setPeriodo(tab.key)}
            disabled={loading}
            className="whitespace-nowrap"
          >
            <tab.icon size={16} strokeWidth={1.5} />
            {t(tab.label)}
          </Button>
        ))}
        <Select
          value={categoria}
          onChange={(e) => setCategoria(e.target.value)}
          options={[
            { value: "", label: t("Todas las categorías") },
            ...categorias.map((c) => ({ value: c, label: c })),
          ]}
          className="w-full sm:w-44"
        />
        <Select
          value={warehouseId}
          onChange={(e) => setWarehouseId(e.target.value)}
          options={[
            { value: "", label: t("Todos los almacenes") },
            ...almacenes.map((a) => ({ value: String(a.id), label: a.nombre })),
          ]}
          className="w-full sm:w-44"
        />
      </div>

      <SectionCard className="flex flex-col flex-1 min-h-0" contentClassName="flex-1 min-h-0 flex flex-col p-6">
        {loading ? (
          <div className="animate-pulse space-y-4">
            <div className="h-8 bg-surface-800 rounded-xl w-1/4" />
            <div className="overflow-x-auto">
              <table className="w-full">
                <thead>
                  <tr className="border-b border-surface-700">
                    <th className="h-10 bg-surface-800" />
                    <th className="h-10 bg-surface-800" />
                    <th className="h-10 bg-surface-800" />
                    <th className="h-10 bg-surface-800" />
                    <th className="h-10 bg-surface-800" />
                  </tr>
                </thead>
                <tbody>
                  {[1,2,3,4,5].map(i => (
                    <tr key={i} className="border-b border-surface-700">
                      <td className="h-12 bg-surface-800/50" />
                      <td className="h-12 bg-surface-800/50" />
                      <td className="h-12 bg-surface-800/50" />
                      <td className="h-12 bg-surface-800/50" />
                      <td className="h-12 bg-surface-800/50" />
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        ) : !data?.items?.length ? (
          <div className="text-center py-12">
            <FileText className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
            <p className="text-surface-500">{t("No hay ventas en este período")}</p>
            <p className="text-surface-600 text-sm mt-1">{t("Intenta con otro rango de fechas")}</p>
          </div>
        ) : (
          <>
            <div className="overflow-y-auto flex-1 min-h-0">
            <div className="overflow-x-auto">
              <Table>
                <TableHeader>
                  <TableRow>
                    <Th>{t("Producto")}</Th>
                    <Th>{t("Unidad")}</Th>
                    <Th className="text-right">{t("Cant. Vendida")}</Th>
                    <Th className="text-right">{t("Total Recaudado")}</Th>
                    <Th className="text-right">{t("Ganancia Neta")}</Th>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {data.items.map((item) => (
                    <TableRow key={item.nombre}>
                      <Td className="font-medium">{item.nombre}</Td>
                      <Td className="text-surface-500">{item.unidad_medida}</Td>
                      <Td className="text-right font-mono">{fmt2(item.cantidad_vendida)}</Td>
                      <Td className="text-right font-mono text-primary-500 font-semibold">${item.total_recaudado.toFixed(2)}</Td>
                      <Td className="text-right font-mono text-success-500 font-semibold">${item.ganancia_neta.toFixed(2)}</Td>
                    </TableRow>
                  ))}
                </TableBody>
                <TableBody>
                  <TableRow className="bg-surface-800/50 border-t-2 border-surface-700 font-bold text-surface-100">
                    <Td colSpan={3} className="text-right">{t("Totales")}</Td>
                    <Td className="text-right font-mono text-primary-500">${data.total_recaudado.toFixed(2)}</Td>
                    <Td className="text-right font-mono text-success-500">${data.total_ganancia.toFixed(2)}</Td>
                  </TableRow>
                </TableBody>
              </Table>
            </div>
            </div>

            <div className="mt-6 pt-6 border-t border-surface-700 grid grid-cols-1 md:grid-cols-3 gap-4 shrink-0">
              <div className="bg-surface-800/50 rounded-xl p-4 border border-surface-700">
                <p className="text-surface-500 text-xs font-medium uppercase tracking-wider">{t("Período")}</p>
                <p className="text-lg font-semibold text-surface-50 mt-1 capitalize">{t(currentTab?.label || periodo)}</p>
              </div>
              <div className="bg-primary-500/10 rounded-xl p-4 border border-primary-500/20">
                <p className="text-primary-400 text-xs font-medium uppercase tracking-wider">{t("Total Recaudado")}</p>
                <p className="text-2xl font-bold text-primary-500 mt-1">${data.total_recaudado.toFixed(2)}</p>
              </div>
              <div className="bg-success-500/10 rounded-xl p-4 border border-success-500/20">
                <p className="text-success-400 text-xs font-medium uppercase tracking-wider">{t("Ganancia Neta")}</p>
                <p className="text-2xl font-bold text-success-500 mt-1">${data.total_ganancia.toFixed(2)}</p>
              </div>
            </div>

            <div className="mt-6 pt-6 border-t border-surface-700 shrink-0">
              <h3 className="text-sm font-semibold text-surface-400 uppercase tracking-wider mb-4 flex items-center gap-2">
                <Smartphone size={16} /> {t("Resumen de Pagos")}
              </h3>
              <div className="grid grid-cols-2 md:grid-cols-3 lg:grid-cols-5 gap-4">
                <div className="bg-surface-800/50 rounded-xl p-4 border border-surface-700">
                  <p className="text-surface-500 text-xs font-medium uppercase tracking-wider">{t("Ventas")}</p>
                  <p className="text-2xl font-bold text-surface-50 mt-1">{data.pago.total_ventas}</p>
                </div>
                <div className="bg-surface-800/50 rounded-xl p-4 border border-surface-700">
                  <p className="text-surface-500 text-xs font-medium uppercase tracking-wider flex items-center gap-1">
                    <Banknote size={12} /> {t("Solo Efectivo")}
                  </p>
                  <p className="text-2xl font-bold text-surface-50 mt-1">
                    {data.pago.ventas_efectivo}
                    <span className="text-sm font-normal text-surface-500 ml-1">
                      ({data.pago.total_ventas > 0 ? ((data.pago.ventas_efectivo / data.pago.total_ventas) * 100).toFixed(0) : 0}%)
                    </span>
                  </p>
                </div>
                <div className="bg-surface-800/50 rounded-xl p-4 border border-surface-700">
                  <p className="text-surface-500 text-xs font-medium uppercase tracking-wider flex items-center gap-1">
                    <Smartphone size={12} /> {t("Mixto / Transferencia")}
                  </p>
                  <p className="text-2xl font-bold text-surface-50 mt-1">
                    {data.pago.ventas_mixto}
                    <span className="text-sm font-normal text-surface-500 ml-1">
                      ({data.pago.total_ventas > 0 ? ((data.pago.ventas_mixto / data.pago.total_ventas) * 100).toFixed(0) : 0}%)
                    </span>
                  </p>
                </div>
                <div className="bg-primary-500/5 rounded-xl p-4 border border-primary-500/20">
                  <p className="text-primary-400 text-xs font-medium uppercase tracking-wider">{t("Total Transferido")}</p>
                  <p className="text-xl font-bold text-primary-500 mt-1">${data.pago.total_transferido.toFixed(2)}</p>
                </div>
                <div className="bg-warning-500/5 rounded-xl p-4 border border-warning-500/20">
                  <p className="text-warning-400 text-xs font-medium uppercase tracking-wider">{t("Total Efectivo")}</p>
                  <p className="text-xl font-bold text-warning-500 mt-1">${data.pago.total_efectivo_cobrado.toFixed(2)}</p>
                </div>
              </div>
            </div>
          </>
        )}
      </SectionCard>
      <Modal
        isOpen={showPreview}
        onClose={() => setShowPreview(false)}
        title={t("Vista previa - {periodo}", { periodo: t(currentTab?.label || periodo) })}
        size="xl"
      >
        {data && (
          <div className="print-area">
            <div className="mb-6 text-center">
              <h2 className="text-xl font-bold text-surface-50">{t("Reporte de Ventas")}</h2>
              <p className="text-surface-400 text-sm capitalize">{t(currentTab?.label || periodo)}</p>
            </div>
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-surface-700">
                  <th className="text-left py-2 text-surface-400 font-medium">{t("Producto")}</th>
                  <th className="text-left py-2 text-surface-400 font-medium">{t("Unidad")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Cant.")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Total")}</th>
                  <th className="text-right py-2 text-surface-400 font-medium">{t("Ganancia")}</th>
                </tr>
              </thead>
              <tbody>
                {data.items.map((item) => (
                  <tr key={item.nombre} className="border-b border-surface-700/50">
                    <td className="py-2 text-surface-50">{item.nombre}</td>
                    <td className="py-2 text-surface-500">{item.unidad_medida}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad_vendida)}</td>
                    <td className="py-2 text-right text-primary-500 font-mono">${item.total_recaudado.toFixed(2)}</td>
                    <td className="py-2 text-right text-success-500 font-mono">${item.ganancia_neta.toFixed(2)}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Totales")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${data.total_recaudado.toFixed(2)}</td>
                  <td className="py-3 text-right text-success-500 font-mono">${data.total_ganancia.toFixed(2)}</td>
                </tr>
              </tfoot>
            </table>
            <div className="mt-6 pt-4 border-t border-surface-700">
              <h3 className="text-sm font-semibold text-surface-400 uppercase tracking-wider mb-3">{t("Resumen de Pagos")}</h3>
              <div className="grid grid-cols-5 gap-4 text-center">
                <div>
                  <p className="text-xs text-surface-500 uppercase">{t("Ventas")}</p>
                  <p className="text-lg font-bold text-surface-50">{data.pago.total_ventas}</p>
                </div>
                <div>
                  <p className="text-xs text-surface-500 uppercase">{t("Efectivo")}</p>
                  <p className="text-lg font-bold text-surface-50">{data.pago.ventas_efectivo} ({data.pago.total_ventas > 0 ? ((data.pago.ventas_efectivo / data.pago.total_ventas) * 100).toFixed(0) : 0}%)</p>
                </div>
                <div>
                  <p className="text-xs text-surface-500 uppercase">{t("Transferencia")}</p>
                  <p className="text-lg font-bold text-surface-50">{data.pago.ventas_mixto} ({data.pago.total_ventas > 0 ? ((data.pago.ventas_mixto / data.pago.total_ventas) * 100).toFixed(0) : 0}%)</p>
                </div>
                <div>
                  <p className="text-xs text-surface-500 uppercase">{t("Total Transferido")}</p>
                  <p className="text-lg font-bold text-primary-500">${data.pago.total_transferido.toFixed(2)}</p>
                </div>
                <div>
                  <p className="text-xs text-surface-500 uppercase">{t("Total Efectivo")}</p>
                  <p className="text-lg font-bold text-surface-50">${data.pago.total_efectivo_cobrado.toFixed(2)}</p>
                </div>
              </div>
            </div>
          </div>
        )}
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPreview(false)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={handleExportPdf} isLoading={exportando}>
            {exportando ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}