import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { BarChart3, ChevronDown, Trash2, RefreshCw, Printer, Download } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { Button, SectionCard, Badge, Modal } from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

export default function HistorialVentas() {
  const { success, error } = useToast();
  const [dias, setDias] = useState([]);
  const [expandido, setExpandido] = useState(null);
  const [ventasDia, setVentasDia] = useState([]);
  const [loading, setLoading] = useState(true);
  const [expanding, setExpanding] = useState(null);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(false);
  const [ventasPorDia, setVentasPorDia] = useState({});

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

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      window.print();
      setPrinting(false);
    }, 100);
  };

  async function printPreview() {
    setShowPrintPreview(true);
    try {
      const entries = await Promise.all(
        dias.map(async (d) => {
          const ventas = await invoke("listar_ventas_del_dia", { fecha: d.fecha });
          return [d.fecha, ventas];
        })
      );
      setVentasPorDia(Object.fromEntries(entries));
    } catch (e) {
      error(String(e));
    }
  }

  async function handleExportPdf() {
    setExportando(true);
    try {
      const entries = await Promise.all(
        dias.map(async (d) => {
          const ventas = await invoke("listar_ventas_del_dia", { fecha: d.fecha });
          return [d.fecha, ventas];
        })
      );
      const ventasMap = Object.fromEntries(entries);

      const rows = [];
      let totalGeneral = 0;
      for (const d of dias) {
        const ventas = ventasMap[d.fecha] || [];
        for (const v of ventas) {
          for (const item of v.items || []) {
            rows.push([
              d.fecha,
              item.nombre,
              String(item.cantidad),
              `$${item.precio_unitario.toFixed(2)}`,
              `$${item.precio_costo.toFixed(2)}`,
              `$${(item.ganancia || 0).toFixed(2)}`,
              `$${item.subtotal.toFixed(2)}`,
            ]);
            totalGeneral += item.subtotal || 0;
          }
        }
      }

      const path = await invoke("exportar_pdf", {
        input: {
          title: "Historial de Ventas",
          subtitle: new Date().toLocaleDateString("es-MX", { year: "numeric", month: "long", day: "numeric" }),
          columns: [
            { header: "Fecha", align: "left", width: 0.18 },
            { header: "Producto", align: "left", width: 0.26 },
            { header: "Cant", align: "right", width: 0.1 },
            { header: "P/Vta", align: "right", width: 0.12 },
            { header: "P/Costo", align: "right", width: 0.12 },
            { header: "Ganancia", align: "right", width: 0.1 },
            { header: "Subtotal", align: "right", width: 0.12 },
          ],
          rows,
          footer: ["Total General", "", "", "", "", "", `$${totalGeneral.toFixed(2)}`],
        },
      });
      success(`PDF guardado en: ${path}`);
      setShowPrintPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportando(false);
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

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <BarChart3 size={22} strokeWidth={1.5} className="text-primary-500" />
            Historial de Ventas
          </h2>
          <p className="text-surface-500 text-sm mt-1">Ventas agrupadas por día con detalle de transacciones</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={Printer} onClick={printPreview} disabled={loading}>
            Imprimir / PDF
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            Actualizar
          </Button>
          <Button variant="outline" icon={Trash2} onClick={async () => {
            if (!confirm("¿Eliminar todo el historial de ventas? Esta acción no se puede deshacer. El stock NO se restaurará.")) return;
            try {
              const res = await invoke("limpiar_historial_ventas");
              success(res);
              setExpandido(null);
              setVentasDia([]);
              cargar();
            } catch (e) { error(String(e)); }
          }}>
            Limpiar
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
              <p className="text-surface-500">No hay ventas registradas</p>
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
                  <span className="text-surface-500 text-sm">{d.cantidad_transacciones} venta(s)</span>
                </div>
                <div className="flex items-center gap-3">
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
                    {ventasDia.map((v) => (
                      <div key={v.id} className="bg-surface-800/50 rounded-xl p-4 border border-surface-700/50">
                        <div className="flex items-center justify-between mb-2">
                          <div>
                            <span className="text-primary-500 font-semibold">Venta #{v.id}</span>
                            {v.dependiente && (
                              <span className="text-surface-500 text-xs ml-2">Dependiente: {v.dependiente}</span>
                            )}
                          </div>
                          <div className="text-right">
                            <span className="text-surface-500 text-xs block">{v.created_at}</span>
                            <span className="text-primary-500 font-bold font-mono">${v.total.toFixed(2)}</span>
                          </div>
                        </div>
                        <div className="overflow-x-auto">
                          <Table>
                            <TableHeader>
                              <TableRow>
                                <Th className="text-left">Producto</Th>
                                <Th className="text-right">Cant</Th>
                                <Th className="text-right">P/Vta</Th>
                                <Th className="text-right">P/Costo</Th>
                                <Th className="text-right">Ganancia</Th>
                                <Th className="text-right">Subtotal</Th>
                              </TableRow>
                            </TableHeader>
                            <TableBody>
                              {v.items.map((item) => (
                                <TableRow key={item.id}>
                                  <Td>{item.nombre}</Td>
                                  <Td className="text-right font-mono">{item.cantidad}</Td>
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
        title="Vista previa — Historial de Ventas"
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">Historial de Ventas</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString("es-MX", { year: "numeric", month: "long", day: "numeric" })}</p>
          </div>
          {dias.map((d) => {
            const ventas = ventasPorDia[d.fecha] || [];
            return (
              <div key={d.fecha} className="mb-6">
                <div className="flex items-center justify-between mb-3 pb-2 border-b border-surface-700">
                  <div className="flex items-center gap-3">
                    <span className="text-primary-500 font-bold">{d.fecha}</span>
                    <span className="text-surface-500 text-sm">{d.cantidad_transacciones} venta(s)</span>
                  </div>
                  <span className="text-primary-500 font-bold font-mono">${d.total_ventas.toFixed(2)}</span>
                </div>
                {ventas.length === 0 ? (
                  <p className="text-surface-500 text-sm">Cargando...</p>
                ) : (
                  ventas.map((v) => (
                    <div key={v.id} className="mb-4 p-4 border border-surface-700/50 rounded-xl">
                      <div className="flex items-center justify-between mb-2">
                        <div>
                          <span className="text-primary-500 font-semibold">Venta #{v.id}</span>
                          {v.dependiente && (
                            <span className="text-surface-500 text-xs ml-2">Dependiente: {v.dependiente}</span>
                          )}
                        </div>
                        <div className="text-right">
                          <span className="text-surface-500 text-xs block">{v.created_at}</span>
                          <span className="text-primary-500 font-bold font-mono">${v.total.toFixed(2)}</span>
                        </div>
                      </div>
                      <table className="w-full text-sm">
                        <thead>
                          <tr className="border-b border-surface-700">
                            <th className="text-left py-1 text-surface-400 font-medium">Producto</th>
                            <th className="text-right py-1 text-surface-400 font-medium">Cant</th>
                            <th className="text-right py-1 text-surface-400 font-medium">P/Vta</th>
                            <th className="text-right py-1 text-surface-400 font-medium">P/Costo</th>
                            <th className="text-right py-1 text-surface-400 font-medium">Ganancia</th>
                            <th className="text-right py-1 text-surface-400 font-medium">Subtotal</th>
                          </tr>
                        </thead>
                        <tbody>
                          {v.items.map((item) => (
                            <tr key={item.id} className="border-b border-surface-700/50">
                              <td className="py-1 text-surface-50">{item.nombre}</td>
                              <td className="py-1 text-right text-surface-300 font-mono">{item.cantidad}</td>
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
              Total General: ${dias.reduce((s, d) => s + d.total_ventas, 0).toFixed(2)}
            </span>
          </div>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPrintPreview(false)}>Cerrar</Button>
          <Button variant="secondary" icon={Download} onClick={handleExportPdf} isLoading={exportando}>
            {exportando ? "Generando..." : "Exportar PDF"}
          </Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? "Preparando..." : "Imprimir"}
          </Button>
        </div>
      </Modal>
    </div>
  );
}