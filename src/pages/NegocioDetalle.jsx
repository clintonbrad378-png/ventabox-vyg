import { useState, useEffect, useCallback, useMemo } from "react";
import { useParams, useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowLeft, Package, ShoppingCart, DollarSign, BarChart3, Wallet,
  Plus, Trash2, Search, Minus, X, TrendingUp, AlertTriangle, Store,
  RefreshCw, Calendar, Check, Settings, Banknote, Smartphone,
  Printer, Download, Pencil, ChevronDown, FileSpreadsheet,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2, parseNum, a2, redondear } from "../utils/numbers";
import { fechaLocal, mesLocal } from "../utils/date";
import { Button, Input, Textarea, Modal, KpiCard, SectionCard, Badge, Select } from "../components/ui";
import { applyDocumentPage, applyTicketPage } from "../utils/print";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";
import NegocioCharts from "./components/NegocioCharts";
import NegocioTopProductos from "./components/NegocioTopProductos";

const TABS = [
  { key: "inventario", label: "Inventario", icon: Package },
  { key: "ventas", label: "Ventas", icon: ShoppingCart },
  { key: "gastos", label: "Gastos", icon: DollarSign },
  { key: "mermas", label: "Mermas", icon: Trash2 },
  { key: "resumen", label: "Resumen", icon: BarChart3 },
  { key: "config", label: "Configuración", icon: Settings },
];

export default function NegocioDetalle() {
  const { negocioId } = useParams();
  const navigate = useNavigate();
  const { success, error } = useToast();
  const { t } = useLang();
  const nid = parseInt(negocioId);

  const [activeTab, setActiveTab] = useState("inventario");
  const [negocio, setNegocio] = useState(null);
  const [kpi, setKpi] = useState(null);
  const [loading, setLoading] = useState(true);

  // Inventario
  const [inventario, setInventario] = useState([]);
  const [loadingInv, setLoadingInv] = useState(false);
  const [showReabastecer, setShowReabastecer] = useState(false);
  const [fuentesReabastecer, setFuentesReabastecer] = useState({ general: [], tienda: [], almacen: [] });
  const [almacenesReab, setAlmacenesReab] = useState([]);
  const [almacenReabId, setAlmacenReabId] = useState("");
  const [reabastecerSearch, setReabastecerSearch] = useState("");
  const [reabastecerForm, setReabastecerForm] = useState({ product_id: "", cantidad: "", precio_venta: "", stock_minimo: "", origen: "general", cantidadTienda: "" });

  // Ventas
  const [carrito, setCarrito] = useState([]);
  const [dependiente, setDependiente] = useState("");
  const [notas, setNotas] = useState("");
  const [ventas, setVentas] = useState([]);
  const [periodoVentas, setPeriodoVentas] = useState("dia");
  const [filtroFecha, setFiltroFecha] = useState("");
  const [filtroMesVentas, setFiltroMesVentas] = useState(() => mesLocal());
  const [loadingVentas, setLoadingVentas] = useState(false);
  const [ventaSearch, setVentaSearch] = useState("");
  const [cantDraft, setCantDraft] = useState({});
  const [resumenPagos, setResumenPagos] = useState(null);
  // Pago del carrito: efectivo | transferencia | mixto
  const [modoPago, setModoPago] = useState("efectivo");
  const [montoTransferencia, setMontoTransferencia] = useState("");

  // Configuración del negocio (límite de transferencia por venta, 0 = sin límite)
  const [limiteTransferencia, setLimiteTransferencia] = useState(0);
  const [limiteDraft, setLimiteDraft] = useState("");
  const [savingLimite, setSavingLimite] = useState(false);

  // Rango [desde, hasta] del período de ventas elegido
  const rangoVentas = (() => {
    if (periodoVentas === "mes" && filtroMesVentas) {
      const [y, m] = filtroMesVentas.split("-").map(Number);
      const ultimo = new Date(y, m, 0).getDate();
      const mm = String(m).padStart(2, "0");
      return { desde: `${y}-${mm}-01`, hasta: `${y}-${mm}-${String(ultimo).padStart(2, "0")}` };
    }
    const d = filtroFecha || fechaLocal();
    return { desde: d, hasta: d };
  })();

  // Gastos
  const [gastos, setGastos] = useState([]);
  const [filtroMes, setFiltroMes] = useState(() => mesLocal());
  const [loadingGastos, setLoadingGastos] = useState(false);
  const [showGastoModal, setShowGastoModal] = useState(false);
  const [gastoForm, setGastoForm] = useState({ categoria: "", descripcion: "", monto: "", fecha: "" });

  // Mermas del negocio (generan su gasto automáticamente)
  const [mermasNegocio, setMermasNegocio] = useState([]);
  const [loadingMermas, setLoadingMermas] = useState(false);
  const [showMermaModal, setShowMermaModal] = useState(false);
  const [mermaSearch, setMermaSearch] = useState("");
  const [mermaForm, setMermaForm] = useState({ product_id: "", cantidad: "", destino: "" });

  // Gráficos del resumen (como la sección de Gastos, pero del negocio)
  const [evolucionNegocio, setEvolucionNegocio] = useState([]);
  const [gastosCategoriaNegocio, setGastosCategoriaNegocio] = useState([]);
  const [totalesGastosNegocio, setTotalesGastosNegocio] = useState(null);
  const [topProductos, setTopProductos] = useState([]);
  // Período del resumen (Día/Mes): rige pagos y desglose de gastos
  const [periodoResumen, setPeriodoResumen] = useState("mes");
  const [fechaResumen, setFechaResumen] = useState(() => fechaLocal());
  const [resumenPagosResumen, setResumenPagosResumen] = useState(null);

  // Rango [desde, hasta] del período del resumen elegido
  const rangoResumen = (() => {
    if (periodoResumen === "mes" && filtroMes) {
      const [y, m] = filtroMes.split("-").map(Number);
      const ultimo = new Date(y, m, 0).getDate();
      const mm = String(m).padStart(2, "0");
      return { desde: `${y}-${mm}-01`, hasta: `${y}-${mm}-${String(ultimo).padStart(2, "0")}` };
    }
    const d = fechaResumen || fechaLocal();
    return { desde: d, hasta: d };
  })();

  // Cargar negocio info + dashboard
  const cargarNegocio = useCallback(async () => {
    setLoading(true);
    try {
      const [negociosList, dash] = await Promise.all([
        invoke("listar_negocios"),
        invoke("obtener_dashboard_cadena"),
      ]);
      const found = negociosList.find((n) => n.id === nid);
      if (!found || found.bloqueado) {
        error(
          found?.bloqueado
            ? t("Este negocio está bloqueado por el límite del Plan Básico")
            : t("Negocio no encontrado")
        );
        navigate("/cadena");
        return;
      }
      setNegocio(found);
      const k = dash.negocios.find((x) => x.negocio_id === nid);
      if (k) setKpi(k);
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [nid, navigate, error, t]);

  const cargarInventario = useCallback(async () => {
    setLoadingInv(true);
    try {
      const data = await invoke("listar_inventario_negocio", { negocioId: nid });
      setInventario(data);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingInv(false);
    }
  }, [nid, error]);

  const cargarVentas = useCallback(async () => {
    setLoadingVentas(true);
    try {
      const { desde, hasta } = rangoVentas;
      const [lista, resumen] = await Promise.all([
        invoke("listar_ventas_negocio", { negocioId: nid, fecha: null, desde, hasta }),
        invoke("obtener_resumen_pagos_negocio", { negocioId: nid, desde, hasta }),
      ]);
      setVentas(lista);
      setResumenPagos(resumen);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingVentas(false);
    }
  }, [nid, periodoVentas, filtroFecha, filtroMesVentas, error]);

  const cargarConfig = useCallback(async () => {
    try {
      const cfg = await invoke("obtener_config_negocio", { negocioId: nid });
      setLimiteTransferencia(cfg.limite_transferencia ?? 0);
      setLimiteDraft(String(cfg.limite_transferencia ?? 0));
    } catch (e) {
      error(String(e));
    }
  }, [nid, error]);

  const cargarGastos = useCallback(async () => {
    setLoadingGastos(true);
    try {
      const data = await invoke("listar_gastos_negocio", { negocioId: nid, mes: filtroMes || null });
      setGastos(data);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingGastos(false);
    }
  }, [nid, filtroMes, error]);

  const cargarMermasNegocio = useCallback(async () => {
    setLoadingMermas(true);
    try {
      const data = await invoke("listar_mermas_negocio", { negocioId: nid, mes: filtroMes || null });
      setMermasNegocio(data);
    } catch (e) {
      error(String(e));
    } finally {
      setLoadingMermas(false);
    }
  }, [nid, filtroMes, error]);

  // Pagos + desglose del período elegido + evolución de 12 meses
  const cargarGraficosNegocio = useCallback(async () => {
    try {
      const { desde, hasta } = rangoResumen;
      const [resumen, evolucion, pagos, top] = await Promise.all([
        invoke("obtener_resumen_gastos_negocio", { negocioId: nid, desde, hasta }),
        invoke("obtener_evolucion_mensual_negocio", { negocioId: nid, meses: 12 }),
        invoke("obtener_resumen_pagos_negocio", { negocioId: nid, desde, hasta }),
        invoke("obtener_top_productos_negocio", { negocioId: nid, desde, hasta, limite: 20 }),
      ]);
      setGastosCategoriaNegocio(resumen.total_por_categoria || []);
      setTotalesGastosNegocio({ operativos: resumen.gastos_operativos || 0, mermas: resumen.total_mermas || 0 });
      setEvolucionNegocio(evolucion || []);
      setResumenPagosResumen(pagos);
      setTopProductos(top || []);
    } catch (e) {
      console.error("Error cargando gráficos del negocio:", e);
    }
  }, [nid, periodoResumen, fechaResumen, filtroMes]);

  useEffect(() => { cargarNegocio(); }, [cargarNegocio]);
  useEffect(() => { cargarInventario(); }, [cargarInventario]);
  useEffect(() => { cargarVentas(); }, [cargarVentas]);
  useEffect(() => { cargarGastos(); }, [cargarGastos]);
  useEffect(() => { cargarMermasNegocio(); }, [cargarMermasNegocio]);
  useEffect(() => { cargarConfig(); }, [cargarConfig]);
  useEffect(() => { cargarGraficosNegocio(); }, [cargarGraficosNegocio]);

  // ---- Reabastecer ----
  // Cada origen tiene su propio catálogo con su stock: la lista se filtra
  // según el origen elegido (igual que la sección de Mermas).
  async function abrirReabastecer() {
    setReabastecerForm({ product_id: "", cantidad: "", precio_venta: "", stock_minimo: "", origen: "general", cantidadTienda: "" });
    setReabastecerSearch("");
    try {
      const [general, tienda, almacenes] = await Promise.all([
        invoke("listar_inventario_general_disponible"),
        invoke("listar_inventario_tienda"),
        invoke("listar_almacenes").catch(() => []),
      ]);
      const lista = (almacenes || []).filter((a) => !a.bloqueado);
      setAlmacenesReab(lista);
      // La lista se recarga en cada apertura: conservar la selección solo si
      // el almacén sigue existiendo; si no, usar el primero (o limpiar).
      setAlmacenReabId((prev) => {
        if (lista.some((a) => String(a.id) === String(prev))) return prev;
        return lista.length > 0 ? String(lista[0].id) : "";
      });
      setFuentesReabastecer({
        general: (general || [])
          .map((p) => ({
            product_id: p.product_id ?? p.id,
            nombre: p.nombre,
            stock: p.cantidad_general ?? p.cantidad ?? 0,
            costo: p.precio_unitario ?? 0,
            unidad: p.unidad_medida,
          }))
          .filter((p) => p.stock > 0),
        tienda: (tienda || [])
          .map((s) => ({
            product_id: s.product_id,
            nombre: s.nombre,
            stock: s.cantidad ?? 0,
            costo: s.precio_unitario ?? 0,
            venta: s.precio_venta ?? 0,
            unidad: s.unidad_medida,
          }))
          .filter((p) => p.stock > 0),
        almacen: [],
      });
    } catch (e) {
      error(String(e));
    }
    setShowReabastecer(true);
  }

  async function cargarAlmacenReab(warehouseId) {
    if (!warehouseId) {
      setFuentesReabastecer((prev) => ({ ...prev, almacen: [] }));
      return;
    }
    try {
      const items = await invoke("listar_inventario_almacen", { warehouseId: parseInt(warehouseId) });
      setFuentesReabastecer((prev) => ({
        ...prev,
        almacen: (items || [])
          .map((w) => ({
            product_id: w.product_id,
            nombre: w.nombre,
            stock: w.cantidad ?? 0,
            costo: w.precio_unitario ?? 0,
            unidad: w.unidad_medida,
          }))
          .filter((p) => p.stock > 0),
      }));
    } catch (e) {
      error(String(e));
    }
  }

  const origenReab = reabastecerForm.origen || "general";

  // El inventario del almacén elegido se carga solo cuando se usa como
  // origen: así siempre se consulta el almacén actualmente seleccionado
  // (incluidos los recién creados) y no un id obsoleto del estado.
  useEffect(() => {
    if (!showReabastecer || origenReab !== "almacen" || !almacenReabId) return;
    cargarAlmacenReab(almacenReabId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [showReabastecer, origenReab, almacenReabId]);

  // Catálogo visible según origen. En mixto se unen ambas fuentes por
  // product_id (el desglose se hace abajo con los inputs, no en la lista).
  const listaReabastecer = (() => {
    if (origenReab === "tienda") return fuentesReabastecer.tienda;
    if (origenReab === "almacen") return fuentesReabastecer.almacen;
    if (origenReab === "mixto") {
      const map = new Map();
      for (const g of fuentesReabastecer.general) {
        map.set(g.product_id, { ...g, stockGeneral: g.stock, stockTienda: 0, venta: 0 });
      }
      for (const s of fuentesReabastecer.tienda) {
        const prev = map.get(s.product_id);
        if (prev) {
          prev.stockTienda = s.stock;
          prev.venta = s.venta;
          if (!prev.unidad) prev.unidad = s.unidad;
        } else {
          map.set(s.product_id, { ...s, stockGeneral: 0, stockTienda: s.stock });
        }
      }
      return [...map.values()].sort((a, b) => a.nombre.localeCompare(b.nombre));
    }
    return fuentesReabastecer.general;
  })();

  const productosFiltradosReabastecer = listaReabastecer.filter((p) =>
    p.nombre.toLowerCase().includes(reabastecerSearch.toLowerCase())
  );

  const prodReabSeleccionado = listaReabastecer.find(
    (p) => String(p.product_id) === String(reabastecerForm.product_id)
  );

  async function handleReabastecer() {
    if (!reabastecerForm.product_id || !reabastecerForm.cantidad || !reabastecerForm.precio_venta) {
      error(t("Producto, cantidad y precio venta son obligatorios"));
      return;
    }
    const cantidad = a2(parseNum(reabastecerForm.cantidad));
    const precioVenta = a2(parseNum(reabastecerForm.precio_venta));
    if (!(cantidad > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }
    if (!(precioVenta > 0)) { error(t("El precio venta debe ser mayor a 0")); return; }
    const origen = reabastecerForm.origen || "general";
    const prod = prodReabSeleccionado;
    const dispGeneral = prod ? (prod.stockGeneral ?? prod.stock ?? 0) : Infinity;
    const dispTienda = prod ? (prod.stockTienda ?? prod.stock ?? 0) : Infinity;
    const dispAlmacen = prod ? (prod.stock ?? 0) : Infinity;
    let cantidadTienda = null;
    if (origen === "general" && cantidad > dispGeneral) {
      error(t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", { nombre: prod?.nombre ?? "", stock: fmt2(dispGeneral), unidad: prod?.unidad_medida || "" }));
      return;
    }
    if (origen === "tienda" && cantidad > dispTienda) {
      error(t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", { nombre: prod?.nombre ?? "", stock: fmt2(dispTienda), unidad: prod?.unidad_medida || "" }));
      return;
    }
    if (origen === "almacen") {
      if (!almacenReabId) { error(t("Selecciona el almacén de origen")); return; }
      if (cantidad > dispAlmacen) {
        error(t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", { nombre: prod?.nombre ?? "", stock: fmt2(dispAlmacen), unidad: prod?.unidad_medida || "" }));
        return;
      }
    }
    if (origen === "mixto") {
      cantidadTienda = a2(parseNum(reabastecerForm.cantidadTienda));
      if (!(cantidadTienda > 0) || !(cantidadTienda < cantidad)) {
        error(t("La cantidad desde tienda debe ser mayor a 0 y menor al total"));
        return;
      }
      const cantGeneral = a2(cantidad - cantidadTienda);
      if (cantidadTienda > dispTienda || cantGeneral > dispGeneral) {
        error(t("Stock insuficiente para el desglose elegido, revisa ambas fuentes"));
        return;
      }
    }
    try {
      const stockMin = reabastecerForm.stock_minimo ? a2(parseNum(reabastecerForm.stock_minimo)) : null;
      let msg;
      if (origen === "almacen") {
        msg = await invoke("transferir_desde_almacen_a_negocio", {
          input: {
            warehouse_id: parseInt(almacenReabId),
            negocio_id: nid,
            product_id: parseInt(reabastecerForm.product_id),
            cantidad,
            precio_venta: precioVenta,
            stock_minimo: stockMin,
          },
        });
      } else {
        msg = await invoke("transferir_a_negocio", {
          input: {
            negocio_id: nid,
            product_id: parseInt(reabastecerForm.product_id),
            cantidad,
            precio_venta: precioVenta,
            stock_minimo: stockMin,
            origen,
            cantidad_tienda: cantidadTienda,
          },
        });
      }
      success(msg);
      setShowReabastecer(false);
      cargarInventario();
      // también refrescar dashboard para actualizar valor inventario
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Ventas carrito ----
  const filtradosVenta = inventario.filter((i) =>
    i.nombre.toLowerCase().includes(ventaSearch.toLowerCase())
  );

  function agregarAlCarrito(item) {
    setCarrito((prev) => {
      const existe = prev.find((p) => p.product_id === item.product_id);
      if (existe) {
        if (existe.cantidad >= item.cantidad) return prev;
        return prev.map((p) =>
          p.product_id === item.product_id ? { ...p, cantidad: redondear(p.cantidad + 1) } : p
        );
      }
      return [...prev, {
        product_id: item.product_id,
        nombre: item.nombre,
        cantidad: 1,
        precio_venta: item.precio_venta,
        stock: item.cantidad,
        unidad_medida: item.unidad_medida,
      }];
    });
  }

  function cambiarCant(id, delta) {
    setCantDraft((prev) => { const { [id]: _, ...rest } = prev; return rest; });
    setCarrito((prev) =>
      prev.map((p) => {
        if (p.product_id !== id) return p;
        const nueva = redondear(p.cantidad + delta);
        if (nueva <= 0) return null;
        if (nueva > p.stock) return p;
        return { ...p, cantidad: nueva };
      }).filter(Boolean)
    );
  }

  function fijarCantidad(id) {
    const draft = cantDraft[id];
    setCantDraft((prev) => { const { [id]: _, ...rest } = prev; return rest; });
    if (draft === undefined || draft === "") return;
    const n = a2(parseNum(draft));
    if (!(n > 0)) return;
    const prod = carrito.find((p) => p.product_id === id);
    if (prod && n > prod.stock) {
      error(t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", { nombre: prod.nombre, stock: fmt2(prod.stock), unidad: prod.unidad_medida || "" }));
      return;
    }
    setCarrito((prev) => prev.map((p) => p.product_id === id ? { ...p, cantidad: n } : p));
  }

  function quitarDelCarrito(id) {
    setCarrito((prev) => prev.filter((p) => p.product_id !== id));
  }

  const totalCarrito = carrito.reduce((s, p) => s + a2(p.precio_venta * p.cantidad), 0);

  // Desglose del pago según modo (espejo de la venta principal):
  // la transferencia se topa al límite del negocio y el resto va en efectivo.
  const capTransferencia = a2(limiteTransferencia > 0 ? Math.min(totalCarrito, limiteTransferencia) : totalCarrito);
  const pagoNegocio = (() => {
    const total = a2(totalCarrito);
    if (modoPago === "transferencia") return { transferencia: total, efectivo: 0 };
    if (modoPago === "mixto") {
      const ti = montoTransferencia === "" ? capTransferencia : a2(parseNum(montoTransferencia));
      const tr = a2(Math.min(Math.max(ti, 0), capTransferencia));
      return { transferencia: tr, efectivo: a2(total - tr) };
    }
    return { transferencia: 0, efectivo: total };
  })();

  // Si el tope baja (quitar productos, cambio de límite), recorta lo tecleado.
  useEffect(() => {
    if (modoPago === "mixto" && montoTransferencia !== "") {
      const v = a2(parseNum(montoTransferencia));
      if (v > capTransferencia) setMontoTransferencia(String(capTransferencia));
    }
  }, [capTransferencia, modoPago]);

  async function registrarVenta() {
    if (carrito.length === 0) { error(t("El carrito está vacío")); return; }
    if (!(pagoNegocio.transferencia >= 0) || pagoNegocio.transferencia > totalCarrito) { error(t("Monto de transferencia inválido")); return; }
    if (modoPago === "transferencia" && limiteTransferencia > 0 && totalCarrito > limiteTransferencia) {
      error(t("El total supera el límite de transferencia. Usa pago mixto."));
      return;
    }
    try {
      const items = carrito.map((p) => ({ product_id: p.product_id, cantidad: p.cantidad }));
      await invoke("registrar_venta_negocio", {
        input: {
          negocio_id: nid,
          items,
          dependiente: dependiente.trim() || null,
          notas: notas.trim() || null,
          modo_pago: modoPago,
          monto_transferencia: pagoNegocio.transferencia,
          monto_efectivo: pagoNegocio.efectivo,
        },
      });
      success(t("Venta registrada correctamente"));
      setCarrito([]);
      setDependiente("");
      setNotas("");
      setMontoTransferencia("");
      cargarInventario();
      cargarVentas();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  async function guardarLimite() {
    const v = a2(parseNum(limiteDraft));
    if (!(v >= 0)) { error(t("El límite no puede ser negativo")); return; }
    setSavingLimite(true);
    try {
      const cfg = await invoke("guardar_config_negocio", { negocioId: nid, limiteTransferencia: v });
      setLimiteTransferencia(cfg.limite_transferencia ?? 0);
      setLimiteDraft(String(cfg.limite_transferencia ?? 0));
      success(t("Límite guardado"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingLimite(false);
    }
  }

  async function deshacerVenta(id) {
    if (!confirm(t("¿Deshacer esta venta? El stock se restaurará."))) return;
    try {
      const msg = await invoke("deshacer_venta_negocio", { negocioSaleId: id });
      success(msg);
      cargarInventario();
      cargarVentas();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Historial del negocio (como el Historial de Ventas principal) ----
  const [diaExpandido, setDiaExpandido] = useState(null);
  const [showPrintPreview, setShowPrintPreview] = useState(false);
  const [showSalePrint, setShowSalePrint] = useState(null);
  const [showDayPrint, setShowDayPrint] = useState(null);
  const [printing, setPrinting] = useState(false);
  const [exportandoResumen, setExportandoResumen] = useState(null); // "pdf" | "excel" | null
  const [exportandoVenta, setExportandoVenta] = useState(null);
  const [exportandoDia, setExportandoDia] = useState(null);
  const [editingVenta, setEditingVenta] = useState(null);
  const [editDependiente, setEditDependiente] = useState("");
  const [editNotas, setEditNotas] = useState("");

  // Ventas del período agrupadas por día (ya vienen con sus items)
  const diasNegocio = useMemo(() => {
    const map = new Map();
    for (const v of ventas) {
      const f = (v.created_at || "").slice(0, 10);
      if (!map.has(f)) map.set(f, { fecha: f, ventas: [], total: 0, cantidad: 0 });
      const g = map.get(f);
      g.ventas.push(v);
      g.total = a2(g.total + (v.total || 0));
      g.cantidad += 1;
    }
    return [...map.values()].sort((a, b) => b.fecha.localeCompare(a.fecha));
  }, [ventas]);

  // Al cambiar el período se colapsa el día expandido
  useEffect(() => { setDiaExpandido(null); }, [periodoVentas, filtroFecha, filtroMesVentas]);

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Resumen del período: hoja grande (A4).
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  const handlePrintTicket = () => {
    setPrinting(true);
    setTimeout(() => {
      // Venta individual / día: ticket térmico.
      applyTicketPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  // Filas del export por día: mismas 4 columnas que el encabezado
  // (Producto, Cant, P/Vta, Subtotal).
  function filasPdfNegocio(lista) {
    const rows = [];
    let total = 0;
    for (const v of lista) {
      for (const item of v.items || []) {
        rows.push([
          item.nombre,
          fmt2(item.cantidad),
          `$${Number(item.precio_unitario).toFixed(2)}`,
          `$${Number(item.subtotal).toFixed(2)}`,
        ]);
        total = a2(total + (item.subtotal || 0));
      }
    }
    return { rows, total };
  }

  const columnasPdfNegocio = () => [
    { header: t("Producto"), align: "left", width: 0.26 },
    { header: t("Cant"), align: "right", width: 0.1 },
    { header: t("P/Vta"), align: "right", width: 0.12 },
    { header: t("P/Costo"), align: "right", width: 0.12 },
    { header: t("Ganancia"), align: "right", width: 0.12 },
    { header: t("Subtotal"), align: "right", width: 0.14 },
    { header: t("Pago"), align: "left", width: 0.14 },
  ];

  function filasPdfNegocioConPago(lista) {
    // Resumen del período: producto, cantidad, precios, ganancia, subtotal y modo de pago
    const rows = [];
    let total = 0;
    for (const v of lista) {
      const pago = (v.modo_pago || "efectivo") === "efectivo" ? t("Efectivo")
        : v.modo_pago === "transferencia" ? t("Transferencia") : t("Mixto");
      for (const item of v.items || []) {
        rows.push([
          item.nombre,
          fmt2(item.cantidad),
          `$${Number(item.precio_unitario).toFixed(2)}`,
          `$${Number(item.precio_costo).toFixed(2)}`,
          `$${Number(item.ganancia || 0).toFixed(2)}`,
          `$${Number(item.subtotal).toFixed(2)}`,
          pago,
        ]);
        total = a2(total + (item.subtotal || 0));
      }
    }
    return { rows, total };
  }

  // Payload único: lo comparten la exportación a PDF y la exportación a Excel.
  function construirPayloadResumen() {
    const { rows, total } = filasPdfNegocioConPago(ventas);
    return {
      title: t("Ventas de {negocio}", { negocio: negocio?.nombre || "" }),
      subtitle: `${rangoVentas.desde} — ${rangoVentas.hasta}`,
      columns: columnasPdfNegocio(),
      rows,
      footer: [t("Total General"), "", "", "", "", `$${total.toFixed(2)}`, ""],
    };
  }

  async function handleExportResumen(formato) {
    if (exportandoResumen) return;
    setExportandoResumen(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadResumen());
      success(t(claveGuardado(formato), { ruta: path }));
      setShowPrintPreview(false);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoResumen(null);
    }
  }

  function construirPayloadVenta(venta) {
    return {
      title: t("Venta #{id} — {negocio}", { id: venta.id, negocio: negocio?.nombre || "" }),
      subtitle: `${venta.created_at}${venta.dependiente ? ` — ${t("Dependiente: {nombre}", { nombre: venta.dependiente })}` : ""}`,
      columns: [
        { header: t("Producto"), align: "left", width: 0.35 },
        { header: t("Cant"), align: "right", width: 0.15 },
        { header: t("P/Vta"), align: "right", width: 0.2 },
        { header: t("Subtotal"), align: "right", width: 0.3 },
      ],
      rows: (venta.items || []).map((item) => [
        item.nombre,
        fmt2(item.cantidad),
        `$${Number(item.precio_unitario).toFixed(2)}`,
        `$${Number(item.subtotal).toFixed(2)}`,
      ]),
      footer: ["", "", t("Total"), `$${Number(venta.total).toFixed(2)}`],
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

  function construirPayloadDia(dia) {
    const { rows, total } = filasPdfNegocio(dia.ventas);
    return {
      title: t("Ventas de {negocio} — {fecha}", { negocio: negocio?.nombre || "", fecha: dia.fecha }),
      subtitle: `${t("{n} venta(s)", { n: dia.cantidad })} — ${t("Total")}: $${total.toFixed(2)}`,
      columns: [
        { header: t("Producto"), align: "left", width: 0.35 },
        { header: t("Cant"), align: "right", width: 0.15 },
        { header: t("P/Vta"), align: "right", width: 0.2 },
        { header: t("Subtotal"), align: "right", width: 0.3 },
      ],
      rows,
      footer: ["", "", t("Total"), `$${total.toFixed(2)}`],
    };
  }

  async function handleExportDia(formato, dia) {
    if (!dia || exportandoDia) return;
    setExportandoDia(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadDia(dia));
      success(t(claveGuardado(formato), { ruta: path }));
      setShowDayPrint(null);
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoDia(null);
    }
  }

  function abrirEditarVenta(v) {
    setEditingVenta(v);
    setEditDependiente(v.dependiente || "");
    setEditNotas(v.notas || "");
  }

  async function handleEditarVenta() {
    if (!editingVenta) return;
    try {
      const msg = await invoke("editar_venta_negocio", {
        negocioSaleId: editingVenta.id,
        dependiente: editDependiente.trim() || null,
        notas: editNotas.trim() || null,
      });
      success(msg);
      setEditingVenta(null);
      cargarVentas();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Gastos ----
  const totalGastosMes = gastos.reduce((s, g) => s + g.monto, 0);

  async function handleRegistrarGasto() {
    if (!gastoForm.categoria.trim() || !gastoForm.monto) {
      error(t("Categoría y monto son obligatorios"));
      return;
    }
    const monto = a2(parseNum(gastoForm.monto));
    if (!(monto > 0)) { error(t("El monto debe ser mayor a 0")); return; }
    try {
      await invoke("registrar_gasto_negocio", {
        input: {
          negocio_id: nid,
          categoria: gastoForm.categoria.trim(),
          descripcion: gastoForm.descripcion.trim() || null,
          monto,
          fecha: gastoForm.fecha || null,
        },
      });
      success(t("Gasto registrado"));
      setShowGastoModal(false);
      setGastoForm({ categoria: "", descripcion: "", monto: "", fecha: "" });
      cargarGastos();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  async function eliminarGasto(id) {
    if (!confirm(t("¿Eliminar este gasto?"))) return;
    try {
      await invoke("eliminar_gasto_negocio", { id });
      success(t("Gasto eliminado"));
      cargarGastos();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  // ---- Mermas del negocio ----
  const totalMermasMes = mermasNegocio.reduce((s, m) => s + (m.monto || 0), 0);

  function abrirMermaModal() {
    setMermaForm({ product_id: "", cantidad: "", destino: "" });
    setMermaSearch("");
    setShowMermaModal(true);
  }

  const mermaProductosFiltrados = inventario.filter((i) =>
    i.nombre.toLowerCase().includes(mermaSearch.toLowerCase())
  );

  async function handleRegistrarMerma() {
    if (!mermaForm.product_id || !mermaForm.cantidad) {
      error(t("Producto y cantidad son obligatorios"));
      return;
    }
    const cantidad = a2(parseNum(mermaForm.cantidad));
    if (!(cantidad > 0)) { error(t("La cantidad debe ser mayor a 0")); return; }
    try {
      await invoke("registrar_merma_negocio", {
        input: {
          negocio_id: nid,
          product_id: parseInt(mermaForm.product_id),
          cantidad,
          destino: mermaForm.destino.trim() || null,
        },
      });
      success(t("Merma registrada correctamente"));
      setShowMermaModal(false);
      cargarInventario();
      cargarMermasNegocio();
      // La merma genera su gasto: refrescar gastos y KPIs
      cargarGastos();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  async function eliminarMerma(id) {
    if (!confirm(t("¿Eliminar esta merma? El stock se restaurará y su gasto se borrará."))) return;
    try {
      const msg = await invoke("eliminar_merma_negocio", { id });
      success(msg);
      cargarInventario();
      cargarMermasNegocio();
      cargarGastos();
      cargarNegocio();
    } catch (e) {
      error(String(e));
    }
  }

  if (loading) {
    return (
      <div className="space-y-6 animate-pulse">
        <div className="h-10 bg-surface-800/50 rounded-xl border border-surface-700" />
        <div className="h-64 bg-surface-800/50 rounded-2xl border border-surface-700" />
      </div>
    );
  }

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex items-center gap-3">
        <Button variant="ghost" size="icon" onClick={() => navigate("/cadena")} aria-label={t("Volver")}>
          <ArrowLeft size={18} />
        </Button>
        <div className="w-10 h-10 rounded-xl bg-primary-500/10 flex items-center justify-center">
          <Store size={20} className="text-primary-500" />
        </div>
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight">{negocio?.nombre}</h2>
          {negocio?.descripcion && <p className="text-surface-500 text-sm">{negocio.descripcion}</p>}
        </div>
      </div>

      {/* Tabs */}
      <div className="flex gap-2 overflow-x-auto pb-2 border-b border-surface-700">
        {TABS.map((tab) => (
          <Button
            key={tab.key}
            variant={activeTab === tab.key ? "primary" : "ghost"}
            size="sm"
            icon={tab.icon}
            onClick={() => setActiveTab(tab.key)}
            className="whitespace-nowrap"
          >
            {t(tab.label)}
          </Button>
        ))}
      </div>

      {/* Tab: Inventario */}
      {activeTab === "inventario" && (
        <div className="space-y-4">
          <div className="flex items-center justify-between">
            <h3 className="text-lg font-semibold text-surface-50 flex items-center gap-2">
              <Package size={18} className="text-primary-500" /> {t("Inventario del Negocio")}
            </h3>
            <Button icon={Plus} onClick={abrirReabastecer}>{t("Reabastecer")}</Button>
          </div>

          {loadingInv ? (
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
              {[1,2,3].map(i => <div key={i} className="h-36 animate-pulse bg-surface-800/50 rounded-xl border border-surface-700" />)}
            </div>
          ) : inventario.length === 0 ? (
            <div className="rounded-2xl border border-surface-700 p-8 text-center text-surface-500 bg-surface-800/50">
              <Package className="w-14 h-14 mx-auto mb-3 opacity-50" />
              <p>{t("Sin productos en este negocio")}</p>
              <p className="text-sm mt-1">{t("Usa Reabastecer para traer productos del inventario general, la tienda principal o un almacén")}</p>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
              {inventario.map((item) => {
                const bajoStock = item.stock_minimo > 0 && item.cantidad <= item.stock_minimo;
                return (
                  <div key={item.id} className="rounded-2xl border border-surface-700 p-5 bg-surface-800/50">
                    <div className="flex items-start justify-between mb-3">
                      <div className="min-w-0 pr-2">
                        <h4 className="font-semibold text-surface-50 truncate">{item.nombre}</h4>
                        {item.categoria && <Badge variant="outline" size="sm" className="mt-1">{item.categoria}</Badge>}
                      </div>
                      {bajoStock && <Badge variant="danger" size="sm" dot>{t("Bajo stock")}</Badge>}
                    </div>
                    <div className="grid grid-cols-2 gap-3 text-sm">
                      <div>
                        <p className="text-surface-500 text-xs">{t("Stock")}</p>
                        <p className={`text-lg font-bold font-mono ${bajoStock ? "text-danger-500" : "text-primary-500"}`}>{fmt2(item.cantidad)} {item.unidad_medida}</p>
                        <p className="text-xs text-surface-500">{t("Min: {min}", { min: fmt2(item.stock_minimo) })}</p>
                      </div>
                      <div className="text-right">
                        <p className="text-surface-500 text-xs">{t("P. Venta")}</p>
                        <p className="text-surface-100 font-mono font-semibold">${fmt2(item.precio_venta)}</p>
                        <p className="text-surface-500 text-xs">{t("Costo: ${costo}", { costo: fmt2(item.precio_costo) })}</p>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Tab: Ventas del día */}
      {activeTab === "ventas" && (
        <div className="space-y-6">
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
            {/* Productos disponibles */}
            <SectionCard title={t("Productos disponibles")} icon={Package}>
              <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 mb-3">
                <Search size={16} className="text-surface-500 flex-shrink-0" />
                <input
                  type="text"
                  value={ventaSearch}
                  onChange={(e) => setVentaSearch(e.target.value)}
                  placeholder={t("Buscar producto...")}
                  autoComplete="off"
                  spellCheck={false}
                  aria-label={t("Buscar producto...")}
                  className="flex-1 min-w-0 bg-transparent border-none outline-none text-surface-50 caret-primary-400 text-sm py-2.5 placeholder:text-surface-500 w-full"
                />
                {ventaSearch && (
                  <button
                    type="button"
                    onClick={() => setVentaSearch("")}
                    className="text-surface-500 hover:text-surface-200 p-1 rounded-md transition-colors shrink-0"
                    aria-label={t("Limpiar búsqueda")}
                    title={t("Limpiar búsqueda")}
                  >
                    <X size={14} />
                  </button>
                )}
              </div>
              <div className="max-h-[380px] overflow-y-auto space-y-2 pr-1">
                {filtradosVenta.length === 0 ? (
                  <p className="text-center text-surface-500 text-sm py-8">{t("Sin productos disponibles")}</p>
                ) : (
                  filtradosVenta.map((item) => (
                    <button
                      key={item.product_id}
                      onClick={() => agregarAlCarrito(item)}
                      className="w-full rounded-xl border border-surface-700 p-3 text-left hover:border-primary-500/40 hover:bg-surface-800/50 transition-colors flex items-center justify-between"
                    >
                      <div className="min-w-0">
                        <p className="font-medium text-sm text-surface-50 truncate">{item.nombre}</p>
                        <p className="text-xs text-surface-500">{t("Stock: {n} {unidad}", { n: fmt2(item.cantidad), unidad: item.unidad_medida })} • ${fmt2(item.precio_venta)}</p>
                      </div>
                      <Plus size={16} className="text-primary-500 flex-shrink-0 ml-2" />
                    </button>
                  ))
                )}
              </div>
            </SectionCard>

            {/* Carrito */}
            <SectionCard title={t("Carrito")} icon={ShoppingCart}>
              <div className="space-y-3">
                <div className="grid grid-cols-2 gap-3">
                  <Input
                    label={t("Dependiente")}
                    value={dependiente}
                    onChange={(e) => setDependiente(e.target.value)}
                    placeholder={t("Nombre dependiente (opcional)")}
                  />
                  <Input
                    label={t("Notas")}
                    value={notas}
                    onChange={(e) => setNotas(e.target.value)}
                    placeholder={t("Ej: ventas del martes")}
                  />
                </div>

                <div className="space-y-2 max-h-[220px] overflow-y-auto">
                  {carrito.length === 0 ? (
                    <p className="text-center text-surface-500 text-sm py-6">{t("Carrito vacío")}</p>
                  ) : (
                    carrito.map((p) => (
                      <div key={p.product_id} className="bg-surface-900/50 rounded-xl p-3 flex items-center justify-between border border-surface-700/50">
                        <div className="flex-1 min-w-0">
                          <p className="text-sm font-medium truncate">{p.nombre}</p>
                          <p className="text-primary-500 font-mono text-xs">${fmt2(p.precio_venta * p.cantidad)}</p>
                        </div>
                        <div className="flex items-center gap-1 ml-2">
                          <Button variant="ghost" size="icon" onClick={() => cambiarCant(p.product_id, -1)} aria-label={t("Reducir")}><Minus size={12} /></Button>
                          <input
                            value={cantDraft[p.product_id] !== undefined ? cantDraft[p.product_id] : p.cantidad}
                            onChange={(e) => setCantDraft((prev) => ({ ...prev, [p.product_id]: e.target.value }))}
                            onBlur={() => fijarCantidad(p.product_id)}
                            onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); fijarCantidad(p.product_id); e.currentTarget.blur(); } }}
                            inputMode="decimal"
                            className="font-mono text-sm w-14 text-center bg-surface-800 border border-surface-600 rounded-lg py-0.5 px-1 text-surface-50"
                          />
                          <Button variant="ghost" size="icon" onClick={() => cambiarCant(p.product_id, 1)} aria-label={t("Aumentar")}><Plus size={12} /></Button>
                          <Button variant="ghost" size="icon" onClick={() => quitarDelCarrito(p.product_id)} aria-label={t("Quitar")} className="text-danger-500"><X size={12} /></Button>
                        </div>
                      </div>
                    ))
                  )}
                </div>

                <div className="flex justify-between text-lg pt-3 border-t border-surface-700">
                  <span className="text-surface-300 font-medium">{t("Total")}</span>
                  <span className="text-primary-500 font-bold font-mono">${fmt2(totalCarrito)}</span>
                </div>

                {/* Modo de pago */}
                <div>
                  <label className="block text-xs font-medium text-surface-300 mb-1">{t("Modo de pago")}</label>
                  <div className="grid grid-cols-3 gap-2">
                    {[
                      { value: "efectivo", label: t("Efectivo"), icon: Banknote },
                      { value: "transferencia", label: t("Transferencia"), icon: Smartphone },
                      { value: "mixto", label: t("Mixto"), icon: Wallet },
                    ].map((m) => (
                      <button
                        key={m.value}
                        type="button"
                        onClick={() => { setModoPago(m.value); setMontoTransferencia(""); }}
                        className={`rounded-xl border px-2 py-2 text-xs font-medium flex items-center justify-center gap-1.5 transition-colors ${modoPago === m.value ? "border-primary-500 bg-primary-500/15 text-primary-300" : "border-surface-600 text-surface-400 hover:border-surface-500"}`}
                      >
                        <m.icon size={14} /> {m.label}
                      </button>
                    ))}
                  </div>
                </div>
                {modoPago === "transferencia" && (
                  <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3 space-y-1">
                    <div className="flex justify-between text-sm">
                      <span className="text-surface-400">{t("Todo por transferencia")}</span>
                      <span className="font-mono font-semibold text-primary-400">${fmt2(totalCarrito)}</span>
                    </div>
                    {limiteTransferencia > 0 && totalCarrito > limiteTransferencia ? (
                      <p className="text-xs text-warning-500">
                        {t("Excede el límite ({limite}). Cambia a Mixto para toparlo.", { limite: fmt2(limiteTransferencia) })}
                      </p>
                    ) : (
                      <p className="text-xs text-surface-500">
                        {limiteTransferencia > 0
                          ? t("Límite de transferencia: {limite}", { limite: fmt2(limiteTransferencia) })
                          : t("Sin límite de transferencia")}
                      </p>
                    )}
                  </div>
                )}
                {modoPago === "mixto" && (
                  <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3 space-y-2">
                    <div className="grid grid-cols-2 gap-3">
                      <Input
                        label={t("Transferencia")}
                        type="number" step="0.01" min="0" max={capTransferencia}
                        value={montoTransferencia}
                        onChange={(e) => {
                          const raw = e.target.value;
                          if (raw === "") { setMontoTransferencia(""); return; }
                          const v = a2(parseNum(raw));
                          setMontoTransferencia(v > capTransferencia ? String(capTransferencia) : raw);
                        }}
                        placeholder={fmt2(capTransferencia)}
                      />
                      <div className="flex flex-col justify-end pb-2.5">
                        <span className="text-xs font-medium text-surface-400">{t("Efectivo")}</span>
                        <span className="font-mono text-sm text-success-500">${fmt2(pagoNegocio.efectivo)}</span>
                      </div>
                    </div>
                    <p className="text-xs text-surface-500">
                      {limiteTransferencia > 0
                        ? t("Se topa al límite ({limite}); el resto va en efectivo.", { limite: fmt2(limiteTransferencia) })
                        : t("Sin límite de transferencia")}
                    </p>
                  </div>
                )}
                <Button onClick={registrarVenta} disabled={carrito.length === 0} className="w-full justify-center" icon={ShoppingCart}>
                  {t("Registrar Venta")}
                </Button>
              </div>
            </SectionCard>
          </div>

          {/* Historial ventas + resumen de pagos del período */}
          <SectionCard title={t("Historial de Ventas")} icon={Calendar}>
            <div className="flex flex-wrap items-center gap-3 mb-4">
              <div className="flex rounded-xl border border-surface-600 overflow-hidden">
                <button
                  type="button"
                  onClick={() => setPeriodoVentas("dia")}
                  className={`px-3 py-1.5 text-xs font-medium transition-colors ${periodoVentas === "dia" ? "bg-primary-500/20 text-primary-300" : "text-surface-400 hover:text-surface-200"}`}
                >
                  {t("Día")}
                </button>
                <button
                  type="button"
                  onClick={() => setPeriodoVentas("mes")}
                  className={`px-3 py-1.5 text-xs font-medium transition-colors ${periodoVentas === "mes" ? "bg-primary-500/20 text-primary-300" : "text-surface-400 hover:text-surface-200"}`}
                >
                  {t("Mes")}
                </button>
              </div>
              {periodoVentas === "dia" ? (
                <Input type="date" value={filtroFecha} onChange={(e) => setFiltroFecha(e.target.value)} className="w-auto" />
              ) : (
                <Input type="month" value={filtroMesVentas} onChange={(e) => setFiltroMesVentas(e.target.value)} className="w-auto" />
              )}
              <Button variant="ghost" size="sm" icon={RefreshCw} onClick={cargarVentas} disabled={loadingVentas}>{t("Actualizar")}</Button>
            </div>

            {resumenPagos && (
              <div className="grid grid-cols-2 md:grid-cols-4 gap-3 mb-4">
                <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-3">
                  <p className="text-xs text-surface-500">{t("Recaudado")}</p>
                  <p className="font-mono font-bold text-surface-50">${fmt2(resumenPagos.total_recaudado)}</p>
                  <p className="text-xs text-surface-500">{t("{n} ventas", { n: resumenPagos.total_ventas })}</p>
                </div>
                <div className="rounded-xl border border-success-500/30 bg-success-500/5 p-3">
                  <p className="text-xs text-surface-500 flex items-center gap-1"><Banknote size={12} /> {t("Efectivo")}</p>
                  <p className="font-mono font-bold text-success-500">${fmt2(resumenPagos.total_efectivo)}</p>
                  <p className="text-xs text-surface-500">{t("{n} ventas", { n: resumenPagos.ventas_efectivo + resumenPagos.ventas_mixto })}</p>
                </div>
                <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-3">
                  <p className="text-xs text-surface-500 flex items-center gap-1"><Smartphone size={12} /> {t("Transferencia")}</p>
                  <p className="font-mono font-bold text-primary-400">${fmt2(resumenPagos.total_transferencia)}</p>
                  <p className="text-xs text-surface-500">{t("{n} ventas", { n: resumenPagos.ventas_transferencia + resumenPagos.ventas_mixto })}</p>
                </div>
                <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-3">
                  <p className="text-xs text-surface-500">{t("Mixtas")}</p>
                  <p className="font-mono font-bold text-warning-500">{resumenPagos.ventas_mixto}</p>
                  <p className="text-xs text-surface-500">{t("del total")}</p>
                </div>
              </div>
            )}

            <div className="flex flex-wrap items-center gap-3 mb-4">
              <Button variant="outline" size="sm" icon={Printer} onClick={() => setShowPrintPreview(true)} disabled={loadingVentas || ventas.length === 0}>
                {t("Imprimir / PDF")}
              </Button>
              <Button variant="outline" size="sm" icon={Download} onClick={() => handleExportResumen("pdf")} disabled={ventas.length === 0 || exportandoResumen !== null} isLoading={exportandoResumen === "pdf"}>
                {exportandoResumen === "pdf" ? t("Generando...") : t("Exportar PDF")}
              </Button>
              <Button variant="outline" size="sm" icon={FileSpreadsheet} onClick={() => handleExportResumen("excel")} disabled={ventas.length === 0 || exportandoResumen !== null} isLoading={exportandoResumen === "excel"}>
                {exportandoResumen === "excel" ? t("Generando...") : t("Exportar Excel")}
              </Button>
            </div>

            {loadingVentas ? (
              <div className="space-y-2">{[1,2,3].map(i => <div key={i} className="h-16 animate-pulse bg-surface-800/50 rounded-xl border border-surface-700" />)}</div>
            ) : diasNegocio.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-8">{t("Sin ventas registradas")}</p>
            ) : (
              <div className="space-y-3 max-h-[500px] overflow-y-auto pr-1">
                {diasNegocio.map((d) => (
                  <div key={d.fecha} className="rounded-xl border border-surface-700 bg-surface-800/30 overflow-hidden">
                    <button
                      type="button"
                      onClick={() => setDiaExpandido((prev) => (prev === d.fecha ? null : d.fecha))}
                      className="w-full flex items-center justify-between p-4 hover:bg-surface-800/50 transition-colors text-left"
                    >
                      <div className="flex items-center gap-3">
                        <span className="text-primary-500 font-bold">{d.fecha}</span>
                        <span className="text-surface-500 text-xs">{t("{n} venta(s)", { n: d.cantidad })}</span>
                      </div>
                      <div className="flex items-center gap-2">
                        <Button
                          variant="ghost" size="sm" icon={Printer}
                          onClick={(e) => { e.stopPropagation(); setShowDayPrint(d); }}
                          aria-label={t("Imprimir día")}
                        >
                          {t("Imprimir")}
                        </Button>
                        <Button
                          variant="ghost" size="sm" icon={Download}
                          onClick={(e) => { e.stopPropagation(); setShowDayPrint(d); }}
                          aria-label={t("Exportar día PDF")}
                        >
                          PDF
                        </Button>
                        <span className="text-primary-500 font-bold font-mono">${fmt2(d.total)}</span>
                        <ChevronDown size={16} className={`text-surface-500 transition-transform ${diaExpandido === d.fecha ? "rotate-180" : ""}`} />
                      </div>
                    </button>

                    {diaExpandido === d.fecha && (
                      <div className="border-t border-surface-700 p-4 space-y-3">
                        {d.ventas.map((v) => (
                          <div key={v.id} className="bg-surface-900/50 rounded-xl p-4 border border-surface-700/50">
                            <div className="flex items-start justify-between gap-2 mb-2">
                              <div>
                                <p className="font-semibold text-surface-50 flex items-center gap-2 flex-wrap">
                                  {t("Venta #{id}", { id: v.id })} • ${fmt2(v.total)}
                                  <Badge variant={(v.modo_pago || "efectivo") === "efectivo" ? "success" : (v.modo_pago === "transferencia" ? "info" : "warning")} size="sm">
                                    {(v.modo_pago || "efectivo") === "efectivo" ? t("Efectivo") : (v.modo_pago === "transferencia" ? t("Transferencia") : t("Mixto"))}
                                  </Badge>
                                </p>
                                <p className="text-xs text-surface-500">{v.created_at} {v.dependiente && `• ${v.dependiente}`} {v.notas && `• ${v.notas}`}</p>
                                {(v.modo_pago && v.modo_pago !== "efectivo") && (
                                  <p className="text-xs text-surface-400 font-mono mt-0.5">
                                    {t("Transf: {tr} + Efec: {ef}", { tr: fmt2(v.monto_transferencia || 0), ef: fmt2(v.monto_efectivo || 0) })}
                                  </p>
                                )}
                              </div>
                              <div className="flex items-center gap-1 shrink-0">
                                <Button variant="ghost" size="sm" icon={Printer} onClick={() => setShowSalePrint(v)} aria-label={t("Imprimir venta")}>
                                  {t("Imprimir")}
                                </Button>
                                <Button variant="ghost" size="sm" icon={Download} onClick={() => handleExportVenta("pdf", v)} aria-label={t("Exportar venta PDF")} isLoading={exportandoVenta === "pdf"} disabled={exportandoVenta !== null}>
                                  PDF
                                </Button>
                                <Button variant="ghost" size="sm" icon={FileSpreadsheet} onClick={() => handleExportVenta("excel", v)} aria-label={t("Exportar venta Excel")} isLoading={exportandoVenta === "excel"} disabled={exportandoVenta !== null}>
                                  Excel
                                </Button>
                                <Button variant="ghost" size="sm" icon={Pencil} onClick={() => abrirEditarVenta(v)} aria-label={t("Editar venta")} className="text-surface-400">
                                  {t("Editar")}
                                </Button>
                                <Button variant="ghost" size="sm" onClick={() => deshacerVenta(v.id)} className="text-danger-500" icon={Trash2}>{t("Deshacer")}</Button>
                              </div>
                            </div>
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
                                      <Td className="text-right font-mono">${Number(item.precio_unitario).toFixed(2)}</Td>
                                      <Td className="text-right font-mono">${Number(item.precio_costo).toFixed(2)}</Td>
                                      <Td className="text-right font-mono text-success-500 font-semibold">${Number(item.ganancia || 0).toFixed(2)}</Td>
                                      <Td className="text-right font-mono text-primary-500">${Number(item.subtotal).toFixed(2)}</Td>
                                    </TableRow>
                                  ))}
                                </TableBody>
                              </Table>
                            </div>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                ))}
              </div>
            )}
          </SectionCard>
        </div>
      )}

      {/* Tab: Gastos */}
      {activeTab === "gastos" && (
        <div className="space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <Input type="month" value={filtroMes} onChange={(e) => setFiltroMes(e.target.value)} className="w-auto" />
              <Button variant="ghost" size="sm" icon={RefreshCw} onClick={cargarGastos} disabled={loadingGastos}>{t("Actualizar")}</Button>
            </div>
            <div className="flex items-center gap-3">
              <span className="text-sm text-surface-400">{t("Total: ${monto}", { monto: fmt2(totalGastosMes) })}</span>
              <Button icon={Plus} onClick={() => { setGastoForm({ categoria: "", descripcion: "", monto: "", fecha: "" }); setShowGastoModal(true); }}>{t("Registrar Gasto")}</Button>
            </div>
          </div>

          {loadingGastos ? (
            <div className="space-y-2">{[1,2,3].map(i => <div key={i} className="h-16 animate-pulse bg-surface-800/50 rounded-xl border border-surface-700" />)}</div>
          ) : gastos.length === 0 ? (
            <div className="rounded-2xl border border-surface-700 p-8 text-center text-surface-500 bg-surface-800/50">
              <DollarSign className="w-12 h-12 mx-auto mb-3 opacity-50" />
              <p>{t("Sin gastos registrados")}</p>
              <p className="text-sm mt-1">{t("Registra gastos como alquiler, luz, salario, etc.")}</p>
            </div>
          ) : (
            <div className="space-y-2">
              {gastos.map((g) => (
                <div key={g.id} className="rounded-xl border border-surface-700 bg-surface-800/50 p-4 flex items-center justify-between">
                  <div>
                    <p className="font-medium text-surface-50">{g.categoria} • <span className="text-primary-500 font-mono">${fmt2(g.monto)}</span></p>
                    <p className="text-xs text-surface-500">{g.fecha} {g.descripcion && `• ${g.descripcion}`}</p>
                  </div>
                  <Button variant="ghost" size="icon" onClick={() => eliminarGasto(g.id)} aria-label={t("Eliminar")} className="text-danger-500"><Trash2 size={14} /></Button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Tab: Mermas */}
      {activeTab === "mermas" && (
        <div className="space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
            <div className="flex items-center gap-3">
              <Input type="month" value={filtroMes} onChange={(e) => setFiltroMes(e.target.value)} className="w-auto" />
              <Button variant="ghost" size="sm" icon={RefreshCw} onClick={cargarMermasNegocio} disabled={loadingMermas}>{t("Actualizar")}</Button>
            </div>
            <div className="flex items-center gap-3">
              <span className="text-sm text-surface-400">{t("Total: ${monto}", { monto: fmt2(totalMermasMes) })}</span>
              <Button icon={Plus} variant="danger" onClick={abrirMermaModal}>{t("Registrar Merma")}</Button>
            </div>
          </div>
          <p className="text-xs text-surface-500">{t("Cada merma descuenta stock y se registra como gasto del negocio.")}</p>

          {loadingMermas ? (
            <div className="space-y-2">{[1,2,3].map(i => <div key={i} className="h-16 animate-pulse bg-surface-800/50 rounded-xl border border-surface-700" />)}</div>
          ) : mermasNegocio.length === 0 ? (
            <div className="rounded-2xl border border-surface-700 p-8 text-center text-surface-500 bg-surface-800/50">
              <Trash2 className="w-12 h-12 mx-auto mb-3 opacity-50" />
              <p>{t("Sin mermas registradas")}</p>
              <p className="text-sm mt-1">{t("Registra productos dañados, vencidos o perdidos.")}</p>
            </div>
          ) : (
            <div className="space-y-2">
              {mermasNegocio.map((m) => (
                <div key={m.id} className="rounded-xl border border-surface-700 bg-surface-800/50 p-4 flex items-center justify-between">
                  <div>
                    <p className="font-medium text-surface-50">{m.nombre} <span className="text-surface-400 font-normal">x{fmt2(m.cantidad)} {m.unidad_medida}</span> • <span className="text-danger-500 font-mono">${fmt2(m.monto)}</span></p>
                    <p className="text-xs text-surface-500">{m.created_at.split(" ")[0]} {m.destino && `• ${m.destino}`}</p>
                  </div>
                  <Button variant="ghost" size="icon" onClick={() => eliminarMerma(m.id)} aria-label={t("Eliminar")} className="text-danger-500"><Trash2 size={14} /></Button>
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Tab: Resumen */}
      {activeTab === "resumen" && kpi && (
        <div className="space-y-6">
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
            <KpiCard icon={DollarSign} label={t("Ventas Hoy")} value={kpi.ventas_hoy} variant="success" format="currency" />
            <KpiCard icon={TrendingUp} label={t("Ganancia Hoy")} value={kpi.ganancia_hoy} variant="success" format="currency" />
            <KpiCard icon={Wallet} label={t("Gastos Mes")} value={kpi.gastos_mes} variant="warning" format="currency" />
            <KpiCard icon={Wallet} label={t("Ganancia Neta Mes")} value={kpi.ganancia_neta_mes} variant={kpi.ganancia_neta_mes >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Package} label={t("Valor Inv. Costo")} value={kpi.valor_inventario_costo ?? 0} variant="info" format="currency" />
            <KpiCard icon={Package} label={t("Valor Inv. Venta")} value={kpi.valor_inventario_venta ?? kpi.valor_inventario} variant="info" format="currency" />
            <KpiCard icon={TrendingUp} label={t("Ganancia Bruta Potencial")} value={kpi.ganancia_bruta_potencial ?? 0} variant={(kpi.ganancia_bruta_potencial ?? 0) >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Wallet} label={t("Ganancia Neta Potencial")} value={kpi.ganancia_neta_potencial_mes ?? 0} variant={(kpi.ganancia_neta_potencial_mes ?? 0) >= 0 ? "success" : "danger"} format="currency" />
            <KpiCard icon={Package} label={t("Productos")} value={kpi.num_productos ?? 0} variant="info" format="number" />
            <KpiCard icon={AlertTriangle} label={t("Bajo Stock")} value={kpi.productos_bajo_stock} variant="danger" format="number" />
          </div>

          <SectionCard title={t("Resumen del Negocio")} icon={BarChart3}>
            <div className="space-y-2 text-sm">
              <div className="flex justify-between"><span className="text-surface-400">{t("Ventas hoy")}</span><span className="font-mono text-surface-50">${fmt2(kpi.ventas_hoy)}</span></div>
              <div className="flex justify-between"><span className="text-surface-400">{t("Ganancia hoy")}</span><span className="font-mono text-success-500">${fmt2(kpi.ganancia_hoy)}</span></div>
              <div className="flex justify-between"><span className="text-surface-400">{t("Gastos mes")}</span><span className="font-mono text-warning-500">${fmt2(kpi.gastos_mes)}</span></div>
              <div className="flex justify-between border-t border-surface-700 pt-2 font-semibold"><span className="text-surface-200">{t("Ganancia Neta Mes")}</span><span className={`font-mono ${kpi.ganancia_neta_mes >= 0 ? "text-success-500" : "text-danger-500"}`}>${fmt2(kpi.ganancia_neta_mes)}</span></div>
              <div className="flex justify-between border-t border-surface-700 pt-2"><span className="text-surface-400">{t("Valor Inv. Costo")}</span><span className="font-mono text-surface-50">${fmt2(kpi.valor_inventario_costo ?? 0)}</span></div>
              <div className="flex justify-between"><span className="text-surface-400">{t("Valor Inv. Venta")}</span><span className="font-mono text-surface-50">${fmt2(kpi.valor_inventario_venta ?? kpi.valor_inventario)}</span></div>
              <div className="flex justify-between"><span className="text-surface-400">{t("Ganancia Bruta Potencial")}</span><span className="font-mono text-success-500">${fmt2(kpi.ganancia_bruta_potencial ?? 0)}</span></div>
              <div className="flex justify-between font-semibold"><span className="text-surface-200">{t("Ganancia Neta Potencial")}</span><span className={`font-mono ${(kpi.ganancia_neta_potencial_mes ?? 0) >= 0 ? "text-success-500" : "text-danger-500"}`}>${fmt2(kpi.ganancia_neta_potencial_mes ?? 0)}</span></div>
              <div className="flex justify-between"><span className="text-surface-400">{t("Productos bajo stock")}</span><span className="font-mono text-danger-500">{kpi.productos_bajo_stock}</span></div>
            </div>
          </SectionCard>

          {/* Efectivo vs transferencia del período elegido */}
          <SectionCard title={t("Efectivo y Transferencia")} icon={Wallet}>
            <div className="flex flex-wrap items-center gap-3 mb-4">
              <div className="flex rounded-xl border border-surface-600 overflow-hidden">
                <button
                  type="button"
                  onClick={() => setPeriodoResumen("dia")}
                  className={`px-3 py-1.5 text-xs font-medium transition-colors ${periodoResumen === "dia" ? "bg-primary-500/20 text-primary-300" : "text-surface-400 hover:text-surface-200"}`}
                >
                  {t("Día")}
                </button>
                <button
                  type="button"
                  onClick={() => setPeriodoResumen("mes")}
                  className={`px-3 py-1.5 text-xs font-medium transition-colors ${periodoResumen === "mes" ? "bg-primary-500/20 text-primary-300" : "text-surface-400 hover:text-surface-200"}`}
                >
                  {t("Mes")}
                </button>
              </div>
              {periodoResumen === "dia" ? (
                <Input type="date" value={fechaResumen} onChange={(e) => setFechaResumen(e.target.value)} className="w-auto" />
              ) : (
                <Input type="month" value={filtroMes} onChange={(e) => setFiltroMes(e.target.value)} className="w-auto" />
              )}
              <span className="text-xs text-surface-500">{t("Rige pagos y desglose de gastos")}</span>
            </div>
            {resumenPagosResumen ? (
              <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-4">
                  <p className="text-xs text-surface-500">{t("Recaudado")}</p>
                  <p className="font-mono font-bold text-xl text-surface-50">${fmt2(resumenPagosResumen.total_recaudado)}</p>
                  <p className="text-xs text-surface-500 mt-1">{t("{n} ventas", { n: resumenPagosResumen.total_ventas })}</p>
                </div>
                <div className="rounded-xl border border-success-500/30 bg-success-500/5 p-4">
                  <p className="text-xs text-surface-500 flex items-center gap-1"><Banknote size={12} /> {t("Efectivo")}</p>
                  <p className="font-mono font-bold text-xl text-success-500">${fmt2(resumenPagosResumen.total_efectivo)}</p>
                  <p className="text-xs text-surface-500 mt-1">{t("{n} ventas", { n: resumenPagosResumen.ventas_efectivo + resumenPagosResumen.ventas_mixto })}</p>
                </div>
                <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-4">
                  <p className="text-xs text-surface-500 flex items-center gap-1"><Smartphone size={12} /> {t("Transferencia")}</p>
                  <p className="font-mono font-bold text-xl text-primary-400">${fmt2(resumenPagosResumen.total_transferencia)}</p>
                  <p className="text-xs text-surface-500 mt-1">{t("{n} ventas", { n: resumenPagosResumen.ventas_transferencia + resumenPagosResumen.ventas_mixto })}</p>
                </div>
              </div>
            ) : (
              <p className="text-center text-surface-500 text-sm py-6">{t("Sin datos para mostrar")}</p>
            )}
          </SectionCard>

          <NegocioCharts
            monthlyEvolution={evolucionNegocio}
            expensesByCategory={gastosCategoriaNegocio}
            totales={totalesGastosNegocio}
          />

          <NegocioTopProductos items={topProductos} />
        </div>
      )}

      {/* Tab: Configuración */}
      {activeTab === "config" && (
        <div className="space-y-4 max-w-xl">
          <SectionCard title={t("Configuración del Negocio")} icon={Settings}>
            <div className="space-y-4">
              <div>
                <Input
                  label={t("Límite de transferencia por venta")}
                  type="number" step="0.01" min="0"
                  value={limiteDraft}
                  onChange={(e) => setLimiteDraft(e.target.value)}
                  placeholder="0.00"
                  inputMode="decimal"
                />
                <p className="text-xs text-surface-500 mt-1">
                  {t("Tope máximo por transferencia en pagos mixtos. 0 = sin límite.")}
                </p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-800/50 px-3 py-2 text-sm text-surface-400">
                {t("Límite actual: {limite}", { limite: limiteTransferencia > 0 ? `$${fmt2(limiteTransferencia)}` : t("sin límite") })}
              </div>
              <div className="flex justify-end">
                <Button onClick={guardarLimite} disabled={savingLimite} isLoading={savingLimite}>{t("Guardar")}</Button>
              </div>
            </div>
          </SectionCard>
        </div>
      )}

      {/* Modal Reabastecer */}
      <Modal isOpen={showReabastecer} onClose={() => setShowReabastecer(false)} title={t("Reabastecer Negocio")} size="lg">
        <div className="space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium text-surface-300 mb-1">{t("Origen")}</label>
              <Select
                value={origenReab}
                onChange={(e) => { setReabastecerForm({ ...reabastecerForm, origen: e.target.value, product_id: "" }); setReabastecerSearch(""); }}
                options={[
                  { value: "general", label: `${t("Inventario general")}` },
                  { value: "tienda", label: `${t("Tienda principal")}` },
                  { value: "almacen", label: `${t("Almacén")}` },
                  { value: "mixto", label: `${t("Mixto")}` },
                ]}
                className="w-full"
              />
            </div>
            {origenReab === "almacen" && (
              <div>
                <label className="block text-xs font-medium text-surface-300 mb-1">{t("Almacén")}</label>
                {(almacenesReab || []).length === 0 ? (
                  <p className="text-sm text-warning-500 rounded-xl border border-warning-500/30 bg-warning-500/5 p-3">
                    {t("Aún no hay almacenes. Créalos en la sección Almacenes para surtir este negocio.")}
                  </p>
                ) : (
                  <Select
                    value={almacenReabId}
                    onChange={(e) => { setAlmacenReabId(e.target.value); setReabastecerForm((f) => ({ ...f, product_id: "" })); setReabastecerSearch(""); }}
                    options={(almacenesReab || []).map((a) => ({ value: String(a.id), label: a.nombre }))}
                    placeholder={t("Seleccionar almacén...")}
                    className="w-full"
                  />
                )}
              </div>
            )}
          </div>
          <div>
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Producto")}</label>
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 mb-2">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                type="text"
                value={reabastecerSearch}
                onChange={(e) => setReabastecerSearch(e.target.value)}
                placeholder={t("Buscar producto por nombre...")}
                autoComplete="off"
                spellCheck={false}
                aria-label={t("Buscar producto por nombre...")}
                className="flex-1 min-w-0 bg-transparent border-none outline-none text-surface-50 caret-primary-400 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
              {reabastecerSearch && (
                <button
                  type="button"
                  onClick={() => setReabastecerSearch("")}
                  className="text-surface-500 hover:text-surface-200 p-1 rounded-md transition-colors shrink-0"
                  aria-label={t("Limpiar búsqueda")}
                  title={t("Limpiar búsqueda")}
                >
                  <X size={14} />
                </button>
              )}
            </div>
            {listaReabastecer.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-4 rounded-xl border border-surface-700 bg-surface-800/50">
                {origenReab === "tienda" ? t("No hay productos disponibles en tienda") : origenReab === "almacen" ? t("No hay productos en este almacén (elige otro almacén)") : origenReab === "mixto" ? t("No hay productos disponibles en general ni tienda") : t("No hay productos disponibles en inventario general")}
              </p>
            ) : (
              <>
                {reabastecerSearch && (
                  <p className="text-xs text-surface-500 mb-1">{t("Mostrando {visibles} de {total} productos", { visibles: productosFiltradosReabastecer.length, total: listaReabastecer.length })}</p>
                )}
                <div className="max-h-60 overflow-y-auto rounded-xl border border-surface-700 bg-surface-800/50">
                  {productosFiltradosReabastecer.length === 0 ? (
                    <div className="text-center py-6 px-4">
                      <p className="text-surface-500 text-sm">{t("Sin resultados")}</p>
                      {reabastecerSearch && (
                        <Button
                          variant="ghost" size="sm" className="mt-2"
                          onClick={() => setReabastecerSearch("")}
                        >
                          {t("Limpiar búsqueda")}
                        </Button>
                      )}
                    </div>
                  ) : (
                    productosFiltradosReabastecer.map((p) => {
                      const selected = String(p.product_id) === String(reabastecerForm.product_id);
                      return (
                        <button
                          key={p.product_id}
                          type="button"
                          onClick={() => setReabastecerForm({ ...reabastecerForm, product_id: String(p.product_id) })}
                          className={`w-full text-left px-3 py-2 text-sm transition-colors flex items-center justify-between gap-2 ${selected ? "bg-primary-500/20 text-primary-300" : "text-surface-200 hover:bg-surface-700/50"}`}
                        >
                          <span className="truncate">{p.nombre}</span>
                          <span className="flex items-center gap-2 shrink-0 text-xs">
                            {origenReab === "mixto" ? (
                              <span className="text-surface-500">{p.unidad}</span>
                            ) : (
                              <>
                                <span className="text-surface-500">{t("Stock")}: <span className="font-mono text-surface-200">{fmt2(p.stock)} {p.unidad}</span></span>
                                <span className="text-surface-500">{t("Costo")}: <span className="font-mono text-surface-200">${fmt2(p.costo)}</span></span>
                                {origenReab === "tienda" && (
                                  <span className="text-surface-500">{t("P. Venta")}: <span className="font-mono text-primary-400">${fmt2(p.venta ?? 0)}</span></span>
                                )}
                              </>
                            )}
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
          {origenReab === "mixto" && prodReabSeleccionado && (
            <div className="rounded-xl border border-surface-700 bg-surface-800/50 px-3 py-2 text-xs text-surface-400 flex items-center gap-4">
              <span>{t("Disponible en Almacén")}: <span className="font-mono text-surface-100">{fmt2(prodReabSeleccionado.stockGeneral ?? 0)} {prodReabSeleccionado.unidad}</span></span>
              <span>{t("Disponible en Tienda")}: <span className="font-mono text-surface-100">{fmt2(prodReabSeleccionado.stockTienda ?? 0)} {prodReabSeleccionado.unidad}</span></span>
            </div>
          )}
          <div className="grid grid-cols-2 gap-3">
            <Input label={t("Cantidad")} type="number" step="0.01" min="0.01" value={reabastecerForm.cantidad} onChange={(e) => setReabastecerForm({ ...reabastecerForm, cantidad: e.target.value })} placeholder="0" />
            <Input label={t("Precio Venta")} type="number" step="0.01" min="0.01" value={reabastecerForm.precio_venta} onChange={(e) => setReabastecerForm({ ...reabastecerForm, precio_venta: e.target.value })} placeholder="0.00" />
          </div>
          {reabastecerForm.origen === "mixto" && (
            <div className="grid grid-cols-2 gap-3 rounded-xl border border-surface-700 bg-surface-800/50 p-3">
              <Input label={t("Cantidad desde Tienda")} type="number" step="0.01" min="0.01" value={reabastecerForm.cantidadTienda} onChange={(e) => setReabastecerForm({ ...reabastecerForm, cantidadTienda: e.target.value })} placeholder="0.00" />
              <div className="flex flex-col justify-end pb-2.5">
                <span className="text-xs font-medium text-surface-400">{t("Resto desde Almacén")}</span>
                <span className="font-mono text-sm text-surface-100">
                  {(() => {
                    const total = a2(parseNum(reabastecerForm.cantidad));
                    const ct = a2(parseNum(reabastecerForm.cantidadTienda));
                    return (total > 0 && ct >= 0 && ct <= total) ? fmt2(a2(total - ct)) : "—";
                  })()}
                </span>
              </div>
            </div>
          )}
          <Input label={t("Stock Mínimo (opcional)")} type="number" step="0.01" min="0" value={reabastecerForm.stock_minimo} onChange={(e) => setReabastecerForm({ ...reabastecerForm, stock_minimo: e.target.value })} placeholder={t("0 = sin alerta")} />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowReabastecer(false)}>{t("Cancelar")}</Button>
          <Button
            onClick={handleReabastecer}
            disabled={!reabastecerForm.product_id || !reabastecerForm.cantidad || !reabastecerForm.precio_venta || (origenReab === "almacen" && !almacenReabId)}
          >
            {t("Transferir")}
          </Button>
        </div>
      </Modal>

      {/* Modal Gasto */}
      <Modal isOpen={showGastoModal} onClose={() => setShowGastoModal(false)} title={t("Registrar Gasto")} size="md">
        <div className="space-y-4">
          <Input label={t("Categoría")} value={gastoForm.categoria} onChange={(e) => setGastoForm({ ...gastoForm, categoria: e.target.value })} placeholder={t("Ej: Alquiler, Luz, Salario")} required />
          <Textarea label={t("Descripción")} value={gastoForm.descripcion} onChange={(e) => setGastoForm({ ...gastoForm, descripcion: e.target.value })} placeholder={t("Descripción opcional")} rows={2} />
          <Input label={t("Monto")} type="number" step="0.01" min="0.01" value={gastoForm.monto} onChange={(e) => setGastoForm({ ...gastoForm, monto: e.target.value })} placeholder="0.00" required />
          <Input label={t("Fecha")} type="date" value={gastoForm.fecha} onChange={(e) => setGastoForm({ ...gastoForm, fecha: e.target.value })} />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowGastoModal(false)}>{t("Cancelar")}</Button>
          <Button onClick={handleRegistrarGasto}>{t("Guardar")}</Button>
        </div>
      </Modal>

      {/* Modal Merma del negocio */}
      <Modal isOpen={showMermaModal} onClose={() => setShowMermaModal(false)} title={t("Registrar Merma")} size="lg">
        <div className="space-y-4">
          <div>
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Producto")}</label>
            <div className="flex items-center gap-2 bg-surface-800 rounded-xl border border-surface-600 focus-within:border-primary-500 transition-colors px-3 mb-2">
              <Search size={16} className="text-surface-500 flex-shrink-0" />
              <input
                type="text"
                value={mermaSearch}
                onChange={(e) => setMermaSearch(e.target.value)}
                placeholder={t("Buscar producto por nombre...")}
                autoComplete="off"
                spellCheck={false}
                aria-label={t("Buscar producto por nombre...")}
                className="flex-1 min-w-0 bg-transparent border-none outline-none text-surface-50 caret-primary-400 text-sm py-2.5 placeholder:text-surface-500 w-full"
              />
              {mermaSearch && (
                <button
                  type="button"
                  onClick={() => setMermaSearch("")}
                  className="text-surface-500 hover:text-surface-200 p-1 rounded-md transition-colors shrink-0"
                  aria-label={t("Limpiar búsqueda")}
                  title={t("Limpiar búsqueda")}
                >
                  <X size={14} />
                </button>
              )}
            </div>
            {inventario.length === 0 ? (
              <p className="text-center text-surface-500 text-sm py-4 rounded-xl border border-surface-700 bg-surface-800/50">{t("Sin productos en este negocio")}</p>
            ) : (
              <div className="max-h-60 overflow-y-auto rounded-xl border border-surface-700 bg-surface-800/50">
                {mermaProductosFiltrados.length === 0 ? (
                  <p className="text-center text-surface-500 text-sm py-4">{t("Sin resultados")}</p>
                ) : (
                  mermaProductosFiltrados.map((p) => {
                    const selected = String(p.product_id) === String(mermaForm.product_id);
                    return (
                      <button
                        key={p.product_id}
                        type="button"
                        onClick={() => setMermaForm({ ...mermaForm, product_id: String(p.product_id) })}
                        className={`w-full text-left px-3 py-2 text-sm transition-colors flex items-center justify-between gap-2 ${selected ? "bg-primary-500/20 text-primary-300" : "text-surface-200 hover:bg-surface-700/50"}`}
                      >
                        <span className="truncate">{p.nombre}</span>
                        <span className="flex items-center gap-2 shrink-0 text-xs">
                          <span className="text-surface-500">{t("Stock")}: <span className="font-mono text-surface-200">{fmt2(p.cantidad)} {p.unidad_medida}</span></span>
                          <span className="text-surface-500">{t("Costo")}: <span className="font-mono text-surface-200">${fmt2(p.precio_costo)}</span></span>
                        </span>
                        {selected && <Check size={14} className="text-primary-400 shrink-0" />}
                      </button>
                    );
                  })
                )}
              </div>
            )}
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Input label={t("Cantidad")} type="number" step="0.01" min="0.01" value={mermaForm.cantidad} onChange={(e) => setMermaForm({ ...mermaForm, cantidad: e.target.value })} placeholder="0" />
            <Input label={t("Destino (opcional)")} value={mermaForm.destino} onChange={(e) => setMermaForm({ ...mermaForm, destino: e.target.value })} placeholder={t("Ej: vencido, roto, pérdida")} />
          </div>
          <p className="text-xs text-surface-500">{t("Cada merma descuenta stock y se registra como gasto del negocio.")}</p>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowMermaModal(false)}>{t("Cancelar")}</Button>
          <Button variant="danger" onClick={handleRegistrarMerma}>{t("Registrar Merma")}</Button>
        </div>
      </Modal>

      {/* Modal: editar venta (dependiente y notas, sin tocar stock) */}
      <Modal isOpen={!!editingVenta} onClose={() => setEditingVenta(null)} title={t("Editar venta #{id}", { id: editingVenta?.id || "" })} size="md">
        <div className="space-y-4">
          <Input
            label={t("Dependiente")}
            value={editDependiente}
            onChange={(e) => setEditDependiente(e.target.value)}
            placeholder={t("Nombre dependiente (opcional)")}
          />
          <Input
            label={t("Notas")}
            value={editNotas}
            onChange={(e) => setEditNotas(e.target.value)}
            placeholder={t("Ej: ventas del martes")}
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setEditingVenta(null)}>{t("Cancelar")}</Button>
          <Button onClick={handleEditarVenta}>{t("Guardar Cambios")}</Button>
        </div>
      </Modal>

      {/* Modal: vista previa e impresión del resumen del período */}
      <Modal
        isOpen={showPrintPreview}
        onClose={() => setShowPrintPreview(false)}
        title={t("Ventas de {negocio}", { negocio: negocio?.nombre || "" })}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-xl font-bold text-surface-50">{negocio?.nombre}</h2>
            <p className="text-surface-400 text-sm">{rangoVentas.desde} — {rangoVentas.hasta}</p>
          </div>
          {diasNegocio.map((d) => (
            <div key={d.fecha} className="mb-6">
              <div className="flex items-center justify-between mb-3 pb-2 border-b border-surface-700">
                <div className="flex items-center gap-3">
                  <span className="text-primary-500 font-bold">{d.fecha}</span>
                  <span className="text-surface-500 text-sm">{t("{n} venta(s)", { n: d.cantidad })}</span>
                </div>
                <span className="text-primary-500 font-bold font-mono">${fmt2(d.total)}</span>
              </div>
              {d.ventas.map((v) => (
                <div key={v.id} className="mb-4 p-4 border border-surface-700/50 rounded-xl">
                  <div className="flex items-center justify-between mb-2">
                    <span className="text-primary-500 font-semibold">{t("Venta #{id}", { id: v.id })}{v.dependiente ? ` — ${v.dependiente}` : ""}</span>
                    <span className="text-primary-500 font-bold font-mono">${fmt2(v.total)}</span>
                  </div>
                  <table className="w-full text-sm">
                    <thead>
                      <tr className="border-b border-surface-700">
                        <th className="text-left py-1 text-surface-400 font-medium">{t("Producto")}</th>
                        <th className="text-right py-1 text-surface-400 font-medium">{t("Cant")}</th>
                        <th className="text-right py-1 text-surface-400 font-medium">{t("P/Vta")}</th>
                        <th className="text-right py-1 text-surface-400 font-medium">{t("Subtotal")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {(v.items || []).map((item) => (
                        <tr key={item.id} className="border-b border-surface-700/50">
                          <td className="py-1 text-surface-50">{item.nombre}</td>
                          <td className="py-1 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                          <td className="py-1 text-right text-surface-300 font-mono">${Number(item.precio_unitario).toFixed(2)}</td>
                          <td className="py-1 text-right text-primary-500 font-mono">${Number(item.subtotal).toFixed(2)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ))}
            </div>
          ))}
          <div className="border-t-2 border-surface-700 pt-3 text-right">
            <span className="text-surface-50 font-bold text-lg">
              {t("Total General")}: ${fmt2(diasNegocio.reduce((s, d) => s + d.total, 0))}
            </span>
          </div>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPrintPreview(false)}>{t("Cerrar")}</Button>
          <Button variant="secondary" icon={Download} onClick={() => handleExportResumen("pdf")} isLoading={exportandoResumen === "pdf"} disabled={exportandoResumen !== null}>
            {exportandoResumen === "pdf" ? t("Generando...") : t("Exportar PDF")}
          </Button>
          <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportResumen("excel")} isLoading={exportandoResumen === "excel"} disabled={exportandoResumen !== null}>
            {exportandoResumen === "excel" ? t("Generando...") : t("Exportar Excel")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      {/* Modal: imprimir una venta */}
      <Modal
        isOpen={!!showSalePrint}
        onClose={() => setShowSalePrint(null)}
        title={t("Venta #{id}", { id: showSalePrint?.id || "" })}
        size="md"
      >
        {showSalePrint && (
          <div className="print-area-factura">
            <div className="text-center mb-6">
              <h2 className="text-xl font-bold text-surface-50">{negocio?.nombre}</h2>
              <p className="text-surface-400 text-sm">{showSalePrint.created_at}</p>
              <p className="text-primary-500 font-bold mt-1">{t("Venta #{id}", { id: showSalePrint.id })}</p>
              {showSalePrint.dependiente && (
                <p className="text-surface-500 text-xs">{t("Dependiente: {nombre}", { nombre: showSalePrint.dependiente })}</p>
              )}
              {(showSalePrint.modo_pago && showSalePrint.modo_pago !== "efectivo") && (
                <p className="text-surface-400 text-xs mt-1">
                  {(showSalePrint.modo_pago === "transferencia" ? t("Transferencia") : t("Mixto"))}
                  {showSalePrint.modo_pago === "mixto" && ` — ${t("Transf: {tr} + Efec: {ef}", { tr: fmt2(showSalePrint.monto_transferencia || 0), ef: fmt2(showSalePrint.monto_efectivo || 0) })}`}
                </p>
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
                    <td className="py-2 text-right text-surface-300 font-mono">${Number(item.precio_unitario).toFixed(2)}</td>
                    <td className="py-2 text-right text-primary-500 font-mono">${Number(item.subtotal).toFixed(2)}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Total")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${Number(showSalePrint.total).toFixed(2)}</td>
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
          <Button variant="primary" icon={Printer} onClick={handlePrintTicket} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      {/* Modal: imprimir las ventas de un día */}
      <Modal
        isOpen={!!showDayPrint}
        onClose={() => setShowDayPrint(null)}
        title={t("Ventas del {fecha}", { fecha: showDayPrint?.fecha || "" })}
        size="lg"
      >
        {showDayPrint && (
          <div className="print-area-factura">
            <div className="text-center mb-6">
              <h2 className="text-xl font-bold text-surface-50">{negocio?.nombre}</h2>
              <p className="text-surface-400 text-sm">{t("Resumen de ventas — {fecha}", { fecha: showDayPrint.fecha })}</p>
              <p className="text-surface-500 text-xs mt-1">{t("{n} venta(s)", { n: showDayPrint.cantidad })}</p>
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
                {(showDayPrint.ventas || []).map((v) =>
                  (v.items || []).map((item) => (
                    <tr key={`${v.id}-${item.id}`} className="border-b border-surface-700/50">
                      <td className="py-2 text-surface-50">{item.nombre}</td>
                      <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                      <td className="py-2 text-right text-surface-300 font-mono">${Number(item.precio_unitario).toFixed(2)}</td>
                      <td className="py-2 text-right text-primary-500 font-mono">${Number(item.subtotal).toFixed(2)}</td>
                    </tr>
                  ))
                )}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Total")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${fmt2(showDayPrint.total)}</td>
                </tr>
              </tfoot>
            </table>
            <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700 no-print">
              <Button variant="secondary" onClick={() => setShowDayPrint(null)}>{t("Cerrar")}</Button>
              <Button variant="secondary" icon={Download} onClick={() => handleExportDia("pdf", showDayPrint)} isLoading={exportandoDia === "pdf"} disabled={exportandoDia !== null}>
                {exportandoDia === "pdf" ? t("Generando...") : t("Exportar PDF")}
              </Button>
              <Button variant="secondary" icon={FileSpreadsheet} onClick={() => handleExportDia("excel", showDayPrint)} isLoading={exportandoDia === "excel"} disabled={exportandoDia !== null}>
                {exportandoDia === "excel" ? t("Generando...") : t("Exportar Excel")}
              </Button>
              <Button variant="primary" icon={Printer} onClick={handlePrintTicket} isLoading={printing}>
                {printing ? t("Preparando...") : t("Imprimir")}
              </Button>
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
}
