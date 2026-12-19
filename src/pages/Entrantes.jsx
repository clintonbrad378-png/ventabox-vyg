import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { PackagePlus, RefreshCw, ArrowDownToLine, Store, Search, Trash2, Truck, X } from "lucide-react";
import { parseNum, a2, fmt2 } from "../utils/numbers";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import {
  Button, Input, Select, SectionCard,
} from "../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

const DESTINO_TIENDA = "__tienda__";
const PREFIJO_NEGOCIO = "__negocio_";
// Origen "almacén principal": el Inventario General.
const ORIGEN_GENERAL = "__general__";

function parseWarehouseId(destino) {
  const n = Number(destino);
  return Number.isInteger(n) && n > 0 ? n : null;
}

function parseNegocioId(destino) {
  if (typeof destino !== "string" || !destino.startsWith(PREFIJO_NEGOCIO) || !destino.endsWith("__")) return null;
  const n = Number(destino.slice(PREFIJO_NEGOCIO.length, -2));
  return Number.isInteger(n) && n > 0 ? n : null;
}

export default function Entrantes() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [productos, setProductos] = useState([]);
  const [almacenes, setAlmacenes] = useState([]);
  const [negocios, setNegocios] = useState([]);
  const [catalogo, setCatalogo] = useState([]);
  const [destino, setDestino] = useState("");
  const [productId, setProductId] = useState("");
  const [cantidad, setCantidad] = useState("");
  const [precioVenta, setPrecioVenta] = useState("");
  const [stockMinimo, setStockMinimo] = useState("");
  const [nuevoCosto, setNuevoCosto] = useState("");
  const [distribuidores, setDistribuidores] = useState([]);
  const [distribuidorId, setDistribuidorId] = useState("");
  const [busqueda, setBusqueda] = useState("");
  const [loading, setLoading] = useState(true);
  const [entrando, setEntrando] = useState(false);
  // Punto de venta: "directa" (entrada sin origen) o "traslado" (desde un almacén)
  const [modoNegocio, setModoNegocio] = useState("directa");
  const [almacenOrigenId, setAlmacenOrigenId] = useState("");
  const [almacenStock, setAlmacenStock] = useState([]);
  const cargarToken = useRef(0);
  const esTienda = destino === DESTINO_TIENDA;
  const negocioId = parseNegocioId(destino);
  const esNegocio = negocioId !== null;
  const esTraslado = esNegocio && modoNegocio === "traslado";
  const negocioActual = negocios.find((n) => n.id === negocioId) || null;
  const almacenActual = almacenes.find((a) => String(a.id) === String(parseWarehouseId(destino))) || null;
  const almacenOrigen = almacenes.find((a) => String(a.id) === String(almacenOrigenId)) || null;
  const esDestinoEspecifico = destino !== "";
  const mostrarPVenta = esTienda || esNegocio;

  const cargar = useCallback(async () => {
    const token = ++cargarToken.current;
    setLoading(true);
    try {
      let items;
      const negId = parseNegocioId(destino);
      if (negId) {
        // Inventario del negocio para la tabla + catálogo completo para el picker
        // (la entrada directa puede ser un producto nuevo en ese negocio).
        const [inv, cat] = await Promise.all([
          invoke("listar_inventario_negocio", { negocioId: negId }),
          invoke("listar_productos"),
        ]);
        if (token !== cargarToken.current) return;
        setCatalogo(cat || []);
        items = (inv || []).map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_costo,
          precio_venta: i.precio_venta,
        }));
      } else if (destino && destino !== DESTINO_TIENDA) {
        items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(destino) });
        items = items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
        }));
      } else if (esTienda) {
        items = await invoke("listar_inventario_tienda");
        items = items.map(i => ({
          id: i.product_id,
          nombre: i.nombre,
          categoria: i.categoria,
          cantidad_general: i.cantidad,
          unidad_medida: i.unidad_medida,
          precio_unitario: i.precio_unitario,
          precio_venta: i.precio_venta,
        }));
      } else {
        items = await invoke("listar_productos");
      }
      if (token === cargarToken.current) {
        if (!negId) setCatalogo([]);
        setProductos(items);
      }
    } catch (e) {
      if (token === cargarToken.current) {
        error(String(e));
      }
    } finally {
      if (token === cargarToken.current) {
        setLoading(false);
      }
    }
  }, [error, destino, esTienda]);

  useEffect(() => {
    invoke("listar_almacenes").then((l) => setAlmacenes((l || []).filter((a) => !a.bloqueado))).catch(() => {});
    invoke("listar_negocios").then((l) => setNegocios((l || []).filter((n) => !n.bloqueado))).catch(() => {});
    invoke("listar_distribuidores", { soloActivos: true }).then((d) => setDistribuidores(d || [])).catch(() => {});
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  // Stock del almacén origen para el modo traslado (se recarga al cambiar
  // de origen o de modo, siempre con la selección actual). El origen puede
  // ser el Inventario General (principal) o cualquiera de los almacenes.
  useEffect(() => {
    let cancel = false;
    async function cargarOrigen() {
      if (!esNegocio || modoNegocio !== "traslado" || !almacenOrigenId) {
        setAlmacenStock([]);
        return;
      }
      try {
        let rows;
        if (almacenOrigenId === ORIGEN_GENERAL) {
          const items = await invoke("listar_inventario_general_disponible");
          rows = (items || []).map(p => ({
            id: p.product_id ?? p.id,
            nombre: p.nombre,
            categoria: p.categoria,
            cantidad_general: p.cantidad_general ?? p.cantidad ?? 0,
            unidad_medida: p.unidad_medida,
            precio_unitario: p.precio_unitario ?? 0,
          }));
        } else {
          const items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(almacenOrigenId) });
          rows = (items || []).map(i => ({
            id: i.product_id,
            nombre: i.nombre,
            categoria: i.categoria,
            cantidad_general: i.cantidad,
            unidad_medida: i.unidad_medida,
            precio_unitario: i.precio_unitario,
          }));
        }
        if (!cancel) setAlmacenStock(rows);
      } catch (e) {
        if (!cancel) error(String(e));
      }
    }
    cargarOrigen();
    return () => { cancel = true; };
  }, [esNegocio, modoNegocio, almacenOrigenId, error]);

  const filtrados = productos.filter((p) =>
    p.nombre.toLowerCase().includes(busqueda.toLowerCase())
  );
  const catalogoFiltrado = catalogo.filter((p) =>
    p.nombre.toLowerCase().includes(busqueda.toLowerCase())
  );
  const origenFiltrado = almacenStock.filter((p) =>
    p.nombre.toLowerCase().includes(busqueda.toLowerCase())
  );

  // Opciones del picker según destino y modo.
  const listaPicker = esNegocio
    ? (esTraslado ? origenFiltrado : catalogoFiltrado)
    : filtrados;

  function elegirProducto(id) {
    const sid = String(id);
    setProductId(sid);
    setBusqueda("");
    // En entrada directa al punto de venta se pre-rellena el precio actual
    // si el producto ya existe ahí (igual que en tienda).
    if (esNegocio && modoNegocio === "directa") {
      const ex = productos.find((p) => String(p.id) === sid);
      setPrecioVenta(ex && ex.precio_venta > 0 ? String(ex.precio_venta) : "");
    }
  }

  function cambiarDestino(v) {
    setDestino(v);
    setProductId("");
    setBusqueda("");
    setPrecioVenta("");
    setStockMinimo("");
    setModoNegocio("directa");
  }

  async function handleEntrar() {
    if (!productId || !cantidad) {
      error(t("Selecciona un producto e ingresa una cantidad"));
      return;
    }
    const cant = a2(parseNum(cantidad));
    if (!(cant > 0)) {
      error(t("La cantidad debe ser mayor a 0"));
      return;
    }
    const costo = nuevoCosto ? a2(parseNum(nuevoCosto)) : null;
    // Distribuidor opcional: si se elige, la entrada registra la compra.
    const distId = distribuidorId ? parseInt(distribuidorId) : null;

    // ---- Punto de venta: traslado desde un almacén (o el general) ----
    if (esNegocio && esTraslado) {
      const esOrigenGeneral = almacenOrigenId === ORIGEN_GENERAL;
      const wid = esOrigenGeneral ? null : parseInt(almacenOrigenId);
      if (!esOrigenGeneral && !wid) {
        error(t("Selecciona el almacén de origen"));
        return;
      }
      const src = almacenStock.find((p) => String(p.id) === productId);
      if (!src) {
        error(t("El producto seleccionado ya no está disponible en ese origen."));
        return;
      }
      const nombreOrigen = esOrigenGeneral ? t("Inventario General") : (almacenOrigen?.nombre || "");
      if (cant > src.cantidad_general) {
        error(t("Stock insuficiente en '{almacen}': disponible {stock} {unidad}", {
          almacen: nombreOrigen, stock: fmt2(src.cantidad_general), unidad: src.unidad_medida,
        }));
        return;
      }
      if (!precioVenta) {
        error(t("Ingresa el precio de venta para el punto de venta"));
        return;
      }
      const pv = a2(parseNum(precioVenta));
      if (!(pv > 0)) {
        error(t("El precio de venta debe ser mayor a 0"));
        return;
      }
      setEntrando(true);
      try {
        const sm = stockMinimo ? a2(parseNum(stockMinimo)) : null;
        let res;
        if (esOrigenGeneral) {
          res = await invoke("transferir_a_negocio", {
            input: {
              negocio_id: negocioId,
              product_id: src.id,
              cantidad: cant,
              precio_venta: pv,
              stock_minimo: sm,
              origen: "general",
              cantidad_tienda: null,
            },
          });
        } else {
          res = await invoke("transferir_desde_almacen_a_negocio", {
            input: {
              warehouse_id: wid,
              negocio_id: negocioId,
              product_id: src.id,
              cantidad: cant,
              precio_venta: pv,
              stock_minimo: sm,
            },
          });
        }
        success(res);
        setCantidad("");
        setPrecioVenta("");
        setStockMinimo("");
        await cargar();
      } catch (e) {
        error(String(e));
      } finally {
        setEntrando(false);
      }
      return;
    }

    // ---- Punto de venta: entrada directa (sin almacén de origen) ----
    if (esNegocio) {
      const cat = catalogo.find((p) => String(p.id) === productId);
      if (!cat) {
        error(t("El producto seleccionado ya no está disponible. Vuelve a seleccionarlo."));
        return;
      }
      let pv = null;
      if (!precioVenta) {
        error(t("Ingresa el precio de venta para el punto de venta"));
        return;
      }
      pv = a2(parseNum(precioVenta));
      if (!(pv > 0)) {
        error(t("El precio de venta debe ser mayor a 0"));
        return;
      }
      setEntrando(true);
      try {
        const sm = stockMinimo ? a2(parseNum(stockMinimo)) : null;
        const res = await invoke("entrar_a_negocio", {
          input: {
            negocio_id: negocioId,
            product_id: cat.id,
            cantidad: cant,
            precio_venta: pv,
            nuevo_costo: costo,
            stock_minimo: sm,
            distribuidor_id: distId,
          },
        });
        success(res);
        setCantidad("");
        setPrecioVenta("");
        setStockMinimo("");
        setNuevoCosto("");
        await cargar();
      } catch (e) {
        error(String(e));
      } finally {
        setEntrando(false);
      }
      return;
    }

    // ---- Destinos clásicos (general / tienda / almacén) ----
    const prod = productos.find((p) => String(p.id) === productId);
    if (!prod) {
      error(t("El producto seleccionado ya no está disponible. Vuelve a seleccionarlo."));
      return;
    }
    let pv = null;
    if (esTienda) {
      if (!precioVenta) {
        error(t("Ingresa el precio de venta para la tienda"));
        return;
      }
      pv = a2(parseNum(precioVenta));
    }
    setEntrando(true);
    try {
      if (destino && destino !== DESTINO_TIENDA) {
        const warehouseId = parseWarehouseId(destino);
        if (!warehouseId) {
          error(t("Destino inválido"));
          return;
        }
        const res = await invoke("entrar_a_almacen", {
          input: { warehouse_id: warehouseId, product_id: prod.id, cantidad: cant, nuevo_costo: costo, distribuidor_id: distId },
        });
        success(res);
      } else if (esTienda) {
        const res = await invoke("entrar_a_tienda", {
          input: { product_id: prod.id, cantidad: cant, precio_venta: pv, nuevo_costo: costo, distribuidor_id: distId },
        });
        success(res);
      } else {
        const res = await invoke("entrar_producto", {
          input: { product_id: prod.id, cantidad: cant, nuevo_costo: costo, distribuidor_id: distId },
        });
        success(res);
      }
      setCantidad("");
      setPrecioVenta("");
      setNuevoCosto("");
      await cargar();
    } catch (e) {
      error(String(e));
    } finally {
      setEntrando(false);
    }
  }

  async function descontinuar(id) {
    const label = esTienda
      ? t("inventario tienda")
      : esNegocio
        ? t("punto de venta")
        : t("almacén");
    if (!confirm(t("¿Eliminar este producto de {etiqueta}? El historial se conserva.", { etiqueta: label }))) return;
    try {
      if (esTienda) {
        await invoke("eliminar_de_tienda", { productId: id });
      } else if (esNegocio) {
        await invoke("eliminar_producto_de_negocio", { negocioId, productId: id });
      } else {
        const warehouseId = parseWarehouseId(destino);
        if (!warehouseId) {
          error(t("Destino inválido"));
          return;
        }
        await invoke("eliminar_producto_de_almacen", { productId: id, warehouseId });
      }
      success(t("Producto eliminado de {etiqueta}", { etiqueta: label }));
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  async function limpiarSinStock() {
    const label = esTienda
      ? t("de la tienda")
      : esNegocio
        ? t("del punto de venta")
        : t("del almacén");
    if (!confirm(t("¿Eliminar todos los productos con stock 0 {etiqueta}?", { etiqueta: label }))) return;
    try {
      let count;
      if (esTienda) {
        count = await invoke("descontinuar_sin_stock_tienda");
      } else if (esNegocio) {
        count = await invoke("descontinuar_sin_stock_negocio", { negocioId });
      } else {
        const warehouseId = parseWarehouseId(destino);
        if (!warehouseId) {
          error(t("Destino inválido"));
          return;
        }
        count = await invoke("descontinuar_sin_stock_almacen", { warehouseId });
      }
      if (count > 0) {
        success(t("{count} producto(s) eliminado(s) {etiqueta}", { count, etiqueta: label }));
        cargar();
      } else {
        success(t("No hay productos sin stock"));
      }
    } catch (e) { error(String(e)); }
  }

  const prodSeleccionado = listaPicker.find((p) => String(p.id) === productId);
  const existenteEnNegocio = esNegocio && !esTraslado
    ? productos.find((p) => String(p.id) === productId)
    : null;

  const destinoOptions = [
    { value: "", label: t("Inventario General") },
    { value: DESTINO_TIENDA, label: t("Inventario Tienda (negocio principal)") },
    ...almacenes.map(a => ({ value: String(a.id), label: `${t("Almacén")}: ${a.nombre}` })),
    ...negocios.map(n => ({ value: `${PREFIJO_NEGOCIO}${n.id}__`, label: `${t("Punto de venta")}: ${n.nombre}` })),
  ];

  const tituloTabla = esNegocio
    ? t("Productos en {nombre}", { nombre: negocioActual?.nombre || "" })
    : destino && destino !== DESTINO_TIENDA
      ? t("Productos en {nombre}", { nombre: almacenActual?.nombre || t("el Almacén") })
      : esTienda
        ? t("Productos en Inventario Tienda")
        : t("Productos en Inventario General");

  const hintStock = (() => {
    if (!prodSeleccionado) return null;
    if (esNegocio && esTraslado) {
      const nombreOrigen = almacenOrigenId === ORIGEN_GENERAL
        ? t("Inventario General")
        : (almacenOrigen?.nombre || "");
      return t("Disponible en {almacen}: {cant} {unidad}", {
        almacen: nombreOrigen, cant: fmt2(prodSeleccionado.cantidad_general), unidad: prodSeleccionado.unidad_medida,
      });
    }
    if (esNegocio) {
      const base = t("Stock general: {cant} {unidad}", { cant: fmt2(prodSeleccionado.cantidad_general ?? 0), unidad: prodSeleccionado.unidad_medida });
      if (existenteEnNegocio) {
        return `${base} • ${t("En {negocio}: {cant} {unidad}", { negocio: negocioActual?.nombre || "", cant: fmt2(existenteEnNegocio.cantidad_general), unidad: existenteEnNegocio.unidad_medida })}`;
      }
      return base;
    }
    return t("Stock actual: {cant} {unidad}", { cant: fmt2(prodSeleccionado.cantidad_general), unidad: prodSeleccionado.unidad_medida });
  })();

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4 shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <PackagePlus size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Entrantes")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Agrega stock a productos existentes")}</p>
        </div>
        <div className="flex gap-2">
          {esDestinoEspecifico && (
            <Button
              variant="outline"
              icon={Trash2}
              onClick={limpiarSinStock}
              className="text-danger-500 border-danger-500/30 hover:bg-danger-500/10"
            >
              {t("Limpiar sin stock")}
            </Button>
          )}
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
        </div>
      </div>

      <div className="flex gap-3 shrink-0">
        <Select
          value={destino}
          onChange={(e) => cambiarDestino(e.target.value)}
          options={destinoOptions}
          className="w-full sm:w-72"
        />
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6 flex-1 min-h-0">
        <SectionCard title={t("Registrar Entrada")} icon={ArrowDownToLine} className="lg:col-span-1">
          <div className="space-y-4">
            {esNegocio && (
              <div>
                <label className="block text-xs font-medium text-surface-300 mb-1">{t("Modo de entrada")}</label>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => { setModoNegocio("directa"); setProductId(""); setBusqueda(""); }}
                    className={`rounded-xl border px-2 py-2 text-xs font-medium flex items-center justify-center gap-1.5 transition-colors ${modoNegocio === "directa" ? "border-primary-500 bg-primary-500/15 text-primary-300" : "border-surface-600 text-surface-400 hover:border-surface-500"}`}
                  >
                    <PackagePlus size={14} /> {t("Directa")}
                  </button>
                  <button
                    type="button"
                    onClick={() => { setModoNegocio("traslado"); setProductId(""); setBusqueda(""); if (!almacenOrigenId) setAlmacenOrigenId(ORIGEN_GENERAL); }}
                    className={`rounded-xl border px-2 py-2 text-xs font-medium flex items-center justify-center gap-1.5 transition-colors ${modoNegocio === "traslado" ? "border-primary-500 bg-primary-500/15 text-primary-300" : "border-surface-600 text-surface-400 hover:border-surface-500"}`}
                  >
                    <Truck size={14} /> {t("Desde almacén")}
                  </button>
                </div>
              </div>
            )}
            {esTraslado && (
              <Select
                label={t("Almacén de origen")}
                value={almacenOrigenId}
                onChange={(e) => { setAlmacenOrigenId(e.target.value); setProductId(""); setBusqueda(""); }}
                options={[
                  { value: ORIGEN_GENERAL, label: t("Inventario General (principal)") },
                  ...almacenes.map(a => ({ value: String(a.id), label: `${t("Almacén")}: ${a.nombre}` })),
                ]}
              />
            )}
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                type="text"
                value={busqueda}
                onChange={(e) => setBusqueda(e.target.value)}
                placeholder={t("Buscar producto...")}
                autoComplete="off"
                spellCheck={false}
                aria-label={t("Buscar producto...")}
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
              label={t("Producto")}
              value={productId}
              onChange={(e) => elegirProducto(e.target.value)}
              options={listaPicker.map((p) => ({
                value: String(p.id),
                label: t("{nombre} — Stock: {cant} {unidad}", { nombre: p.nombre, cant: fmt2(p.cantidad_general ?? 0), unidad: p.unidad_medida }),
              }))}
              placeholder={t("Seleccionar...")}
            />
            {hintStock && (
              <div className="text-xs text-surface-400 bg-surface-900/50 rounded-xl p-3 border border-surface-700">
                {hintStock}
              </div>
            )}
            <Input
              label={t("Cantidad a agregar")}
              type="number"
              step="0.01"
              min="0.01"
              value={cantidad}
              onChange={(e) => setCantidad(e.target.value)}
              placeholder="0"
            />
            {(esTienda || esNegocio) ? (
              <Input
                label={esNegocio ? t("Precio de Venta en el punto de venta") : t("Precio de Venta")}
                type="number"
                step="0.01"
                min="0.01"
                value={precioVenta}
                onChange={(e) => setPrecioVenta(e.target.value)}
                placeholder="0.00"
                required
              />
            ) : null}
            {esNegocio && (
              <Input
                label={t("Stock Mínimo (opcional)")}
                type="number"
                step="0.01"
                min="0"
                value={stockMinimo}
                onChange={(e) => setStockMinimo(e.target.value)}
                placeholder={t("0 = sin alerta")}
              />
            )}
            {!(esNegocio && esTraslado) && (
              <Input
                label={t("Nuevo Precio Costo (opcional)")}
                type="number"
                step="0.01"
                min="0"
                value={nuevoCosto}
                onChange={(e) => setNuevoCosto(e.target.value)}
                placeholder={t("Dejar vacío para mantener actual")}
              />
            )}
            {!(esNegocio && esTraslado) && distribuidores.length > 0 && (
              <Select
                label={t("Distribuidor (opcional)")}
                value={distribuidorId}
                onChange={(e) => setDistribuidorId(e.target.value)}
                options={[
                  { value: "", label: t("Sin distribuidor") },
                  ...distribuidores.map((d) => ({ value: String(d.id), label: d.nombre })),
                ]}
              />
            )}
            <Button
              onClick={handleEntrar}
              disabled={!productId || !cantidad || entrando || (esTraslado && !almacenOrigenId)}
              className="w-full justify-center"
              icon={ArrowDownToLine}
              isLoading={entrando}
            >
              {t("Registrar Entrada")}
            </Button>
          </div>
        </SectionCard>

        <SectionCard
          title={tituloTabla}
          icon={esTienda ? Store : PackagePlus}
          className="lg:col-span-2 flex flex-col flex-1 min-h-0"
          contentClassName="flex-1 min-h-0 flex flex-col p-6"
        >
          <div className="overflow-y-auto flex-1 min-h-0">
            <Table>
              <TableHeader>
                <TableRow>
                  <Th>{t("Nombre")}</Th>
                  <Th>{t("Categoría")}</Th>
                  <Th className="text-right">{t("Stock")}</Th>
                  <Th className="text-right">{t("P. Costo")}</Th>
                  {mostrarPVenta && <Th className="text-right">{t("P. Venta")}</Th>}
                  {esDestinoEspecifico && <Th className="text-right">{t("Acción")}</Th>}
                </TableRow>
              </TableHeader>
              <TableBody>
                  {filtrados.length === 0 ? (
                  <TableRow>
                    <Td colSpan={4 + (mostrarPVenta ? 1 : 0) + (esDestinoEspecifico ? 1 : 0)} className="py-8 text-center text-surface-500">
                      {busqueda ? t("Sin resultados para tu búsqueda") : t("No hay productos registrados")}
                    </Td>
                  </TableRow>
                ) : (
                  filtrados.map((p) => (
                    <TableRow
                      key={p.id}
                      onClick={() => elegirProducto(p.id)}
                      className="cursor-pointer hover:bg-surface-700/50 transition-colors"
                    >
                      <Td className="font-medium">{p.nombre}</Td>
                      <Td className="text-surface-500">{p.categoria || "—"}</Td>
                      <Td className="text-right font-mono text-primary-500">{fmt2(p.cantidad_general)} <span className="text-surface-500 text-xs">{p.unidad_medida}</span></Td>
                      <Td className="text-right font-mono">${p.precio_unitario.toFixed(2)}</Td>
                      {mostrarPVenta && (
                        <Td className="text-right font-mono text-primary-500">
                          ${p.precio_venta != null ? p.precio_venta.toFixed(2) : "—"}
                        </Td>
                      )}
                      {esDestinoEspecifico && (
                        <Td className="text-right">
                          <button
                            onClick={(e) => { e.stopPropagation(); descontinuar(p.id); }}
                            className="text-danger-500 hover:text-danger-400 transition-colors p-1"
                            title={t("Descontinuar producto")}
                          >
                            <Trash2 size={16} />
                          </button>
                        </Td>
                      )}
                    </TableRow>
                  ))
                )}
              </TableBody>
            </Table>
          </div>
        </SectionCard>
      </div>
    </div>
  );
}
