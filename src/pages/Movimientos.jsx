import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { History, Trash2, Search, RefreshCw, Printer, Download, Undo2 } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { Button, Input, Select, SectionCard, Modal } from "../components/ui";
import { applyDocumentPage } from "../utils/print";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

const tipoLabels = {
  create: "Creación", edit: "Edición", delete: "Eliminación",
  transfer: "Transferencia", sale: "Venta", stock_adjust: "Ajuste Stock",
  stock_entry: "Entrada", reset: "Reinicio", waste: "Merma",
};

const tipoColors = {
  create: "bg-primary-500/10 text-primary-600 dark:text-primary-400 border-primary-500/20",
  edit: "bg-blue-500/10 text-blue-600 dark:text-blue-400 border-blue-500/20",
  delete: "bg-danger-500/10 text-danger-600 dark:text-danger-400 border-danger-500/20",
  transfer: "bg-warning-500/10 text-warning-600 dark:text-warning-400 border-warning-500/20",
  sale: "bg-success-500/10 text-success-600 dark:text-success-400 border-success-500/20",
  stock_adjust: "bg-purple-500/10 text-purple-600 dark:text-purple-400 border-purple-500/20",
  stock_entry: "bg-teal-500/10 text-teal-600 dark:text-teal-400 border-teal-500/20",
  reset: "bg-surface-500/10 text-surface-600 dark:text-surface-400 border-surface-500/20",
  waste: "bg-warning-500/10 text-warning-600 dark:text-warning-400 border-warning-500/20",
};

export default function Movimientos() {
  const { success, error } = useToast();
  const { t, lang, tr } = useLang();
  const [movimientos, setMovimientos] = useState([]);
  const [filtroTipo, setFiltroTipo] = useState("");
  const [busqueda, setBusqueda] = useState("");
  const [loading, setLoading] = useState(true);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(false);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setMovimientos(await invoke("listar_movimientos"));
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
      // Hoja grande (A4).
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  function printPreview() {
    setShowPrintPreview(true);
  }

  async function handleExportPdf() {
    setExportando(true);
    try {
      const path = await invoke("exportar_pdf", {
        input: {
          title: t("Movimientos — Historial de Operaciones"),
          subtitle: new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
          columns: [
            { header: t("Fecha"), align: "left", width: 0.18 },
            { header: t("Tipo"), align: "left", width: 0.14 },
            { header: t("Descripción"), align: "left", width: 0.5 },
            { header: t("Cantidad"), align: "right", width: 0.18 },
          ],
          rows: filtrados.map(m => [
            m.created_at,
            t(tipoLabels[m.tipo] || m.tipo),
            tr(m.descripcion),
            m.cantidad != null && m.cantidad !== 0 ? `${fmt2(m.cantidad)} ${m.unidad_medida || ""}` : "—",
          ]),
          footer: [],
        },
      });
      success(t("PDF guardado en: {ruta}", { ruta: path }));
      setShowPrintPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportando(false);
    }
  }

  const filtrados = movimientos.filter((m) => {
    const matchTipo = !filtroTipo || m.tipo === filtroTipo;
    const matchBusq = !busqueda || m.descripcion.toLowerCase().includes(busqueda.toLowerCase());
    return matchTipo && matchBusq;
  });

  const esDeshacible = (m) => m.tipo === "stock_entry" || m.tipo === "waste";

  async function deshacer(m) {
    const esEntrada = m.tipo === "stock_entry";
    const accion = esEntrada ? t("deshacer esta entrada") : t("deshacer esta merma");
    if (!confirm(t("¿Seguro que quieres {accion}? El stock se restaurará y el registro se eliminará.", { accion }))) return;
    try {
      const res = await invoke("deshacer_movimiento", { movementId: m.id });
      success(res);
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
            <History size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Movimientos")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Historial de todas las operaciones del sistema")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={Printer} onClick={printPreview} disabled={loading}>
            {t("Imprimir / PDF")}
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="outline" icon={Trash2} onClick={async () => {
            if (!confirm(t("¿Eliminar todo el historial de movimientos? Esta acción no se puede deshacer."))) return;
            try {
              const res = await invoke("limpiar_movimientos");
              success(res);
              setFiltroTipo("");
              setBusqueda("");
              cargar();
            } catch (e) { error(String(e)); }
          }}>
            {t("Limpiar")}
          </Button>
        </div>
      </div>

      <div className="flex flex-col sm:flex-row gap-3 mb-4">
        <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 w-full max-w-lg">
          <Search size={16} className="text-surface-500 flex-shrink-0" />
          <input
            value={busqueda}
            onChange={(e) => setBusqueda(e.target.value)}
            placeholder={t("Buscar en descripciones...")}
            className="flex-1 bg-transparent border-none outline-none text-surface-50 text-sm py-2.5 placeholder:text-surface-500 w-full"
          />
        </div>
        <Select
          value={filtroTipo}
          onChange={(e) => setFiltroTipo(e.target.value)}
          options={[
            { value: "", label: t("Todos los tipos") },
            { value: "create", label: t("Creaciones") },
            { value: "edit", label: t("Ediciones") },
            { value: "delete", label: t("Eliminaciones") },
            { value: "transfer", label: t("Transferencias") },
            { value: "sale", label: t("Ventas") },
            { value: "stock_adjust", label: t("Ajustes Stock") },
            { value: "stock_entry", label: t("Entradas") },
            { value: "reset", label: t("Reinicios") },
            { value: "waste", label: t("Mermas") },
          ]}
          className="w-full sm:w-56"
        />
      </div>

      <SectionCard className="flex flex-col flex-1 min-h-0" contentClassName="flex-1 min-h-0 flex flex-col p-6">
        <div className="overflow-y-auto flex-1 min-h-0">
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Fecha")}</Th>
                <Th className="text-left">{t("Tipo")}</Th>
                <Th className="text-left">{t("Descripción")}</Th>
                <Th className="text-right">{t("Cantidad")}</Th>
                <Th className="text-right">{t("Acción")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {loading ? (
                <TableRow>
                  <Td colSpan={5} className="py-8 text-center text-surface-500">
                    <div className="flex items-center justify-center gap-2">
                      <div className="animate-spin w-5 h-5 border-2 border-primary-500 border-t-transparent rounded-full" />
                      Cargando...
                    </div>
                  </Td>
                </TableRow>
              ) : filtrados.length === 0 ? (
                <TableRow>
                  <Td colSpan={5} className="py-8 text-center text-surface-500">
                    {t("No hay movimientos registrados")}
                  </Td>
                </TableRow>
              ) : (
                filtrados.map((m) => (
                  <TableRow key={m.id}>
                    <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{m.created_at}</Td>
                    <Td>
                      <span className={`inline-flex items-center px-2.5 py-0.5 rounded-full text-xs font-medium border ${tipoColors[m.tipo] || "bg-surface-500/10 text-surface-400 border-surface-500/20"}`}>
                        {t(tipoLabels[m.tipo] || m.tipo)}
                      </span>
                    </Td>
                    <Td className="text-surface-300">{tr(m.descripcion)}</Td>
                    <Td className="text-right font-mono text-surface-400">
                      {m.cantidad != null && m.cantidad !== 0 ? `${fmt2(m.cantidad)} ${m.unidad_medida || ""}` : "—"}
                    </Td>
                    <Td className="text-right">
                      {esDeshacible(m) ? (
                        <button
                          onClick={() => deshacer(m)}
                          className="inline-flex items-center gap-1 text-xs font-medium text-warning-400 hover:text-warning-300 transition-colors px-2 py-1 rounded-lg hover:bg-warning-500/10"
                          title={t("Deshacer")}
                        >
                          <Undo2 size={14} /> {t("Deshacer")}
                        </button>
                      ) : "—"}
                    </Td>
                  </TableRow>
                ))
              )}
            </TableBody>
          </Table>
        </div>
      </SectionCard>

      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — Movimientos")}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Movimientos — Historial de Operaciones")}</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}</p>
          </div>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-surface-700">
                <th className="text-left py-2 text-surface-400 font-medium">{t("Fecha")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Tipo")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Descripción")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Cantidad")}</th>
              </tr>
            </thead>
            <tbody>
              {filtrados.map((m) => (
                <tr key={m.id} className="border-b border-surface-700/50">
                  <td className="py-2 text-surface-400 font-mono text-xs whitespace-nowrap">{m.created_at}</td>
                  <td className="py-2 text-surface-300">{t(tipoLabels[m.tipo] || m.tipo)}</td>
                  <td className="py-2 text-surface-300">{tr(m.descripcion)}</td>
                  <td className="py-2 text-right text-surface-300 font-mono">
                    {m.cantidad != null && m.cantidad !== 0 ? `${fmt2(m.cantidad)} ${m.unidad_medida || ""}` : "—"}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPrintPreview(false)}>{t("Cerrar")}</Button>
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