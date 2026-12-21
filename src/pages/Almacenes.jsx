import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Warehouse, Plus, Trash2, RefreshCw, Search, Store,
  Truck, PackagePlus, Send, Check, Pencil, Printer,
  Download, List, X, Lock, FileSpreadsheet, CalendarDays,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { fmt2, parseNum, a2 } from "../utils/numbers";
import { Button, Input, Select, Textarea, Modal, Badge, SectionCard, CollapsibleSection } from "../components/ui";
import { applyDocumentPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";
import UnidadMedidaSelect from "../components/UnidadMedidaSelect";

export default function Almacenes() {
  const { success, error } = useToast();
  const { t, lang } = useLang();

  const [almacenes, setAlmacenes] = useState([]);
  const [loading, setLoading] = useState(true);
  const [selectedId, setSelectedId] = useState(null);
  const [inventario, setInventario] = useState([]);
  const [loadingInv, setLoadingInv] = useState(false);
  const [resumen, setResumen] = useState([]);
  const [cargandoResumen, setCargandoResumen] = useState(false);
  const [errorResumen, setErrorResumen] = useState(null);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [soloConStock, setSoloConStock] = useState(() => {
    const saved = localStorage.getItem("vb_almacen_solo_stock");
    return saved === null ? true : saved === "true";
  });
  const [negocios, setNegocios] = useState([]);
  const [esPro, setEsPro] = useState(false);
  const [activandoId, setActivandoId] = useState(null);

  // Crear almacén
  const [showCrear, setShowCrear] = useState(false);
  const [nuevoNombre, setNuevoNombre] = useState("");

  // Entrar stock al almacén (catálogo completo como el principal)
  const [showEntrar, setShowEntrar] = useState(false);
  const [catalogo, setCatalogo] = useState([]);
  const [entrarBusqueda, setEntrarBusqueda] = useState("");
  const [entrarFiltroCat, setEntrarFiltroCat] = useState("");
  const [entrarForm, setEntrarForm] = useState({ product_id: "", cantidad: "", nuevo_costo: "" });

  // Nuevo / editar producto (formulario completo como el principal)
  const [showProdModal, setShowProdModal] = useState(false);
  const [editando, setEditando] = useState(null);
  const [showCats, setShowCats] = useState(false);
  const [categoriasExistentes, setCategoriasExistentes] = useState([]);
  const [formProd, setFormProd] = useState({
    nombre: "", descripcion: "", categoria: "",
    precio_unitario: "", cantidad_general: "", unidad_medida: "Unidades",
    stock_minimo: "",
  });
  const dropdownRef = useRef(null);

  // Imprimir / PDF
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [printing, setPrinting] = useState(false);
  const [exportando, setExportando] = useState(null); // "pdf" | "excel" | null

  // Distribuir (a tienda principal o a un punto de venta)
  const [showDistribuir, setShowDistribuir] = useState(null); // item de inventario
  const [destinoTipo, setDestinoTipo] = useState("tienda"); // tienda | negocio
  const [destinoNegocioId, setDestinoNegocioId] = useState("");
  const [distForm, setDistForm] = useState({ cantidad: "", precio_venta: "", stock_minimo: "" });
  const [distribuyendo, setDistribuyendo] = useState(false);

  const almacenSel = almacenes.find((a) => a.id === selectedId && !a.bloqueado) || null;
  const almacenSelId = almacenSel ? almacenSel.id : null;

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      // La consulta de licencia sincroniza los bloqueos del plan antes de
      // listar: así la UI ve el estado real aunque la licencia haya cambiado.
      const estado = await invoke("obtener_estado_licencia").catch(() => null);
      const [lista, negs] = await Promise.all([
        invoke("listar_almacenes"),
        invoke("listar_negocios").catch(() => []),
      ]);
      const almacenesLista = lista || [];
      setEsPro(!!estado?.es_pro);
      setAlmacenes(almacenesLista);
      setNegocios(negs || []);
      // Preferir siempre un almacén habilitado por el plan; si el
      // seleccionado quedó bloqueado, pasar al primero disponible.
      setSelectedId((prev) => {
        const actual = almacenesLista.find((a) => a.id === prev);
        if (actual && !actual.bloqueado) return prev;
        const preferido = almacenesLista.find((a) => !a.bloqueado) || almacenesLista[0];
        return preferido ? preferido.id : null;
      });
      if (!almacenesLista.length) {
        setInventario([]);
      }
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  const cargarInventario = useCallback(async () => {
    if (!selectedId) {
      setInventario([]);
      return;
    }
    setLoadingInv(true);
    try {
      const data = await invoke("listar_inventario_almacen", { warehouseId: selectedId });
      setInventario(data || []);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingInv(false);
    }
  }, [selectedId, error]);

  // Resumen del día del almacén seleccionado. El comando valida que el
  // almacén sea operable, por eso solo se llama si almacenSel existe.
  const cargarResumen = useCallback(async () => {
    if (!almacenSelId) {
      setResumen([]);
      setErrorResumen(null);
      return;
    }
    setCargandoResumen(true);
    setErrorResumen(null);
    try {
      const data = await invoke("resumen_diario_almacen", { warehouseId: almacenSelId });
      setResumen(data || []);
    } catch (e) {
      setResumen([]);
      setErrorResumen(String(e));
    } finally {
      setCargandoResumen(false);
    }
  }, [almacenSelId]);

  useEffect(() => { cargar(); }, [cargar]);
  useEffect(() => { cargarInventario(); }, [cargarInventario]);
  useEffect(() => { cargarResumen(); }, [cargarResumen]);

  useEffect(() => {
    function handleClickOutside(e) {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target)) {
        setShowCats(false);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  function toggleSoloConStock() {
    const nuevo = !soloConStock;
    setSoloConStock(nuevo);
    localStorage.setItem("vb_almacen_solo_stock", String(nuevo));
  }

  const categorias = [...new Set(inventario.map((i) => i.categoria).filter(Boolean))];
  const categoriasCatalogo = [...new Set(catalogo.map((p) => p.categoria).filter(Boolean))];

  const filtrado = inventario.filter((i) => {
    const matchStock = !soloConStock || i.cantidad > 0;
    const matchNombre = i.nombre.toLowerCase().includes(busqueda.toLowerCase());
    const matchCat = !filtroCat || i.categoria === filtroCat;
    return matchNombre && matchCat && matchStock;
  });

  const catalogoFiltrado = catalogo.filter((p) => {
    const matchNombre = p.nombre.toLowerCase().includes(entrarBusqueda.toLowerCase());
    const matchCat = !entrarFiltroCat || p.categoria === entrarFiltroCat;
    return matchNombre && matchCat;
  });

  async function crear() {
    if (!nuevoNombre.trim()) return;
    try {
      const creado = await invoke("crear_almacen", { nombre: nuevoNombre.trim() });
      success(t("Almacén creado correctamente"));
      setShowCrear(false);
      setNuevoNombre("");
      setSelectedId(creado.id);
      await cargar();
    } catch (e) {
      error(String(e));
    }
  }

  async function activarAlmacenPlan(almacen) {
    setActivandoId(almacen.id);
    try {
      await invoke("activar_almacen_plan", { id: almacen.id });
      success(t("Almacén activado. Los demás quedan bloqueados hasta nueva renovación Pro."));
      setSelectedId(almacen.id);
      await cargar();
    } catch (e) {
      error(String(e));
    } finally {
      setActivandoId(null);
    }
  }

  async function eliminar(id) {
    if (!confirm(t("¿Eliminar este almacén? Todo su inventario se perderá."))) return;
    try {
      await invoke("eliminar_almacen", { id });
      success(t("Almacén eliminado"));
      if (selectedId === id) {
        setSelectedId(null);
        setInventario([]);
      }
      // Recarga con el estado de licencia actualizado: si se borró el único
      // almacén extra activo, el backend habilita otro de los bloqueados.
      await cargar();
      cargarInventario();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Entrar stock al almacén (catálogo completo) ----
  async function abrirEntrar() {
    setEntrarForm({ product_id: "", cantidad: "", nuevo_costo: "" });
    setEntrarBusqueda("");
    setEntrarFiltroCat("");
    try {
      const cat = await invoke("listar_productos_para_almacen", { warehouseId: selectedId });
      setCatalogo(cat || []);
    } catch (e) {
      error(String(e));
    }
    setShowEntrar(true);
  }

  async function handleEntrar() {
    if (!entrarForm.product_id || !entrarForm.cantidad) {
      error(t("Selecciona un producto e ingresa una cantidad"));
      return;
    }
    const cant = a2(parseNum(entrarForm.cantidad));
    if (!(cant > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }
    try {
      const costo = entrarForm.nuevo_costo ? a2(parseNum(entrarForm.nuevo_costo)) : null;
      const msg = await invoke("entrar_a_almacen", {
        input: {
          warehouse_id: selectedId,
          product_id: parseInt(entrarForm.product_id),
          cantidad: cant,
          nuevo_costo: costo,
        },
      });
      success(msg);
      setShowEntrar(false);
      cargarInventario();
      cargarResumen();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Nuevo / editar producto (formulario completo como el principal) ----
  async function cargarCategorias() {
    try {
      setCategoriasExistentes(await invoke("listar_categorias"));
    } catch {
      setCategoriasExistentes([]);
    }
  }

  function abrirNuevoProducto() {
    setEditando(null);
    setFormProd({
      nombre: "", descripcion: "", categoria: "",
      precio_unitario: "", cantidad_general: "", unidad_medida: "Unidades",
      stock_minimo: "",
    });
    setShowCats(false);
    cargarCategorias();
    setShowProdModal(true);
  }

  function abrirEditar(item) {
    setEditando(item);
    setFormProd({
      nombre: item.nombre,
      descripcion: item.descripcion || "",
      categoria: item.categoria || "",
      precio_unitario: String(item.precio_unitario),
      // El stock del almacén no se edita aquí: se envía el stock general
      // del producto para que editar_producto no lo sobrescriba.
      cantidad_general: String(item.cantidad_general ?? item.cantidad ?? 0),
      unidad_medida: item.unidad_medida,
      stock_minimo: String(item.stock_minimo || ""),
    });
    setShowCats(false);
    cargarCategorias();
    setShowProdModal(true);
  }

  async function guardarProducto() {
    if (!formProd.nombre.trim() || !formProd.precio_unitario) {
      error(t("Nombre y precio son obligatorios"));
      return;
    }
    const precio = a2(parseNum(formProd.precio_unitario));
    const cantidad = a2(parseNum(formProd.cantidad_general) || 0);
    if (!(precio > 0)) { error(t("El precio debe ser mayor a 0")); return; }
    if (!(cantidad >= 0)) { error(t("La cantidad no puede ser negativa")); return; }

    const input = {
      nombre: formProd.nombre.trim(),
      descripcion: formProd.descripcion.trim() || null,
      categoria: formProd.categoria.trim() || null,
      precio_unitario: precio,
      cantidad_general: cantidad,
      unidad_medida: formProd.unidad_medida,
      stock_minimo: formProd.stock_minimo ? a2(parseNum(formProd.stock_minimo)) : null,
    };

    try {
      if (editando) {
        // Edita el producto global (igual que en el inventario general):
        // nombre, descripción, categoría, costo, unidad y stock mínimo.
        // El stock del almacén se ajusta con Entrar/Distribuir, no aquí.
        await invoke("editar_producto", { id: editando.product_id, input });
        success(t("Producto actualizado correctamente"));
      } else {
        await invoke("crear_producto_en_almacen", { warehouseId: selectedId, input });
        success(t("Producto creado en el almacén correctamente"));
      }
      setShowProdModal(false);
      cargarInventario();
      cargarResumen();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Distribuir ----
  function abrirDistribuir(item) {
    setShowDistribuir(item);
    setDestinoTipo("tienda");
    const negocioDestino = negocios.find((n) => !n.bloqueado);
    setDestinoNegocioId(negocioDestino ? String(negocioDestino.id) : "");
    setDistForm({ cantidad: "", precio_venta: "", stock_minimo: "" });
  }

  async function handleDistribuir() {
    if (!showDistribuir) return;
    const cant = a2(parseNum(distForm.cantidad));
    const pv = a2(parseNum(distForm.precio_venta));
    if (!(cant > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }
    if (!(pv > 0)) { error(t("El precio de venta debe ser mayor a 0")); return; }
    if (cant > showDistribuir.cantidad) {
      error(t("Stock insuficiente en el almacén"));
      return;
    }
    if (destinoTipo === "negocio" && !destinoNegocioId) {
      error(t("Selecciona el punto de venta destino"));
      return;
    }
    const sm = distForm.stock_minimo ? a2(parseNum(distForm.stock_minimo)) : null;
    setDistribuyendo(true);
    try {
      let msg;
      if (destinoTipo === "tienda") {
        msg = await invoke("transferir_desde_almacen", {
          input: {
            warehouse_id: selectedId,
            product_id: showDistribuir.product_id,
            cantidad: cant,
            precio_venta: pv,
            stock_minimo: sm,
          },
        });
      } else {
        msg = await invoke("transferir_desde_almacen_a_negocio", {
          input: {
            warehouse_id: selectedId,
            negocio_id: parseInt(destinoNegocioId),
            product_id: showDistribuir.product_id,
            cantidad: cant,
            precio_venta: pv,
            stock_minimo: sm,
          },
        });
      }
      success(msg);
      setShowDistribuir(null);
      cargarInventario();
      cargarResumen();
    } catch (e) {
      error(String(e));
    } finally {
      setDistribuyendo(false);
    }
  }

  async function eliminarProducto(productId) {
    if (!confirm(t("¿Eliminar este producto del almacén?"))) return;
    try {
      await invoke("eliminar_producto_de_almacen", { productId, warehouseId: selectedId });
      success(t("Producto eliminado del almacén"));
      cargarInventario();
      cargarResumen();
    } catch (e) {
      error(String(e));
    }
  }

  async function limpiarSinStock() {
    if (!confirm(t("¿Eliminar todos los productos sin stock de este almacén?"))) return;
    try {
      const count = await invoke("descontinuar_sin_stock_almacen", { warehouseId: selectedId });
      success(count > 0 ? t("{count} producto(s) eliminado(s)", { count }) : t("No hay productos sin stock"));
      cargarInventario();
      cargarResumen();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Imprimir / PDF (hoja grande A4, igual que el principal) ----
  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadExport() {
    return {
      title: `${t("Almacén")}: ${almacenSel?.nombre || ""}`,
      subtitle: new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
      columns: [
        { header: t("Nombre"), align: "left", width: 0.3 },
        { header: t("Categoría"), align: "left", width: 0.15 },
        { header: t("Stock"), align: "right", width: 0.15 },
        { header: t("Stock Mín"), align: "right", width: 0.12 },
        { header: t("P. Costo"), align: "right", width: 0.28 },
      ],
      rows: filtrado.map((p) => [
        p.nombre,
        p.categoria || "—",
        `${fmt2(p.cantidad)} ${p.unidad_medida}`,
        `${fmt2(p.stock_minimo || 0)}`,
        `$${Number(p.precio_unitario).toFixed(2)}`,
      ]),
      footer: [
        t("Totales"),
        "",
        filtrado.reduce((s, p) => s + p.cantidad, 0).toFixed(2),
        "",
        `$${filtrado.reduce((s, p) => s + p.precio_unitario * p.cantidad, 0).toFixed(2)}`,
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

  const destinoNegocioOptions = negocios
    .filter((n) => !n.bloqueado)
    .map((n) => ({ value: String(n.id), label: n.nombre }));
  const prodEntrarSel = catalogo.find((p) => String(p.id) === entrarForm.product_id);
  const extrasActivos = almacenes.filter((a) => !a.bloqueado).length;
  const limiteAlcanzado = !esPro && extrasActivos >= 1;

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Warehouse size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Almacenes")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">
            {t("Guarda stock aquí y distribúyelo a la tienda principal o a tus puntos de venta")}
          </p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Button variant="outline" icon={RefreshCw} onClick={() => { cargar(); cargarInventario(); cargarResumen(); }} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button
            onClick={() => { setNuevoNombre(""); setShowCrear(true); }}
            icon={Plus}
            disabled={limiteAlcanzado}
            title={limiteAlcanzado ? t("El Plan Básico solo permite 1 almacén extra activo. Activa el Plan Pro para crear más.") : undefined}
          >
            {t("Nuevo Almacén")}
          </Button>
        </div>
      </div>

      <div className={`rounded-xl border px-4 py-3 text-sm flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2 shrink-0 ${esPro ? "border-primary-500/30 bg-primary-500/5 text-primary-300" : "border-warning-500/30 bg-warning-500/5 text-warning-500"}`}>
        <span>
          {esPro
            ? t("Plan Pro activo: puedes crear y operar negocios y almacenes sin límite. Los puntos WiFi dependen del cupo de cajas de la licencia (cajas extra).")
            : t("Plan Básico: solo puedes mantener 1 almacén extra activo. Los demás quedan bloqueados sin borrar sus datos; elige cuál mantener o activa el Plan Pro.")}
        </span>
        {!esPro && limiteAlcanzado && <Badge variant="warning" size="sm">{t("Límite del Plan Básico alcanzado")}</Badge>}
      </div>

      {/* Selector de almacenes */}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4 shrink-0">
        {loading ? (
          [1, 2, 3].map((i) => (
            <div key={i} className="animate-pulse h-24 rounded-xl bg-surface-800/50 border border-surface-700" />
          ))
        ) : almacenes.length === 0 ? (
          <div className="col-span-full text-center py-16 text-surface-500 rounded-2xl border border-surface-700 bg-surface-800/50">
            <Warehouse className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p className="text-lg font-medium">{t("No hay almacenes")}</p>
            <p className="text-sm mt-1">{t("Crea tu primer almacén para empezar a distribuir")}</p>
          </div>
        ) : (
          almacenes.map((a) => {
            const bloqueado = !!a.bloqueado;
            const activo = !bloqueado && a.id === selectedId;
            return (
              <div
                key={a.id}
                onClick={bloqueado ? undefined : () => { setSelectedId(a.id); setBusqueda(""); setFiltroCat(""); }}
                className={`rounded-xl border p-5 flex flex-col gap-3 transition-colors ${
                  bloqueado
                    ? "border-warning-500/40 bg-warning-500/5"
                    : activo
                      ? "border-primary-500/50 bg-primary-500/5 cursor-pointer"
                      : "border-surface-700 bg-surface-800/50 hover:border-primary-500/30 cursor-pointer"
                }`}
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <h3 className="font-semibold text-surface-50 flex items-center gap-2 flex-wrap">
                      {a.nombre}
                      {bloqueado ? (
                        <Badge variant="warning" size="xs" icon={Lock}>{t("Bloqueado")}</Badge>
                      ) : activo ? (
                        <Badge variant="primary" size="xs">{t("Seleccionado")}</Badge>
                      ) : null}
                    </h3>
                    <p className="text-xs text-surface-500 mt-1">{t("Creado: {fecha}", { fecha: a.created_at?.slice(0, 10) })}</p>
                  </div>
                  <button
                    onClick={(e) => { e.stopPropagation(); eliminar(a.id); }}
                    className="text-surface-500 hover:text-danger-500 p-2 rounded-lg hover:bg-danger-500/10 transition-colors shrink-0"
                    aria-label={t("Eliminar almacén")}
                  >
                    <Trash2 size={16} strokeWidth={1.5} />
                  </button>
                </div>
                {bloqueado && (
                  <>
                    <p className="text-xs text-warning-500 bg-warning-500/10 border border-warning-500/20 rounded-lg px-3 py-2">
                      {t("Bloqueado por el límite del Plan Básico. Sus datos se conservan; elige «Mantener activo» para usarlo o activa el Plan Pro.")}
                    </p>
                    <Button
                      variant="primary"
                      size="sm"
                      icon={Check}
                      className="w-full justify-center"
                      disabled={activandoId === a.id}
                      onClick={(e) => { e.stopPropagation(); activarAlmacenPlan(a); }}
                    >
                      {t("Mantener activo")}
                    </Button>
                  </>
                )}
              </div>
            );
          })
        )}
      </div>

      {/* Inventario del almacén seleccionado — misma experiencia que el principal */}
      {almacenSel && (
        <>
          <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 shrink-0">
            <div>
              <h3 className="text-lg font-semibold text-surface-50 flex items-center gap-2">
                <Warehouse size={18} className="text-primary-500" />
                {t("Inventario")}: {almacenSel.nombre}
              </h3>
              <p className="text-surface-500 text-sm mt-0.5">{t("Gestiona tus productos, stock y precios de costo")}</p>
            </div>
            <div className="flex gap-2 flex-wrap">
              <Button variant="outline" icon={Printer} onClick={() => setShowPrintPreview(true)} disabled={loadingInv}>
                {t("Imprimir / PDF")}
              </Button>
              {inventario.some((p) => p.cantidad <= 0) && (
                <Button variant="outline" size="sm" onClick={limpiarSinStock} className="text-danger-500 border-danger-500/30 hover:bg-danger-500/10">
                  {t("Limpiar sin stock")}
                </Button>
              )}
              <Button variant="outline" icon={PackagePlus} onClick={abrirEntrar}>
                {t("Ingresar stock")}
              </Button>
              <Button onClick={abrirNuevoProducto} icon={Plus}>
                {t("Nuevo Producto")}
              </Button>
            </div>
          </div>

          <div className="flex flex-col sm:flex-row gap-3 shrink-0">
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 w-full max-w-lg">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                type="text"
                value={busqueda}
                onChange={(e) => setBusqueda(e.target.value)}
                placeholder={t("Buscar por nombre...")}
                autoComplete="off"
                spellCheck={false}
                aria-label={t("Buscar por nombre...")}
                className="flex-1 min-w-0 bg-transparent border-none outline-none text-surface-50 caret-primary-400 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
              {busqueda && (
                <button
                  type="button"
                  onClick={() => setBusqueda("")}
                  className="text-surface-500 hover:text-surface-200 p-1 rounded-md transition-colors shrink-0"
                  aria-label={t("Limpiar búsqueda")}
                  title={t("Limpiar búsqueda")}
                >
                  <X size={14} />
                </button>
              )}
            </div>
            <Select
              value={filtroCat}
              onChange={(e) => setFiltroCat(e.target.value)}
              options={[{ value: "", label: t("Todas las categorías") }, ...categorias.map((c) => ({ value: c, label: c }))]}
              className="w-full sm:w-56"
            />
            <Button variant={soloConStock ? "primary" : "outline"} size="sm" onClick={toggleSoloConStock}>
              {soloConStock ? t("Solo con stock") : t("Mostrando todos")}
            </Button>
          </div>

          <SectionCard className="flex flex-col flex-1 min-h-0" contentClassName="flex-1 min-h-0 flex flex-col p-6">
            <CollapsibleSection
              title={t("Resumen del día")}
              icon={CalendarDays}
              defaultOpen={true}
              storageKey="vb_almacen_resumen_dia"
              className="shrink-0 mb-4"
              contentClassName="p-4"
              badge={resumen.length > 0 ? <Badge variant="secondary" size="sm">{resumen.length}</Badge> : null}
            >
              {cargandoResumen ? (
                <p className="text-sm text-surface-500">{t("Cargando...")}</p>
              ) : errorResumen ? (
                <div className="flex items-center justify-between gap-3 flex-wrap rounded-xl border border-danger-500/30 bg-danger-500/5 px-4 py-3">
                  <p className="text-sm text-danger-400">{t("No se pudo cargar el resumen: {error}", { error: errorResumen })}</p>
                  <Button size="sm" variant="outline" icon={RefreshCw} onClick={cargarResumen}>{t("Reintentar")}</Button>
                </div>
              ) : resumen.length === 0 ? (
                <p className="text-sm text-surface-500">{t("Sin existencias registradas en este almacén.")}</p>
              ) : (
                <>
                  <div className="max-h-64 overflow-y-auto">
                    <Table>
                      <TableHeader>
                        <TableRow>
                          <Th>{t("Producto")}</Th>
                          <Th>{t("Unidad")}</Th>
                          <Th className="text-right">{t("P. Costo")}</Th>
                          <Th className="text-right">{t("Inicio del día")}</Th>
                          <Th className="text-right">{t("Entradas")}</Th>
                          <Th className="text-right" title={t("Merma: pérdidas o ajustes de inventario descontados del almacén (no son traslados entre almacenes)")}>{t("Merma")}</Th>
                          <Th className="text-right">{t("Salidas")}</Th>
                          <Th className="text-right">{t("Final")}</Th>
                        </TableRow>
                      </TableHeader>
                      <TableBody>
                        {resumen.map((r) => (
                          <TableRow key={r.product_id}>
                            <Td className="font-medium text-surface-100">{r.nombre}</Td>
                            <Td className="text-surface-400 whitespace-nowrap">{r.unidad_medida || "—"}</Td>
                            <Td className="text-right font-mono text-primary-500">${fmt2(r.precio_costo)}</Td>
                            <Td
                              className={`text-right font-mono ${r.es_estimado ? "text-warning-400" : "text-surface-300"}`}
                              title={r.es_estimado ? t("Estimado") : undefined}
                            >
                              {r.es_estimado ? "≈ " : ""}{fmt2(r.inicial)}
                            </Td>
                            <Td className="text-right font-mono text-surface-200">{fmt2(r.entradas)}</Td>
                            <Td className="text-right font-mono text-surface-300" title={t("Merma: pérdidas o ajustes de inventario descontados del almacén (no son traslados entre almacenes)")}>{fmt2(r.traslados)}</Td>
                            <Td
                              className="text-right font-mono text-surface-300"
                              title={t("Salidas: {tienda} a la tienda principal + {negocio} a puntos de venta", {
                                tienda: fmt2(r.salidas_tienda),
                                negocio: fmt2(r.salidas_negocio),
                              })}
                            >
                              {fmt2((r.salidas_tienda || 0) + (r.salidas_negocio || 0))}
                            </Td>
                            <Td className="text-right font-mono font-semibold text-surface-100">{fmt2(r.final)}</Td>
                          </TableRow>
                        ))}
                      </TableBody>
                    </Table>
                  </div>
                  {resumen.some((r) => r.es_estimado) && (
                    <p className="text-xs text-warning-400/90 mt-3">
                      {t("«≈» = inicio estimado: hubo movimientos del día que no se pudieron atribuir con exactitud.")}
                    </p>
                  )}
                </>
              )}
            </CollapsibleSection>
            {loadingInv ? (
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
                    {[1, 2, 3, 4, 5].map((i) => (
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
            ) : filtrado.length === 0 ? (
              <div className="text-center py-12">
                <Warehouse className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
                <p className="text-surface-500">
                  {busqueda || filtroCat ? t("No hay resultados para tu búsqueda") : t("Este almacén está vacío")}
                </p>
                {busqueda || filtroCat ? (
                  <Button variant="outline" size="sm" className="mt-4" onClick={() => { setBusqueda(""); setFiltroCat(""); }}>
                    {t("Limpiar filtros")}
                  </Button>
                ) : (
                  <div className="flex items-center justify-center gap-2 mt-4 flex-wrap">
                    <Button variant="outline" size="sm" icon={PackagePlus} onClick={abrirEntrar}>
                      {t("Ingresar stock")}
                    </Button>
                    <Button size="sm" icon={Plus} onClick={abrirNuevoProducto}>
                      {t("Nuevo Producto")}
                    </Button>
                  </div>
                )}
              </div>
            ) : (
              <div className="overflow-y-auto flex-1 min-h-0">
                <Table>
                  <TableHeader>
                    <TableRow>
                      <Th>{t("Nombre")}</Th>
                      <Th>{t("Categoría")}</Th>
                      <Th>{t("Descripción")}</Th>
                      <Th className="text-right">{t("Stock")}</Th>
                      <Th className="text-right">{t("Stock Mín")}</Th>
                      <Th className="text-right">{t("P. Costo")}</Th>
                      <Th className="text-right">{t("Acciones")}</Th>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {filtrado.map((p) => {
                      const bajoStock = p.cantidad > 0 && p.cantidad <= (p.stock_minimo || 0) && p.stock_minimo > 0;
                      return (
                        <TableRow key={p.id} className="border-b border-surface-700/50 hover:bg-surface-800/30">
                          <Td className="font-medium">{p.nombre}</Td>
                          <Td>
                            {p.categoria ? <Badge variant="outline" size="sm">{p.categoria}</Badge> : <span className="text-surface-500">—</span>}
                          </Td>
                          <Td className="text-surface-500 text-xs max-w-xs truncate block">{p.descripcion || "—"}</Td>
                          <Td className={`text-right font-mono ${bajoStock ? "text-danger-500 font-semibold" : ""}`}>
                            {fmt2(p.cantidad)} <span className="text-surface-500 text-xs ml-1">{p.unidad_medida}</span>
                            {bajoStock && <Badge variant="danger" size="sm" dot className="ml-1" />}
                          </Td>
                          <Td className="text-right font-mono text-surface-400">{fmt2(p.stock_minimo || 0)}</Td>
                          <Td className="text-right text-primary-500 font-mono font-semibold">${Number(p.precio_unitario).toFixed(2)}</Td>
                          <Td className="text-right">
                            <div className="flex items-center justify-end gap-1 flex-wrap">
                              <Button variant="ghost" size="sm" icon={Send} onClick={() => abrirDistribuir(p)} aria-label={t("Distribuir")} className="text-primary-500 hover:text-primary-400">
                                {t("Distribuir")}
                              </Button>
                              <Button variant="ghost" size="sm" icon={Pencil} onClick={() => abrirEditar(p)} aria-label={t("Editar producto")} className="text-surface-500 hover:text-primary-500">
                                {t("Editar")}
                              </Button>
                              <Button variant="ghost" size="sm" icon={Trash2} onClick={() => eliminarProducto(p.product_id)} aria-label={t("Eliminar del almacén")} className="text-danger-500 hover:text-danger-400">
                                {t("Quitar")}
                              </Button>
                            </div>
                          </Td>
                        </TableRow>
                      );
                    })}
                  </TableBody>
                </Table>
              </div>
            )}
          </SectionCard>
        </>
      )}

      {/* Modal crear almacén */}
      <Modal isOpen={showCrear} onClose={() => setShowCrear(false)} title={t("Nuevo Almacén")} size="sm">
        <Input
          label={t("Nombre del almacén")}
          value={nuevoNombre}
          onChange={(e) => setNuevoNombre(e.target.value)}
          placeholder={t("Ej: Almacén Norte")}
          onKeyDown={(e) => e.key === "Enter" && crear()}
        />
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowCrear(false)}>{t("Cancelar")}</Button>
          <Button onClick={crear} disabled={!nuevoNombre.trim()}>{t("Crear")}</Button>
        </div>
      </Modal>

      {/* Modal ingresar stock — catálogo completo como el principal */}
      <Modal isOpen={showEntrar} onClose={() => setShowEntrar(false)} title={t("Ingresar stock a {almacen}", { almacen: almacenSel?.nombre || "" })} size="lg">
        <div className="space-y-4">
          <div className="flex flex-col sm:flex-row gap-3">
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 flex-1">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                type="text"
                value={entrarBusqueda}
                onChange={(e) => setEntrarBusqueda(e.target.value)}
                placeholder={t("Buscar producto por nombre...")}
                autoComplete="off"
                spellCheck={false}
                aria-label={t("Buscar producto por nombre...")}
                className="flex-1 min-w-0 bg-transparent border-none outline-none text-surface-50 caret-primary-400 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
              {entrarBusqueda && (
                <button
                  type="button"
                  onClick={() => setEntrarBusqueda("")}
                  className="text-surface-500 hover:text-surface-200 p-1 rounded-md transition-colors shrink-0"
                  aria-label={t("Limpiar búsqueda")}
                  title={t("Limpiar búsqueda")}
                >
                  <X size={14} />
                </button>
              )}
            </div>
            <Select
              value={entrarFiltroCat}
              onChange={(e) => setEntrarFiltroCat(e.target.value)}
              options={[{ value: "", label: t("Todas las categorías") }, ...categoriasCatalogo.map((c) => ({ value: c, label: c }))]}
              className="w-full sm:w-52"
            />
          </div>
          <div>
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Producto del catálogo")}</label>
            {entrarBusqueda && catalogoFiltrado.length > 0 && (
              <p className="text-xs text-surface-500 mb-1">
                {t("Mostrando {visibles} de {total} productos", { visibles: catalogoFiltrado.length, total: catalogo.length })}
              </p>
            )}
            <div className="max-h-60 overflow-y-auto rounded-xl border border-surface-700 bg-surface-800/50">
              {catalogo.length === 0 ? (
                <div className="text-center py-6 px-4">
                  <p className="text-surface-500 text-sm">{t("Aún no hay productos en el catálogo")}</p>
                  <Button
                    size="sm" icon={Plus} className="mt-3"
                    onClick={() => { setShowEntrar(false); abrirNuevoProducto(); }}
                  >
                    {t("Crear el primero")}
                  </Button>
                </div>
              ) : catalogoFiltrado.length === 0 ? (
                <div className="text-center py-6 px-4">
                  <p className="text-surface-500 text-sm">{t("Sin resultados para tu búsqueda")}</p>
                  <Button
                    variant="ghost" size="sm" className="mt-2"
                    onClick={() => { setEntrarBusqueda(""); setEntrarFiltroCat(""); }}
                  >
                    {t("Limpiar búsqueda")}
                  </Button>
                </div>
              ) : (
                catalogoFiltrado.map((p) => {
                  const sel = String(p.id) === entrarForm.product_id;
                  return (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => setEntrarForm({ ...entrarForm, product_id: String(p.id) })}
                      className={`w-full text-left px-3 py-2 text-sm transition-colors flex items-center justify-between gap-2 ${sel ? "bg-primary-500/20 text-primary-300" : "text-surface-200 hover:bg-surface-700/50"}`}
                    >
                      <span className="min-w-0 flex-1">
                        <span className="block truncate">{p.nombre}</span>
                        {p.categoria && <span className="block text-xs text-surface-500 truncate">{p.categoria}</span>}
                      </span>
                      <span className="flex items-center gap-3 shrink-0 text-xs">
                        <span className="text-surface-500">{t("General")}: <span className="font-mono text-surface-200">{fmt2(p.cantidad_general)} {p.unidad_medida}</span></span>
                        <span className="text-surface-500">{t("Aquí")}: <span className="font-mono text-primary-400">{fmt2(p.cantidad_en_almacen)} {p.unidad_medida}</span></span>
                        <span className="text-surface-500">${Number(p.precio_unitario).toFixed(2)}</span>
                      </span>
                      {sel && <Check size={14} className="text-primary-400 shrink-0" />}
                    </button>
                  );
                })
              )}
            </div>
          </div>
          {prodEntrarSel && (
            <div className="text-xs text-surface-400 bg-surface-900/50 rounded-xl p-3 border border-surface-700">
              {t("Stock actual en {almacen}: {cant} {unidad} • Costo actual: ${costo}", {
                almacen: almacenSel?.nombre || "",
                cant: fmt2(prodEntrarSel.cantidad_en_almacen),
                unidad: prodEntrarSel.unidad_medida,
                costo: fmt2(prodEntrarSel.precio_unitario),
              })}
            </div>
          )}
          <div className="grid grid-cols-2 gap-3">
            <Input
              label={t("Cantidad a agregar")}
              type="number" step="0.01" min="0.01"
              value={entrarForm.cantidad}
              onChange={(e) => setEntrarForm({ ...entrarForm, cantidad: e.target.value })}
              placeholder="0"
            />
            <Input
              label={t("Nuevo precio costo (opcional)")}
              type="number" step="0.01" min="0"
              value={entrarForm.nuevo_costo}
              onChange={(e) => setEntrarForm({ ...entrarForm, nuevo_costo: e.target.value })}
              placeholder={t("Vacío = mantener actual")}
            />
          </div>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowEntrar(false)}>{t("Cancelar")}</Button>
          <Button onClick={handleEntrar} disabled={!entrarForm.product_id || !entrarForm.cantidad}>{t("Registrar entrada")}</Button>
        </div>
      </Modal>

      {/* Modal nuevo / editar producto — formulario completo como el principal */}
      <Modal
        isOpen={showProdModal}
        onClose={() => setShowProdModal(false)}
        title={editando ? t("Editar Producto") : t("Nuevo Producto en {almacen}", { almacen: almacenSel?.nombre || "" })}
        size="lg"
      >
        <div className="grid grid-cols-2 gap-4">
          <Input
            label={t("Nombre")}
            value={formProd.nombre}
            onChange={(e) => {
              const val = e.target.value;
              setFormProd({ ...formProd, nombre: val.charAt(0).toUpperCase() + val.slice(1) });
            }}
            placeholder={t("Ej: Leche Entera 1L")}
            required
            className="col-span-2"
          />
          <Textarea
            label={t("Descripción")}
            value={formProd.descripcion}
            onChange={(e) => setFormProd({ ...formProd, descripcion: e.target.value })}
            placeholder={t("Descripción opcional")}
            rows={2}
            className="col-span-2"
          />
          <div ref={dropdownRef} className="relative">
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Categoría")}</label>
            <div className="flex gap-1">
              <Input
                value={formProd.categoria}
                onChange={(e) => setFormProd({ ...formProd, categoria: e.target.value })}
                placeholder={t("Ej: Lácteos")}
                className="flex-1"
              />
              <Button variant="ghost" size="icon" onClick={() => { cargarCategorias(); setShowCats(!showCats); }} aria-label={t("Listar categorías existentes")}>
                <List size={16} strokeWidth={1.5} className="text-primary-500" />
              </Button>
            </div>
            {showCats && categoriasExistentes.length > 0 && (
              <div className="absolute z-10 mt-1 w-full rounded-xl shadow-xl max-h-48 overflow-y-auto bg-surface-900 border border-surface-700">
                {categoriasExistentes.map((cat) => (
                  <button
                    key={cat}
                    type="button"
                    onClick={() => { setFormProd({ ...formProd, categoria: cat }); setShowCats(false); }}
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
            type="number" step="0.01" min="0.01"
            value={formProd.precio_unitario}
            onChange={(e) => setFormProd({ ...formProd, precio_unitario: e.target.value })}
            required
          />
          <Input
            label={editando ? t("Cantidad (informativa)") : t("Cantidad Inicial")}
            type="number" step="0.01" min="0"
            value={formProd.cantidad_general}
            onChange={(e) => setFormProd({ ...formProd, cantidad_general: e.target.value })}
            required
            disabled={!!editando}
            title={editando ? t("El stock se mueve con Ingresar o Distribuir, no editando") : undefined}
          />
          <Input
            label={t("Stock Mínimo (opcional)")}
            type="number" step="0.01" min="0"
            value={formProd.stock_minimo}
            onChange={(e) => setFormProd({ ...formProd, stock_minimo: e.target.value })}
            placeholder={t("0 = sin alerta")}
          />
          <UnidadMedidaSelect
            value={formProd.unidad_medida}
            onChange={(u) => setFormProd({ ...formProd, unidad_medida: u })}
            className="col-span-2"
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowProdModal(false)}>{t("Cancelar")}</Button>
          <Button onClick={guardarProducto}>{editando ? t("Guardar Cambios") : t("Crear en almacén")}</Button>
        </div>
      </Modal>

      {/* Modal vista previa impresión */}
      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Vista previa — {nombre}", { nombre: almacenSel?.nombre || "" })}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{t("Almacén")}: {almacenSel?.nombre}</h2>
            <p className="text-surface-400 text-sm">{new Date().toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" })}</p>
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
              {filtrado.map((p) => (
                <tr key={p.id} className="border-b border-surface-700/50">
                  <td className="py-2 text-surface-50">{p.nombre}</td>
                  <td className="py-2 text-surface-500">{p.categoria || "—"}</td>
                  <td className="py-2 text-right text-surface-300 font-mono">{fmt2(p.cantidad)} {p.unidad_medida}</td>
                  <td className="py-2 text-right text-surface-500 font-mono">{fmt2(p.stock_minimo || 0)}</td>
                  <td className="py-2 text-right text-primary-500 font-mono">${Number(p.precio_unitario).toFixed(2)}</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                <td colSpan={3} className="py-3 text-right">{t("Totales")}</td>
                <td className="py-3 text-right text-surface-500 font-mono" />
                <td className="py-3 text-right text-primary-500 font-mono">${filtrado.reduce((s, p) => s + p.precio_unitario * p.cantidad, 0).toFixed(2)}</td>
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

      {/* Modal distribuir */}
      <Modal
        isOpen={!!showDistribuir}
        onClose={() => setShowDistribuir(null)}
        title={t("Distribuir: {nombre}", { nombre: showDistribuir?.nombre || "" })}
        size="md"
      >
        {showDistribuir && (
          <div className="space-y-4">
            <div className="text-xs text-surface-400 bg-surface-900/50 rounded-xl p-3 border border-surface-700">
              {t("Disponible en {almacen}: {cant} {unidad} • Costo: ${costo}", {
                almacen: almacenSel?.nombre || "",
                cant: fmt2(showDistribuir.cantidad),
                unidad: showDistribuir.unidad_medida,
                costo: fmt2(showDistribuir.precio_unitario),
              })}
            </div>

            <div>
              <label className="block text-xs font-medium text-surface-300 mb-1">{t("Destino")}</label>
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={() => setDestinoTipo("tienda")}
                  className={`rounded-xl border px-3 py-2.5 text-sm font-medium flex items-center justify-center gap-2 transition-colors ${
                    destinoTipo === "tienda"
                      ? "border-primary-500 bg-primary-500/15 text-primary-300"
                      : "border-surface-600 text-surface-400 hover:border-surface-500"
                  }`}
                >
                  <Store size={15} /> {t("Negocio principal")}
                </button>
                <button
                  type="button"
                  onClick={() => setDestinoTipo("negocio")}
                  className={`rounded-xl border px-3 py-2.5 text-sm font-medium flex items-center justify-center gap-2 transition-colors ${
                    destinoTipo === "negocio"
                      ? "border-primary-500 bg-primary-500/15 text-primary-300"
                      : "border-surface-600 text-surface-400 hover:border-surface-500"
                  }`}
                >
                  <Truck size={15} /> {t("Punto de venta")}
                </button>
              </div>
            </div>

            {destinoTipo === "negocio" && (
              destinoNegocioOptions.length === 0 ? (
                <p className="text-sm text-warning-500 rounded-xl border border-warning-500/30 bg-warning-500/5 p-3">
                  {t("Aún no tienes puntos de venta. Créalos en Negocios para distribuir.")}
                </p>
              ) : (
                <Select
                  label={t("Punto de venta destino")}
                  value={destinoNegocioId}
                  onChange={(e) => setDestinoNegocioId(e.target.value)}
                  options={destinoNegocioOptions}
                />
              )
            )}

            <Input
              label={t("Cantidad a enviar")}
              type="number" step="0.01" min="0.01" max={showDistribuir.cantidad}
              value={distForm.cantidad}
              onChange={(e) => setDistForm({ ...distForm, cantidad: e.target.value })}
              placeholder="0"
              required
            />
            <Input
              label={t("Precio de venta en destino")}
              type="number" step="0.01" min="0.01"
              value={distForm.precio_venta}
              onChange={(e) => setDistForm({ ...distForm, precio_venta: e.target.value })}
              placeholder="0.00"
              required
            />
            <Input
              label={t("Stock mínimo en destino (opcional)")}
              type="number" step="0.01" min="0"
              value={distForm.stock_minimo}
              onChange={(e) => setDistForm({ ...distForm, stock_minimo: e.target.value })}
              placeholder={t("0 = sin alerta")}
            />
          </div>
        )}
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowDistribuir(null)}>{t("Cancelar")}</Button>
          <Button
            onClick={handleDistribuir}
            isLoading={distribuyendo}
            disabled={!distForm.cantidad || !distForm.precio_venta || (destinoTipo === "negocio" && (destinoNegocioOptions.length === 0 || !destinoNegocioId))}
            icon={Send}
          >
            {destinoTipo === "tienda" ? t("Enviar a principal") : t("Enviar a punto de venta")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
