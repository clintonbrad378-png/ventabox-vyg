import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Settings, Search, Store, Printer, Download, Package, List, Check, FileSpreadsheet } from "lucide-react";
import { parseNum, a2, fmt2 } from "../utils/numbers";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import {
  Button, Input, Select, Textarea, Modal, SectionCard,
  Badge, PageHeader, EmptyState,
} from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import UnidadMedidaSelect from "../components/UnidadMedidaSelect";

export default function InventarioTienda() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const [items, setItems] = useState([]);
  const [almacenes, setAlmacenes] = useState([]);
  const [productosDisponibles, setProductosDisponibles] = useState([]);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [showTransfer, setShowTransfer] = useState(false);
  const [showNuevoProducto, setShowNuevoProducto] = useState(false);
  const [showAjuste, setShowAjuste] = useState(null);
  const [origenId, setOrigenId] = useState("");
  const [transfer, setTransfer] = useState({ product_id: "", cantidad: "", precio_venta: "", stock_minimo: "" });
  const [transferBusqueda, setTransferBusqueda] = useState("");
  const [ajusteCant, setAjusteCant] = useState("");
  const [ajustePrecio, setAjustePrecio] = useState("");
  const [ajusteStockMin, setAjusteStockMin] = useState("");
  const [loading, setLoading] = useState(true);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(null); // "pdf" | "excel" | null
  const [showCats, setShowCats] = useState(false);
  const [categoriasExistentes, setCategoriasExistentes] = useState([]);
  const [formProducto, setFormProducto] = useState({
    nombre: "", descripcion: "", categoria: "",
    precio_unitario: "", cantidad: "", unidad_medida: "Unidades",
    precio_venta: "", stock_minimo: "",
  });
  const dropdownRef = useRef(null);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setItems(await invoke("listar_inventario_tienda"));
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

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

  const categorias = [...new Set(items.map((i) => i.categoria).filter(Boolean))];

  const productosFiltrados = productosDisponibles.filter((p) =>
    p.nombre.toLowerCase().includes(transferBusqueda.toLowerCase())
  );

  const filtrados = items.filter((i) => {
    const matchNombre = i.nombre.toLowerCase().includes(busqueda.toLowerCase());
    const matchCat = !filtroCat || i.categoria === filtroCat;
    return matchNombre && matchCat;
  });

  async function abrirTransferir() {
    setOrigenId("");
    setTransfer({ product_id: "", cantidad: "", precio_venta: "", stock_minimo: "" });
    setTransferBusqueda("");
    try {
      setProductosDisponibles(await invoke("listar_inventario_general_disponible"));
    } catch (e) {
      error(String(e));
    }
    setShowTransfer(true);
  }

  async function abrirNuevoProducto() {
    setFormProducto({
      nombre: "", descripcion: "", categoria: "",
      precio_unitario: "", cantidad: "", unidad_medida: "Unidades",
      precio_venta: "", stock_minimo: "",
    });
    try {
      setCategoriasExistentes(await invoke("listar_categorias"));
    } catch (e) {
      error(String(e));
    }
    setShowNuevoProducto(true);
  }

  async function crearProductoYTransferir() {
    const { nombre, descripcion, categoria, precio_unitario, cantidad, unidad_medida, precio_venta, stock_minimo } = formProducto;
    if (!nombre.trim() || !precio_unitario || !precio_venta || !cantidad) {
      error(t("Nombre, precio costo, precio venta y cantidad son obligatorios"));
      return;
    }
    const pc = a2(parseNum(precio_unitario));
    const cant = a2(parseNum(cantidad));
    const pv = a2(parseNum(precio_venta));
    if (!(pc > 0)) { error(t("El precio costo debe ser mayor a 0")); return; }
    if (!(pv > 0)) { error(t("El precio venta debe ser mayor a 0")); return; }
    if (!(cant > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }

    try {
      const sm = stock_minimo ? a2(parseNum(stock_minimo)) : null;
      await invoke("crear_producto_y_transferir_a_tienda", {
        input: {
          nombre: nombre.trim(),
          descripcion: descripcion.trim() || null,
          categoria: categoria.trim() || null,
          precio_unitario: pc,
          cantidad: cant,
          unidad_medida,
          precio_venta: pv,
          stock_minimo: sm,
        },
      });
      success(t("Producto creado y transferido a tienda correctamente"));
      setShowNuevoProducto(false);
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  async function cambiarOrigen(id) {
    setOrigenId(id);
    setTransfer({ product_id: "", cantidad: "", precio_venta: "", stock_minimo: "" });
    setTransferBusqueda("");
    try {
      if (id) {
        const items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(id) });
        setProductosDisponibles(items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
        })));
      } else {
        setProductosDisponibles(await invoke("listar_inventario_general_disponible"));
      }
    } catch (e) {
      error(String(e));
    }
  }

  async function hacerTransferencia() {
    if (!transfer.product_id || !transfer.cantidad || !transfer.precio_venta) return;
    try {
      if (origenId) {
        const sm = transfer.stock_minimo ? a2(parseNum(transfer.stock_minimo)) : null;
        await invoke("transferir_desde_almacen", {
          input: {
            warehouse_id: parseInt(origenId),
            product_id: parseInt(transfer.product_id),
            cantidad: a2(parseNum(transfer.cantidad)),
            precio_venta: a2(parseNum(transfer.precio_venta)),
            stock_minimo: sm,
          },
        });
        success(t("Producto transferido desde el almacén"));
      } else {
        const sm = transfer.stock_minimo ? a2(parseNum(transfer.stock_minimo)) : null;
        await invoke("transferir_a_tienda", {
          input: {
            product_id: parseInt(transfer.product_id),
            cantidad: a2(parseNum(transfer.cantidad)),
            precio_venta: a2(parseNum(transfer.precio_venta)),
            stock_minimo: sm,
          },
        });
        success(t("Producto transferido correctamente"));
      }
      setShowTransfer(false);
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  function abrirAjuste(item) {
    setShowAjuste(item);
    setAjusteCant(String(item.cantidad));
    setAjustePrecio(String(item.precio_venta));
    setAjusteStockMin(String(item.stock_minimo || ""));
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
    return {
      title: t("Inventario Tienda"),
      subtitle: new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
      columns: [
        { header: t("Nombre"), align: "left", width: 0.2 },
        { header: t("Categoría"), align: "left", width: 0.12 },
        { header: t("Stock"), align: "right", width: 0.1 },
        { header: t("P. Venta"), align: "right", width: 0.14 },
        { header: t("P. Costo"), align: "right", width: 0.12 },
        { header: t("Ganancia"), align: "right", width: 0.12 },
        { header: t("Origen"), align: "left", width: 0.2 },
      ],
      rows: filtrados.map(item => [
        item.nombre,
        item.categoria || "—",
        `${fmt2(item.cantidad)} ${item.unidad_medida}`,
        `$${item.precio_venta.toFixed(2)}`,
        `$${item.precio_unitario.toFixed(2)}`,
        `$${(item.precio_venta - item.precio_unitario).toFixed(2)}`,
        item.origen_almacen || "—",
      ]),
      footer: [
        t("Totales"),
        "",
        filtrados.reduce((s, i) => s + i.cantidad, 0).toFixed(2),
        `$${filtrados.reduce((s, i) => s + i.precio_venta * i.cantidad, 0).toFixed(2)}`,
        `$${filtrados.reduce((s, i) => s + i.precio_unitario * i.cantidad, 0).toFixed(2)}`,
        `$${filtrados.reduce((s, i) => s + (i.precio_venta - i.precio_unitario) * i.cantidad, 0).toFixed(2)}`,
        "",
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

  async function guardarAjuste() {
    const nuevaCant = a2(parseNum(ajusteCant));
    if (!(nuevaCant >= 0)) {
      error(t("Ingresa una cantidad válida (puede ser 0 o decimal)"));
      return;
    }
    try {
      const pv = ajustePrecio.trim() ? a2(parseNum(ajustePrecio)) : undefined;
      const sm = ajusteStockMin.trim() ? a2(parseNum(ajusteStockMin)) : null;
      const result = await invoke("ajustar_stock_tienda", { id: showAjuste.id, cantidad: nuevaCant, precioVenta: pv, stockMinimo: sm });
      if (result === null) {
        setItems(prev => prev.filter(i => i.id !== showAjuste.id));
      } else {
        setItems(prev => prev.map(i => i.id === showAjuste.id ? result : i));
      }
      success(t("Stock ajustado correctamente"));
      setShowAjuste(null);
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
      <PageHeader
        icon={Store}
        title={t("Inventario Tienda")}
        subtitle={t("Aquí ves lo que puedes vender. Busca, agrega o trae productos del almacén.")}
        actions={(
          <>
            <Button variant="outline" icon={Printer} onClick={printPreview} disabled={loading}>{t("Imprimir / Guardar")}</Button>
            <Button variant="secondary" icon={Package} onClick={abrirNuevoProducto}>{t("Agregar producto")}</Button>
            <Button onClick={abrirTransferir} icon={Plus}>{t("Traer del almacén")}</Button>
          </>
        )}
      />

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
      </div>

      <div className="flex-1 min-h-0">
        {loading ? (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
            {[1,2,3,4,5,6].map(i => (
              <div key={i} className="animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50 p-5 h-48" />
            ))}
          </div>
        ) : filtrados.length === 0 ? (
          <div className="rounded-2xl border border-surface-700 p-8 text-center text-surface-500 bg-surface-800/50">
            <Store className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p>{busqueda || filtroCat ? t("No hay resultados para tu búsqueda") : t("No hay productos en la tienda")}</p>
          </div>
        ) : (
          <div className="overflow-y-auto h-full">
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
            {filtrados.map((item) => {
              const ganancia = item.precio_venta - item.precio_unitario;
              const bajoStock = item.cantidad <= (item.stock_minimo || 0) && item.stock_minimo > 0;
              return (
                <div
                  key={item.id}
                  className="rounded-2xl border border-surface-700 p-5 bg-surface-800/50 hover:border-primary-500/30 transition-colors shadow-sm"
                >
                  <div className="flex items-start justify-between mb-4">
                    <div className="min-w-0 pr-3">
                      <h3 className="font-semibold text-surface-50 truncate">{item.nombre}</h3>
                      {item.categoria && <Badge variant="outline" size="sm" className="mt-1">{item.categoria}</Badge>}
                    </div>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => abrirAjuste(item)}
                      aria-label={t("Ajustar stock")}
                      className="text-surface-500 hover:text-surface-200"
                    >
                      <Settings size={16} strokeWidth={1.5} />
                    </Button>
                  </div>
                  <div className="grid grid-cols-2 gap-3 mb-4 text-sm">
                    <div>
                      <p className="text-surface-500 text-xs font-medium">{t("Stock")}</p>
                      <p className={`text-xl font-bold font-mono ${bajoStock ? "text-danger-500" : "text-primary-500"}`}>
                        {fmt2(item.cantidad)}
                      </p>
                      {bajoStock && <Badge variant="danger" size="sm" dot className="mt-1">{t("Stock bajo")}</Badge>}
                    </div>
                    <div className="text-right">
                      <p className="text-surface-500 text-xs font-medium">{t("P. Venta")}</p>
                      <p className="text-surface-100 font-mono font-semibold">${item.precio_venta.toFixed(2)}</p>
                    </div>
                    <div>
                      <p className="text-surface-500 text-xs font-medium">{t("P. Costo")}</p>
                      <p className="text-surface-300 font-mono">${item.precio_unitario.toFixed(2)}</p>
                    </div>
                    <div className="text-right">
                      <p className="text-surface-500 text-xs font-medium">{t("Ganancia/ud")}</p>
                      <p className={`font-mono font-semibold ${ganancia > 0 ? "text-success-500" : "text-danger-500"}`}>
                        ${ganancia.toFixed(2)}
                      </p>
                    </div>
                  </div>
                  <div className="pt-3 border-t border-surface-700 flex items-center justify-between">
                    <span className="text-xs text-surface-500">
                      {t("{unidad} • Min: {min}", { unidad: item.unidad_medida, min: fmt2(item.stock_minimo || 0) })}
                    </span>
                    {item.origen_almacen && (
                      <Badge variant="primary" size="sm" dot>
                        {item.origen_almacen}
                      </Badge>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
          </div>
        )}
      </div>

      <Modal
        isOpen={showNuevoProducto}
        onClose={() => setShowNuevoProducto(false)}
        title={t("Nuevo Producto para Tienda")}
        size="lg"
      >
        <div className="grid grid-cols-2 gap-4">
          <Input
            label={t("Nombre")}
            value={formProducto.nombre}
            onChange={(e) => {
              const val = e.target.value;
              const capitalized = val.charAt(0).toUpperCase() + val.slice(1);
              setFormProducto({ ...formProducto, nombre: capitalized });
            }}
            placeholder={t("Ej: Leche Entera 1L")}
            required
            className="col-span-2"
          />
          <Textarea
            label={t("Descripción")}
            value={formProducto.descripcion}
            onChange={(e) => setFormProducto({ ...formProducto, descripcion: e.target.value })}
            placeholder={t("Descripción opcional")}
            rows={2}
            className="col-span-2"
          />
          <div ref={dropdownRef} className="relative">
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Categoría")}</label>
            <div className="flex gap-1">
              <Input
                value={formProducto.categoria}
                onChange={(e) => setFormProducto({ ...formProducto, categoria: e.target.value })}
                placeholder={t("Ej: Lácteos")}
                className="flex-1"
              />
              <Button
                variant="ghost"
                size="icon"
                onClick={() => { setShowCats(!showCats); }}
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
                    onClick={() => { setFormProducto({ ...formProducto, categoria: cat }); setShowCats(false); }}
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
            value={formProducto.precio_unitario}
            onChange={(e) => setFormProducto({ ...formProducto, precio_unitario: e.target.value })}
            required
          />
          <Input
            label={t("Precio Venta")}
            type="number"
            step="0.01"
            min="0.01"
            value={formProducto.precio_venta}
            onChange={(e) => setFormProducto({ ...formProducto, precio_venta: e.target.value })}
            required
          />
          <Input
            label={t("Cantidad")}
            type="number"
            step="0.01"
            min="0.01"
            value={formProducto.cantidad}
            onChange={(e) => setFormProducto({ ...formProducto, cantidad: e.target.value })}
            required
          />
          <Input
            label={t("Stock Mínimo (opcional)")}
            type="number"
            step="0.01"
            min="0"
            value={formProducto.stock_minimo}
            onChange={(e) => setFormProducto({ ...formProducto, stock_minimo: e.target.value })}
            placeholder={t("0 = sin alerta")}
          />
          <UnidadMedidaSelect
            value={formProducto.unidad_medida}
            onChange={(u) => setFormProducto({ ...formProducto, unidad_medida: u })}
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowNuevoProducto(false)}>{t("Cancelar")}</Button>
          <Button onClick={crearProductoYTransferir}>
            {t("Crear y Transferir a Tienda")}
          </Button>
        </div>
      </Modal>

      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — Inventario Tienda")}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Inventario Tienda")}</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}</p>
          </div>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-surface-700">
                <th className="text-left py-2 text-surface-400 font-medium">{t("Nombre")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Categoría")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Stock")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("P. Venta")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("P. Costo")}</th>
                <th className="text-right py-2 text-surface-400 font-medium">{t("Ganancia")}</th>
                <th className="text-left py-2 text-surface-400 font-medium">{t("Origen")}</th>
              </tr>
            </thead>
            <tbody>
              {filtrados.map((item) => {
                const ganancia = item.precio_venta - item.precio_unitario;
                return (
                  <tr key={item.id} className="border-b border-surface-700/50">
                    <td className="py-2 text-surface-50">{item.nombre}</td>
                    <td className="py-2 text-surface-500">{item.categoria || "—"}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad)} {item.unidad_medida}</td>
                    <td className="py-2 text-right text-surface-100 font-mono">${item.precio_venta.toFixed(2)}</td>
                    <td className="py-2 text-right text-surface-400 font-mono">${item.precio_unitario.toFixed(2)}</td>
                    <td className={`py-2 text-right font-mono ${ganancia > 0 ? "text-success-500" : "text-danger-500"}`}>${ganancia.toFixed(2)}</td>
                    <td className="py-2 text-surface-500">{item.origen_almacen || "—"}</td>
                  </tr>
                );
              })}
            </tbody>
            <tfoot>
              <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                <td colSpan={3} className="py-3 text-right">{t("Totales")}</td>
                <td className="py-3 text-right text-surface-100 font-mono">${filtrados.reduce((s, i) => s + i.precio_venta * i.cantidad, 0).toFixed(2)}</td>
                <td className="py-3 text-right text-surface-400 font-mono">${filtrados.reduce((s, i) => s + i.precio_unitario * i.cantidad, 0).toFixed(2)}</td>
                <td className="py-3 text-right text-success-500 font-mono">${filtrados.reduce((s, i) => s + (i.precio_venta - i.precio_unitario) * i.cantidad, 0).toFixed(2)}</td>
                <td></td>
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
        isOpen={showTransfer}
        onClose={() => setShowTransfer(false)}
        title={t("Transferir a Tienda")}
        size="lg"
      >
        <div className="space-y-4">
          <Select
            label={t("Origen")}
            value={origenId}
            onChange={(e) => cambiarOrigen(e.target.value)}
            options={almacenOptions}
          />
          <div>
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Producto")}</label>
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 mb-2">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                value={transferBusqueda}
                onChange={(e) => setTransferBusqueda(e.target.value)}
                placeholder={t("Buscar producto por nombre...")}
                className="flex-1 bg-transparent border-none outline-none text-surface-50 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
            </div>
            {productosDisponibles.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-4 rounded-xl border border-surface-700 bg-surface-800/50">
                {t("No hay productos disponibles en este origen")}
              </p>
            ) : (
              <>
                {transferBusqueda && (
                  <p className="text-xs text-surface-500 mb-1">
                    {t("Mostrando {visibles} de {total} productos", { visibles: productosFiltrados.length, total: productosDisponibles.length })}
                  </p>
                )}
                <div className="max-h-60 overflow-y-auto rounded-xl border border-surface-700 bg-surface-800/50">
                  {productosFiltrados.length === 0 ? (
                    <p className="text-center text-surface-500 text-sm py-4">{t("Sin resultados")}</p>
                  ) : (
                    productosFiltrados.map((p) => {
                      const selected = String(p.id) === transfer.product_id;
                      return (
                        <button
                          key={p.id}
                          type="button"
                          onClick={() => setTransfer({ ...transfer, product_id: String(p.id) })}
                          className={`w-full text-left px-3 py-2 text-sm transition-colors flex items-center justify-between gap-2 ${
                            selected
                              ? "bg-primary-500/20 text-primary-300"
                              : "text-surface-200 hover:bg-surface-700/50"
                          }`}
                        >
                          <span className="truncate">{p.nombre}</span>
                          <span className="flex items-center gap-3 shrink-0 text-xs">
                            <span className="text-surface-500">{t("Costo: {monto}", { monto: `$${Number(p.precio_unitario).toFixed(2)}` })}</span>
                            <span className="text-surface-500">{t("Stock: {n} {unidad}", { n: fmt2(p.cantidad_general), unidad: p.unidad_medida })}</span>
                          </span>
                          {selected && <Check size={14} className="text-primary-400 shrink-0" />}
                        </button>
                      );
                    })
                  )}
                </div>
              </>
            )}
          </div>
          <Input
            label={t("Cantidad")}
            type="number"
            step="0.01"
            min="0.01"
            value={transfer.cantidad}
            onChange={(e) => setTransfer({ ...transfer, cantidad: e.target.value })}
            placeholder="0"
            required
          />
          <Input
            label={t("Precio de Venta")}
            type="number"
            step="0.01"
            min="0.01"
            value={transfer.precio_venta}
            onChange={(e) => setTransfer({ ...transfer, precio_venta: e.target.value })}
            placeholder="0.00"
            required
          />
          <Input
            label={t("Stock Mínimo (opcional)")}
            type="number"
            step="0.01"
            min="0"
            value={transfer.stock_minimo}
            onChange={(e) => setTransfer({ ...transfer, stock_minimo: e.target.value })}
            placeholder={t("0 = sin alerta")}
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowTransfer(false)}>{t("Cancelar")}</Button>
          <Button onClick={hacerTransferencia}>{t("Transferir")}</Button>
        </div>
      </Modal>

      <Modal
        isOpen={!!showAjuste}
        onClose={() => setShowAjuste(null)}
        title={t("Ajustar: {nombre}", { nombre: showAjuste?.nombre })}
        size="sm"
      >
        <div className="space-y-4">
          <Input
            label={t("Nueva cantidad ({unidad})", { unidad: showAjuste?.unidad_medida })}
            type="number"
            step="0.01"
            min="0"
            value={ajusteCant}
            onChange={(e) => setAjusteCant(e.target.value)}
          />
          <Input
            label={t("Precio de Venta ($)")}
            type="number"
            step="0.01"
            min="0.01"
            value={ajustePrecio}
            onChange={(e) => setAjustePrecio(e.target.value)}
          />
          <Input
            label={t("Stock Mínimo")}
            type="number"
            step="0.01"
            min="0"
            value={ajusteStockMin}
            onChange={(e) => setAjusteStockMin(e.target.value)}
            placeholder={t("0 = sin alerta")}
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowAjuste(null)}>{t("Cancelar")}</Button>
          <Button onClick={guardarAjuste}>{t("Guardar")}</Button>
        </div>
      </Modal>
    </div>
  );
}
