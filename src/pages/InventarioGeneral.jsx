import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Pencil, Search, List, Trash2, Package, Printer, Download, FileSpreadsheet } from "lucide-react";
import { parseNum, a2, fmt2 } from "../utils/numbers";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import {
  Button, Input, Select, Textarea, Modal, SectionCard,
  Badge,
} from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import UnidadMedidaSelect from "../components/UnidadMedidaSelect";

export default function InventarioGeneral() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const [productos, setProductos] = useState([]);
  const [almacenes, setAlmacenes] = useState([]);
  const [almacenId, setAlmacenId] = useState("");
  const [showModal, setShowModal] = useState(false);
  const [showCats, setShowCats] = useState(false);
  const [categoriasExistentes, setCategoriasExistentes] = useState([]);
  const [editando, setEditando] = useState(null);
  const [form, setForm] = useState({
    nombre: "", descripcion: "", categoria: "",
    precio_unitario: "", cantidad_general: "", unidad_medida: "Unidades",
    stock_minimo: "",
  });
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [soloConStock, setSoloConStock] = useState(() => {
    const saved = localStorage.getItem("vb_inventario_general_solo_stock");
    return saved === null ? true : saved === "true";
  });
  const [loading, setLoading] = useState(true);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(null); // "pdf" | "excel" | null
  const dropdownRef = useRef(null);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      if (!almacenId) {
        setProductos(await invoke("listar_productos"));
      } else {
        const items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(almacenId) });
        setProductos(items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          descripcion: i.descripcion || "",
          precio_unitario: i.precio_unitario,
          // `cantidad_general` es lo que muestra la tabla (stock del almacén);
          // `cantidad_producto` es el stock general real, que es el único que
          // debe enviarse al editar el producto.
          cantidad_general: i.cantidad,
          cantidad_producto: i.cantidad_general,
          stock_minimo: i.stock_minimo,
          unidad_medida: i.unidad_medida,
        })));
      }
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error, almacenId]);

  useEffect(() => {
    invoke("listar_almacenes").then((l) => setAlmacenes((l || []).filter((a) => !a.bloqueado))).catch(() => {});
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  useEffect(() => {
    function handleClickOutside(e) {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target)) {
        setShowCats(false);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const categorias = [...new Set(productos.map((p) => p.categoria).filter(Boolean))];

  const filtrados = productos.filter((p) => {
    const matchStock = !soloConStock || p.cantidad_general > 0;
    const matchNombre = p.nombre.toLowerCase().includes(busqueda.toLowerCase());
    const matchCat = !filtroCat || p.categoria === filtroCat;
    return matchNombre && matchCat && matchStock;
  });

  function toggleSoloConStock() {
    const nuevo = !soloConStock;
    setSoloConStock(nuevo);
    localStorage.setItem("vb_inventario_general_solo_stock", String(nuevo));
  }

  function abrirNuevo() {
    setEditando(null);
    setForm({ nombre: "", descripcion: "", categoria: "", precio_unitario: "", cantidad_general: "", unidad_medida: "Unidades", stock_minimo: "" });
    setShowModal(true);
    cargarCategorias();
  }

  function abrirEditar(p) {
    setEditando(p);
    setForm({
      nombre: p.nombre, descripcion: p.descripcion || "", categoria: p.categoria,
      precio_unitario: String(p.precio_unitario),
      // En la vista por almacén, la tabla muestra el stock del almacén pero
      // editar_producto actualiza el stock general: se usa el valor real.
      cantidad_general: String(p.cantidad_producto ?? p.cantidad_general),
      unidad_medida: p.unidad_medida,
      stock_minimo: String(p.stock_minimo || ""),
    });
    setShowModal(true);
    cargarCategorias();
  }

  async function cargarCategorias() {
    try {
      setCategoriasExistentes(await invoke("listar_categorias"));
    } catch (e) {
      error(String(e));
    }
  }

  async function guardar() {
    if (!form.nombre.trim() || !form.precio_unitario) {
      error(t("Nombre y precio son obligatorios"));
      return;
    }
    const precio = a2(parseNum(form.precio_unitario));
    const cantidad = a2(parseNum(form.cantidad_general) || 0);
    if (!(precio > 0)) { error(t("El precio debe ser mayor a 0")); return; }
    if (!(cantidad >= 0)) { error(t("La cantidad no puede ser negativa")); return; }

    const input = {
      nombre: form.nombre.trim(),
      descripcion: form.descripcion.trim() || null,
      categoria: form.categoria.trim() || null,
      precio_unitario: precio,
      cantidad_general: cantidad,
      unidad_medida: form.unidad_medida,
      stock_minimo: form.stock_minimo ? a2(parseNum(form.stock_minimo)) : null,
    };

    try {
      if (editando) {
        await invoke("editar_producto", { id: editando.id, input });
        success(t("Producto actualizado correctamente"));
      } else if (almacenId) {
        await invoke("crear_producto_en_almacen", { warehouseId: parseInt(almacenId), input });
        success(t("Producto creado en el almacén correctamente"));
      } else {
        await invoke("crear_producto", { input });
        success(t("Producto creado correctamente"));
      }
      setShowModal(false);
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Hoja grande (A4): inventarios NO van a la térmica de tickets.
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  function printPreview() {
    setShowPrintPreview(true);
  }

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadExport() {
    const almacenNombre = almacenId ? (almacenes.find(a => String(a.id) === almacenId)?.nombre || t("Inventario General")) : t("Inventario General");
    return {
      title: t("Inventario General"),
      subtitle: `${almacenNombre} — ${new Date().toLocaleDateString(localeLang(lang))}`,
      columns: [
        { header: t("Nombre"), align: "left", width: 0.3 },
        { header: t("Categoría"), align: "left", width: 0.15 },
        { header: t("Stock"), align: "right", width: 0.15 },
        { header: t("Stock Mín"), align: "right", width: 0.12 },
        { header: t("P. Costo"), align: "right", width: 0.28 },
      ],
      rows: filtrados.map(p => [
        p.nombre,
        p.categoria || "—",
        `${fmt2(p.cantidad_general)} ${p.unidad_medida}`,
        `${fmt2(p.stock_minimo || 0)}`,
        `$${p.precio_unitario.toFixed(2)}`,
      ]),
      footer: [
        t("Totales"),
        "",
        filtrados.reduce((s, p) => s + p.cantidad_general, 0).toFixed(2),
        "",
        `$${filtrados.reduce((s, p) => s + p.precio_unitario * p.cantidad_general, 0).toFixed(2)}`,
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

  async function eliminar(id) {
    const msg = almacenId
      ? t("¿Descontinuar este producto del almacén? Se desactivará del sistema.")
      : t("¿Descontinuar este producto? Se desactivará del sistema pero el historial se conserva.");
    if (!confirm(msg)) return;
    try {
      if (almacenId) {
        await invoke("eliminar_producto_de_almacen", { productId: id, warehouseId: parseInt(almacenId) });
      } else {
        await invoke("eliminar_producto", { id });
      }
      success(t("Producto eliminado"));
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  const almacenOptions = [
    { value: "", label: t("Inventario General") },
    ...almacenes.map(a => ({ value: String(a.id), label: a.nombre })),
  ];

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Package size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Inventario General")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Gestiona tus productos, stock y precios de costo")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={Printer} onClick={printPreview} disabled={loading}>
            {t("Imprimir / PDF")}
          </Button>
          {productos.some(p => p.cantidad_general <= 0) && (
            <Button
              variant="outline"
              size="sm"
              onClick={async () => {
                if (!confirm(t("¿Descontinuar todos los productos sin stock? Se marcarán como inactivos y dejarán de aparecer."))) return;
                try {
                  const n = await invoke("descontinuar_sin_stock");
                  success(t("Productos sin stock descontinuados: {n}", { n }));
                  cargar();
                } catch (e) {
                  error(String(e));
                }
              }}
            >
              {t("Limpiar sin stock")}
            </Button>
          )}
          <Button onClick={abrirNuevo} icon={Plus}>
            {t("Nuevo Producto")}
          </Button>
        </div>
      </div>

      <div className="flex flex-col sm:flex-row gap-3">
        <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 w-full max-w-lg">
          <Search size={16} className="text-surface-500 flex-shrink-0" />
          <input
            value={busqueda}
            onChange={(e) => setBusqueda(e.target.value)}
            placeholder={t("Buscar por nombre...")}
            className="flex-1 bg-transparent border-none outline-none text-surface-50 text-sm py-2.5 placeholder:text-surface-500 w-full"
          />
        </div>
        <Select
          value={filtroCat}
          onChange={(e) => setFiltroCat(e.target.value)}
          options={[{ value: "", label: t("Todas las categorías") }, ...categorias.map(c => ({ value: c, label: c }))]}
          className="w-full sm:w-56"
        />
        <Select
          value={almacenId}
          onChange={(e) => setAlmacenId(e.target.value)}
          options={almacenOptions}
          className="w-full sm:w-56"
        />
        <Button
          variant={soloConStock ? "primary" : "outline"}
          size="sm"
          onClick={toggleSoloConStock}
        >
          {soloConStock ? t("Solo con stock") : t("Mostrando todos")}
        </Button>
      </div>

      <SectionCard className="flex flex-col flex-1 min-h-0" contentClassName="flex-1 min-h-0 flex flex-col p-6">
        {loading ? (
          <div className="overflow-x-auto">
            <Table>
              <TableHeader>
                <TableRow>
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                  <Th className="h-10 bg-surface-800" />
                </TableRow>
              </TableHeader>
              <TableBody>
                {[1,2,3,4,5].map(i => (
                  <TableRow key={i} className="border-b border-surface-700">
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                    <Td className="h-12 bg-surface-800/50" />
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          </div>
        ) : filtrados.length === 0 ? (
          <div className="text-center py-12">
            <Package className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
            <p className="text-surface-500">{t("No hay productos registrados")}</p>
            <p className="text-surface-600 text-sm mt-1">{t("Haz clic en \"Nuevo Producto\" para empezar")}</p>
          </div>
        ) : (
          <div className="overflow-y-auto flex-1 min-h-0">
              <Table>
                <TableHeader>
                  <TableRow>
                    <Th>{t("Nombre")}</Th>
                    <Th>{t("Categoría")}</Th>
                    <Th>{t("Descripción")}</Th>
                    <Th className="text-right">{almacenId ? t("Stock") : t("Stock Gral")}</Th>
                    <Th className="text-right">{t("Stock Mín")}</Th>
                    <Th className="text-right">{t("P. Costo")}</Th>
                    <Th className="text-right">{t("Acciones")}</Th>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {filtrados.map((p) => {
                    const bajoStock = !almacenId && p.cantidad_general > 0 && p.cantidad_general <= (p.stock_minimo || 0) && p.stock_minimo > 0;
                    return (
                    <TableRow key={p.id} className="border-b border-surface-700/50 hover:bg-surface-800/30">
                      <Td className="font-medium">{p.nombre}</Td>
                      <Td>
                        {p.categoria ? (
                          <Badge variant="outline" size="sm">{p.categoria}</Badge>
                        ) : (
                          <span className="text-surface-500">—</span>
                        )}
                      </Td>
                      <Td className="text-surface-500 text-xs max-w-xs truncate block">{p.descripcion || "—"}</Td>
                      <Td className={`text-right font-mono ${bajoStock ? "text-danger-500 font-semibold" : ""}`}>
                        {fmt2(p.cantidad_general)} <span className="text-surface-500 text-xs ml-1">{p.unidad_medida}</span>
                        {bajoStock && <Badge variant="danger" size="sm" dot className="ml-1" />}
                      </Td>
                      <Td className="text-right font-mono text-surface-400">{fmt2(p.stock_minimo || 0)}</Td>
                      <Td className="text-right text-primary-500 font-mono font-semibold">${p.precio_unitario.toFixed(2)}</Td>
                      <Td className="text-right">
                        <div className="flex items-center justify-end gap-1">
                          <Button
                            variant="ghost"
                            size="sm"
                            icon={Pencil}
                            onClick={() => abrirEditar(p)}
                            aria-label={t("Editar producto")}
                            className="text-surface-500 hover:text-primary-500"
                          >
                            {t("Editar")}
                          </Button>
                          <Button
                            variant="ghost"
                            size="sm"
                            icon={Trash2}
                            onClick={() => eliminar(p.id)}
                            aria-label={t("Descontinuar producto")}
                            className="text-danger-500 hover:text-danger-400"
                          >
                            {t("Descontinuar")}
                          </Button>
                        </div>
                      </Td>
                    </TableRow>
                    );
                  })
                }
                </TableBody>
              </Table>
          </div>
        )}
      </SectionCard>

      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — {nombre}", { nombre: almacenId ? (almacenes.find(a => String(a.id) === almacenId)?.nombre || t("Inventario General")) : t("Inventario General") })}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Inventario General")}</h2>
            <p className="text-surface-400 text-sm">
              {almacenId ? t("Filtrado por: {nombre}", { nombre: almacenes.find(a => String(a.id) === almacenId)?.nombre || t("Inventario General") }) : t("Todos los productos")}
              {" — "}{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}
            </p>
          </div>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-surface-700">
                <th className="text-left py-2 text-surface-400 font-medium">{t("Nombre")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Categoría")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Stock")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Stock Mín")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("P. Costo")}</th>
              </tr>
            </thead>
            <tbody>
              {filtrados.map((p) => (
                <tr key={p.id} className="border-b border-surface-700/50">
                  <td className="py-2 text-surface-50">{p.nombre}</td>
                  <td className="py-2 text-surface-500">{p.categoria || "—"}</td>
                  <td className="py-2 text-right text-surface-300 font-mono">{fmt2(p.cantidad_general)} {p.unidad_medida}</td>
                  <td className="py-2 text-right text-surface-500 font-mono">{fmt2(p.stock_minimo || 0)}</td>
                  <td className="py-2 text-right text-primary-500 font-mono">${p.precio_unitario.toFixed(2)}</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                <td colSpan={3} className="py-3 text-right">{t("Totales")}</td>
                <td className="py-3 text-right text-surface-500 font-mono"></td>
                <td className="py-3 text-right text-primary-500 font-mono">${filtrados.reduce((s, p) => s + p.precio_unitario * p.cantidad_general, 0).toFixed(2)}</td>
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
        title={editando ? t("Editar Producto") : t("Nuevo Producto")}
        size="lg"
      >
        <div className="grid grid-cols-2 gap-4">
          <Input
            label={t("Nombre")}
            value={form.nombre}
            onChange={(e) => {
              const val = e.target.value;
              const capitalized = val.charAt(0).toUpperCase() + val.slice(1);
              setForm({ ...form, nombre: capitalized });
            }}
            placeholder={t("Ej: Leche Entera 1L")}
            required
            className="col-span-2"
          />
          <Textarea
            label={t("Descripción")}
            value={form.descripcion}
            onChange={(e) => setForm({ ...form, descripcion: e.target.value })}
            placeholder={t("Descripción opcional")}
            rows={2}
            className="col-span-2"
          />
          <div ref={dropdownRef} className="relative">
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Categoría")}</label>
            <div className="flex gap-1">
              <Input
                value={form.categoria}
                onChange={(e) => setForm({ ...form, categoria: e.target.value })}
                placeholder={t("Ej: Lácteos")}
                className="flex-1"
              />
              <Button
                variant="ghost"
                size="icon"
                onClick={() => { cargarCategorias(); setShowCats(!showCats); }}
                aria-label={t("Listar categorías existentes")}
              >
                <List size={16} strokeWidth={1.5} className="text-primary-500" />
              </Button>
            </div>
            {showCats && categoriasExistentes.length > 0 && (
              <div className="absolute z-10 mt-1 w-full rounded-xl shadow-xl max-h-48 overflow-y-auto bg-surface-900 border border-surface-700">
                {categoriasExistentes.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => { setForm({ ...form, categoria: cat }); setShowCats(false); }}
                    className="w-full text-left px-3 py-2 text-sm text-surface-200 hover:bg-surface-800 transition-colors"
                  >
                    {cat}
                  </button>
                ))}
              </div>
            )}
          </div>
          <Input
            label={t("Precio Costo")}
            type="number"
            step="0.01"
            min="0.01"
            value={form.precio_unitario}
            onChange={(e) => setForm({ ...form, precio_unitario: e.target.value })}
            required
          />
          <Input
            label={editando && almacenId ? t("Cantidad (informativa)") : t("Cantidad Inicial")}
            type="number"
            step="0.01"
            min="0"
            value={form.cantidad_general}
            onChange={(e) => setForm({ ...form, cantidad_general: e.target.value })}
            required
            disabled={!!(editando && almacenId)}
            title={editando && almacenId ? t("El stock se mueve con Ingresar o Distribuir, no editando") : undefined}
          />
          <Input
            label={t("Stock Mínimo (opcional)")}
            type="number"
            step="0.01"
            min="0"
            value={form.stock_minimo}
            onChange={(e) => setForm({ ...form, stock_minimo: e.target.value })}
            placeholder={t("0 = sin alerta")}
          />
          <UnidadMedidaSelect
            value={form.unidad_medida}
            onChange={(u) => setForm({ ...form, unidad_medida: u })}
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowModal(false)}>{t("Cancelar")}</Button>
          <Button onClick={guardar}>{editando ? t("Guardar Cambios") : t("Crear Producto")}</Button>
        </div>
      </Modal>
    </div>
  );
}
