import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Trash2, RefreshCw, Archive, Printer, Download, FileSpreadsheet } from "lucide-react";
import { parseNum, a2, fmt2 } from "../utils/numbers";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { Button, Input, Select, Modal, Badge } from "../components/ui";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

export default function Merma() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const [mermas, setMermas] = useState([]);
  const [loading, setLoading] = useState(true);
  const [page, setPage] = useState(1);
  const [total, setTotal] = useState(0);
  const [pageSize] = useState(50);
  const [showModal, setShowModal] = useState(false);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(null); // "pdf" | "excel" | null
  const [tipoOrigen, setTipoOrigen] = useState("tienda");
  const [productosDisponibles, setProductosDisponibles] = useState([]);
  const [form, setForm] = useState({ product_id: "", cantidad: "", destino: "" });
  const [registrando, setRegistrando] = useState(false);
  const [filtroDestino, setFiltroDestino] = useState("");
  const registrandoRef = useRef(false);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const st = await invoke("listar_mermas", { page, pageSize });
      setMermas(st.items);
      setTotal(st.total);
      if (st.items.length === 0 && st.total > 0 && page > 1) {
        setPage(Math.max(1, Math.ceil(st.total / pageSize)));
      }
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error, page, pageSize]);

  useEffect(() => { cargar(); }, [cargar]);

  const totalPages = Math.max(1, Math.ceil(total / pageSize));

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Hoja grande (A4).
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadExport() {
    return {
      title: t("Registro de Mermas"),
      subtitle: new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
      columns: [
        { header: t("Producto"), align: "left", width: 0.18 },
        { header: t("Cantidad"), align: "right", width: 0.1 },
        { header: t("P. Costo"), align: "right", width: 0.12 },
        { header: t("Total"), align: "right", width: 0.12 },
        { header: t("Destino"), align: "left", width: 0.14 },
        { header: t("Origen"), align: "left", width: 0.08 },
        { header: t("Incluir"), align: "center", width: 0.08 },
        { header: t("Fecha"), align: "left", width: 0.18 },
      ],
      rows: mermasFiltradas.map(m => [
        m.nombre,
        String(m.cantidad),
        `$${m.precio_costo.toFixed(2)}`,
        `$${(m.cantidad * m.precio_costo).toFixed(2)}`,
        m.destino || "—",
        m.tipo_origen === "general" ? t("General") : m.tipo_origen === "almacen" ? t("Almacén") : t("Tienda"),
        m.incluir_en_calculo === 1 ? "Sí" : "No",
        m.created_at,
      ]),
      footer: [
        t("Totales"),
        mermasFiltradas.reduce((s, m) => s + m.cantidad, 0).toFixed(2),
        "",
        `$${mermasFiltradas.reduce((s, m) => s + m.cantidad * m.precio_costo, 0).toFixed(2)}`,
        "", "", "", "",
      ],
    };
  }

  async function handleExport(formato) {
    if (exportando) return;
    setExportando(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadExport());
      success(t(claveGuardado(formato), { ruta: path }));
      setShowPrintPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportando(null);
    }
  }

  async function abrirRegistrar() {
    setForm({ product_id: "", cantidad: "", destino: "", incluir_en_calculo: 1 });
    setTipoOrigen("tienda");
    await cargarProductos("tienda");
    setShowModal(true);
  }

  async function cargarProductos(origen) {
    try {
      if (origen === "general") {
        setProductosDisponibles(await invoke("listar_inventario_general_disponible"));
      } else {
        const items = await invoke("listar_inventario_tienda");
        setProductosDisponibles(items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
        })));
      }
    } catch (e) {
      error(String(e));
    }
  }

  async function cambiarOrigen(origen) {
    setTipoOrigen(origen);
    setForm({ ...form, product_id: "" });
    await cargarProductos(origen);
  }

  async function registrar() {
    if (!form.product_id || !form.cantidad || registrandoRef.current) return;
    const cant = a2(parseNum(form.cantidad));
    if (!(cant > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }
    registrandoRef.current = true;
    setRegistrando(true);
    try {
      await invoke("registrar_merma", {
        input: {
          product_id: parseInt(form.product_id),
          cantidad: cant,
          destino: form.destino.trim() || null,
          tipo_origen: tipoOrigen,
          incluir_en_calculo: form.incluir_en_calculo || 1,
        },
      });
      success(t("Merma registrada correctamente"));
      setShowModal(false);
      cargar();
    } catch (e) {
      error(String(e));
    } finally {
      registrandoRef.current = false;
      setRegistrando(false);
    }
  }

  const destinosUnicos = [...new Set(mermas.map(m => m.destino).filter(Boolean))];

  const mermasFiltradas = filtroDestino
    ? mermas.filter(m => m.destino === filtroDestino)
    : mermas;

  const productOptions = productosDisponibles
    .filter(p => p.cantidad_general > 0)
    .map(p => ({
      value: String(p.id),
      label: t("{nombre} — Stock: {cant} {unidad} ({precio})", { nombre: p.nombre, cant: fmt2(p.cantidad_general), unidad: p.unidad_medida, precio: p.precio_unitario.toFixed(2) }),
    }));

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Archive size={22} strokeWidth={1.5} className="text-warning-500" />
            {t("Mermas")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Registro de productos dados de baja, pérdidas o desperdicios")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={Printer} onClick={() => setShowPrintPreview(true)} disabled={loading}>
            {t("Imprimir / PDF")}
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button onClick={abrirRegistrar} icon={Trash2} variant="danger">
            {t("Registrar Merma")}
          </Button>
        </div>
      </div>

      {mermas.length > 0 && destinosUnicos.length > 0 && (
        <div className="flex gap-3 shrink-0">
          <Select
            value={filtroDestino}
            onChange={(e) => setFiltroDestino(e.target.value)}
            options={[
              { value: "", label: t("Todos los destinos") },
              ...destinosUnicos.map(d => ({ value: d, label: d })),
            ]}
            className="w-full sm:w-56"
          />
        </div>
      )}

      <div className="flex-1 min-h-0 flex flex-col">
        {loading ? (
          <div className="space-y-3">
            {[1,2,3].map(i => (
              <div key={i} className="animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50 p-5 h-16" />
            ))}
          </div>
        ) : mermasFiltradas.length === 0 ? (
          <div className="rounded-2xl border border-surface-700 p-12 text-center text-surface-500 bg-surface-800/50">
            <Archive className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p>{filtroDestino ? t("No hay registros de merma con ese destino") : t("No hay registros de merma")}</p>
            <p className="text-surface-600 text-sm mt-1">{t("Haz clic en \"Registrar Merma\" para comenzar")}</p>
          </div>
        ) : (
          <div className="overflow-y-auto flex-1 min-h-0">
            <Table>
              <TableHeader>
                <TableRow>
                  <Th>{t("Producto")}</Th>
                  <Th className="text-right">{t("Cantidad")}</Th>
                  <Th className="text-right">{t("P. Costo")}</Th>
                  <Th className="text-right">{t("Total")}</Th>
                  <Th>{t("Destino")}</Th>
                  <Th>{t("Origen")}</Th>
                  <Th>{t("Incluir")}</Th>
                  <Th>{t("Fecha")}</Th>
                </TableRow>
              </TableHeader>
              <TableBody>
                {mermasFiltradas.map((m) => (
                  <TableRow key={m.id} className="border-b border-surface-700/50 hover:bg-surface-800/30">
                    <Td className="font-medium">{m.nombre}</Td>
                    <Td className="text-right font-mono text-danger-500">{fmt2(m.cantidad)}</Td>
                    <Td className="text-right font-mono text-surface-400">${m.precio_costo.toFixed(2)}</Td>
                    <Td className="text-right font-mono text-surface-100">${(m.cantidad * m.precio_costo).toFixed(2)}</Td>
                    <Td className="text-surface-400">{m.destino || "—"}</Td>
                    <Td>
                      <Badge variant={m.tipo_origen === "general" ? "primary" : "secondary"} size="sm">
                        {m.tipo_origen === "general" ? t("General") : m.tipo_origen === "almacen" ? t("Almacén") : t("Tienda")}
                      </Badge>
                    </Td>
                    <Td>
                      <label className="flex items-center justify-center">
                        <input
                          type="checkbox"
                          checked={m.incluir_en_calculo === 1}
                          onChange={(e) => invoke("toggle_incluir_en_calculo_merma", { id: m.id, valor: e.target.checked ? 1 : 0 }).then(() => cargar()).catch(() => {})}
                          className="accent-primary-500 w-4 h-4 cursor-pointer"
                        />
                      </label>
                    </Td>
                    <Td className="text-surface-500 text-xs">{m.created_at}</Td>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        )}

        <div className="flex items-center justify-between pt-2 pb-1 shrink-0">
          <p className="text-xs text-surface-500">
            {t("Mostrando {desde}-{hasta} de {total} registros", {
              desde: total === 0 ? 0 : (page - 1) * pageSize + 1,
              hasta: Math.min(page * pageSize, total),
              total,
            })}
          </p>
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              size="sm"
              disabled={page <= 1 || loading}
              onClick={() => setPage(p => Math.max(1, p - 1))}
            >
              {t("Anterior")}
            </Button>
            <span className="text-xs text-surface-400">
              {t("Página {page} de {totalPages}", { page, totalPages })}
            </span>
            <Button
              variant="outline"
              size="sm"
              disabled={page >= totalPages || loading}
              onClick={() => setPage(p => Math.min(totalPages, p + 1))}
            >
              {t("Siguiente")}
            </Button>
          </div>
        </div>
      </div>

      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — Mermas")}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Registro de Mermas")}</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}</p>
          </div>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-surface-700">
                <th className="text-left py-2 text-surface-400 font-medium">{t("Producto")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Cantidad")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("P. Costo")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Total")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Destino")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Origen")}</th>
                <th className="text-center py-2 text-surface-400 font-medium">{t("Incluir")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Fecha")}</th>
              </tr>
            </thead>
            <tbody>
              {mermasFiltradas.map((m) => (
                <tr key={m.id} className="border-b border-surface-700/50">
                  <td className="py-2 text-surface-50">{m.nombre}</td>
                  <td className="py-2 text-right text-surface-300 font-mono">{fmt2(m.cantidad)}</td>
                  <td className="py-2 text-right text-surface-300 font-mono">${m.precio_costo.toFixed(2)}</td>
                  <td className="py-2 text-right text-primary-500 font-mono">${(m.cantidad * m.precio_costo).toFixed(2)}</td>
                  <td className="py-2 text-surface-500">{m.destino || "—"}</td>
                  <td className="py-2 text-surface-500">{m.tipo_origen === "general" ? t("General") : m.tipo_origen === "almacen" ? t("Almacén") : t("Tienda")}</td>
                  <td className="py-2 text-center">{m.incluir_en_calculo === 1 ? "✓" : "✗"}</td>
                  <td className="py-2 text-surface-500 text-xs">{m.created_at}</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                <td colSpan={2} className="py-3 text-right">{t("Totales")}</td>
                <td></td>
                <td className="py-3 text-right text-primary-500 font-mono">${mermasFiltradas.reduce((s, m) => s + m.cantidad * m.precio_costo, 0).toFixed(2)}</td>
                <td colSpan={4}></td>
              </tr>
            </tfoot>
          </table>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPrintPreview(false)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={() => handleExport("pdf")} isLoading={exportando === "pdf"} disabled={exportando !== null}>
            {exportando === "pdf" ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExport("excel")} isLoading={exportando === "excel"} disabled={exportando !== null}>
            {exportando === "excel" ? t("Generando...") : t("Exportar Excel")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      <Modal
        isOpen={showModal}
        onClose={() => setShowModal(false)}
        title={t("Registrar Merma")}
        size="md"
      >
        <div className="space-y-4">
          <Select
            label={t("Origen del producto")}
            value={tipoOrigen}
            onChange={(e) => cambiarOrigen(e.target.value)}
            options={[
              { value: "tienda", label: t("Inventario Tienda") },
              { value: "general", label: t("Inventario General") },
            ]}
          />
          <Select
            label={t("Producto")}
            value={form.product_id}
            onChange={(e) => setForm({ ...form, product_id: e.target.value })}
            options={productOptions}
            placeholder={t("Seleccionar...")}
          />
          <Input
            label={t("Cantidad")}
            type="number"
            step="0.01"
            min="0.01"
            value={form.cantidad}
            onChange={(e) => setForm({ ...form, cantidad: e.target.value })}
            placeholder="0"
            required
          />
          <Input
            label={t("Destino (opcional)")}
            value={form.destino}
            onChange={(e) => setForm({ ...form, destino: e.target.value })}
            placeholder={t("Ej: Desperdicio, Caducado, Rotura...")}
          />
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={form.incluir_en_calculo === 1}
              onChange={(e) => setForm({ ...form, incluir_en_calculo: e.target.checked ? 1 : 0 })}
              className="accent-primary-500 w-4 h-4"
            />
            <span className="text-sm text-surface-300">{t("Incluir en cálculo de gastos")}</span>
          </label>
          <p className="text-xs text-surface-500">
            {t("Solo se contabiliza el precio de costo en esta operación.")}
          </p>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowModal(false)}>{t("Cancelar")}</Button>
          <Button
            variant="danger"
            onClick={registrar}
            disabled={!form.product_id || !form.cantidad || registrando}
            isLoading={registrando}
            icon={Trash2}
          >
            {t("Registrar Merma")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
