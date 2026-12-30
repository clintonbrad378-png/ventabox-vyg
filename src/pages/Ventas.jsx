import { useState, useEffect, useCallback, useRef, useMemo } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ShoppingCart, Search, Minus, Plus, X, User, RefreshCw, CreditCard, Printer, Lock, Unlock, Check, Banknote, Smartphone, CreditCard as CreditCardIcon, ExternalLink, AlertCircle, AlertTriangle, Gift, UserPlus } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useKeyboardShortcuts } from "../hooks/useKeyboardShortcuts";
import { useLang } from "../i18n";
import { Button, Input, Select, SectionCard, Badge, Modal, ConfirmDialog, PageHeader, EmptyState } from "../components/ui";
import { parseNum, redondear, a2, fmt2 } from "../utils/numbers";
import { imprimirTicketSistema } from "../utils/ticketPrint";
import {
  METODOS_ELECTRONICOS,
  etiquetaMetodo,
  monedaBase,
  monedaDeMetodo,
  tasaDeMetodo,
  comisionPct,
} from "../utils/pagos";
import { useNavigate } from "react-router-dom";
import { useVygConfig } from "../features/vuelve-y-gana/VygConfigContext";
import VygCanjeModal from "../features/vuelve-y-gana/components/VygCanjeModal";
import {
  diasHastaVencimiento,
  estadoPuntosCliente,
  etiquetaDiasRestantes,
  estaVencido,
  formatearFechaVyg,
  formatearPuntos,
} from "../features/vuelve-y-gana/utils";

function calcularPago(total, limite, modo, metodo = "transferencia") {
  if (modo === "efectivo") {
    return { transferencia: 0, efectivo: total };
  }
  // MLC y Zelle se cobran completos en su moneda (sin límite en MN).
  if (metodo === "mlc" || metodo === "zelle") {
    return { transferencia: total, efectivo: 0 };
  }
  if (total <= limite) {
    return { transferencia: total, efectivo: 0 };
  }
  return { transferencia: limite, efectivo: total - limite };
}

function safeFileSrc(path) {
  if (!path) return '';
  try { return convertFileSrc(path); } catch { return ''; }
}

const STORAGE_KEY = "ventabox_dependiente_fijo";

// Al llegar una acción de WiFi (venta recibida en la computadora o catálogo
// sincronizado en el teléfono) el stock local cambia. Con esta función el
// carrito abierto se alinea con el inventario fresco: se actualiza stock y
// precio, se recorta la cantidad al nuevo stock disponible y se retira lo
// que ya no tiene existencias (por ejemplo, lo que vendió el dependiente
// desde su teléfono).
function alinearCarritoConInventario(prev, inventario) {
  let ajustes = 0;
  const siguiente = prev.map((p) => {
    const nuevo = inventario.find((i) => i.product_id === p.product_id);
    if (!nuevo) {
      ajustes += 1;
      return null;
    }
    const stock = nuevo.cantidad ?? 0;
    if (stock <= 0) {
      ajustes += 1;
      return null;
    }
    const cantidad = redondear(Math.min(p.cantidad ?? 1, stock));
    if (cantidad !== p.cantidad || stock !== p.stock) ajustes += 1;
    return { ...p, stock, cantidad, precio_unitario: nuevo.precio_venta ?? p.precio_unitario };
  }).filter(Boolean);
  return { siguiente, ajustes };
}

export default function Ventas() {
  const { success, error, info } = useToast();
  const { t } = useLang();
  const navigate = useNavigate();
  const { moduloActivo } = useVygConfig();
  const [inventario, setInventario] = useState([]);
  const [carrito, setCarrito] = useState([]);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [dependiente, setDependiente] = useState("");
  const [dependienteFijo, setDependienteFijo] = useState(false);
  const [loading, setLoading] = useState(true);
  const [processing, setProcessing] = useState(false);
  const [showFactura, setShowFactura] = useState(false);
  const [ultimaVenta, setUltimaVenta] = useState(null);
  const [ultimoCambio, setUltimoCambio] = useState(null);
  const [ultimoRecibido, setUltimoRecibido] = useState(null);
  const [printing, setPrinting] = useState(false);
  const [modoPago, setModoPago] = useState("efectivo");
  const [metodoPago, setMetodoPago] = useState("transferencia");
  const [referenciaPago, setReferenciaPago] = useState("");
  const [configPagos, setConfigPagos] = useState({});
  const [configMoneda, setConfigMoneda] = useState({ moneda_base: "CUP", tasa_usd: 0, tasa_mlc: 0, tasa_eur: 0 });
  const [cliente, setCliente] = useState("");
  const [clienteId, setClienteId] = useState(null);
  const [clientes, setClientes] = useState([]);
  const [tarjetaCodigo, setTarjetaCodigo] = useState("");
  const [transferenciaLimite, setTransferenciaLimite] = useState(1500);
  const [pagoRecibido, setPagoRecibido] = useState(false);
  const [efectivoRecibido, setEfectivoRecibido] = useState("");
  const [qrImagePath, setQrImagePath] = useState(null);
  const [showQrModal, setShowQrModal] = useState(false);
  const [showConfirmMixto, setShowConfirmMixto] = useState(false);
  const [businessName, setBusinessName] = useState("VentaBox Inventario");
  const [mostrarOpcionesPago, setMostrarOpcionesPago] = useState(false);
  const [mostrarNombreVendedor, setMostrarNombreVendedor] = useState(false);
  const carritoRef = useRef(carrito);
  useEffect(() => { carritoRef.current = carrito; }, [carrito]);
  const inventarioRef = useRef([]);
  const accionPendienteRef = useRef("normal");
  const busquedaRef = useRef(null);
  const processingRef = useRef(false);
  const [cantDraft, setCantDraft] = useState({});

  // Estado propio del módulo «Vuelve y gana» (independiente del cliente de fiado).
  const [vygTelefono, setVygTelefono] = useState("");
  const [vygCliente, setVygCliente] = useState(null);
  const [vygNombre, setVygNombre] = useState("");
  const [vygResultados, setVygResultados] = useState([]);
  const [vygBuscandoNombre, setVygBuscandoNombre] = useState(false);
  const [vygRegistrando, setVygRegistrando] = useState(false);
  const [vygNoEncontrado, setVygNoEncontrado] = useState(false);
  const [vygErrorCliente, setVygErrorCliente] = useState("");
  const [vygProductosSinPuntos, setVygProductosSinPuntos] = useState([]);
  const [vygCanjeAbierto, setVygCanjeAbierto] = useState(false);
  const [vygResultadoVenta, setVygResultadoVenta] = useState(null);

  const total = carrito.reduce((sum, p) => sum + a2((p.precio_unitario ?? 0) * (p.cantidad ?? 0)), 0);
  const pago = useMemo(() => calcularPago(total, transferenciaLimite, modoPago, metodoPago), [total, transferenciaLimite, modoPago, metodoPago]);
  const monedaBaseActual = monedaBase(configMoneda);
  const esPagoElectronico = modoPago === "mixto";
  const monedaPagoMetodo = monedaDeMetodo(metodoPago, monedaBaseActual);
  const tasaPago = esPagoElectronico ? tasaDeMetodo(metodoPago, configMoneda) : 1;
  const requiereTasa = esPagoElectronico && pago.transferencia > 0.005 && monedaPagoMetodo !== monedaBaseActual;
  const tasaFaltante = requiereTasa && !(tasaPago > 0);
  const montoMonedaExtranjera = esPagoElectronico && tasaPago > 0
    ? a2((pago.transferencia ?? 0) / tasaPago)
    : 0;
  const comisionPctActual = esPagoElectronico ? comisionPct(configPagos, metodoPago) : 0;
  const comisionEstimada = esPagoElectronico ? a2((pago.transferencia ?? 0) * comisionPctActual / 100) : 0;
  const referenciaRequerida = esPagoElectronico && pago.transferencia > 0.005 && metodoPago !== "transferencia";
  const referenciaFaltante = referenciaRequerida && !referenciaPago.trim();
  const clienteSeleccionado = clientes.find((c) => c.id === clienteId) || null;
  const limiteClienteExcedido = !!(
    clienteSeleccionado &&
    clienteSeleccionado.limite_credito > 0 &&
    (clienteSeleccionado.saldo_pendiente + total) > clienteSeleccionado.limite_credito + 0.01
  );
  const efectivoNum = efectivoRecibido.trim() === "" ? null : parseNum(efectivoRecibido);
  const cambio = efectivoNum === null ? null : redondear(efectivoNum - total);
  const cambioInsuficiente = cambio !== null && cambio < 0;
  const carritoCount = carrito.reduce((s, p) => s + (p.cantidad || 0), 0);

  const esVentaCredito = modoPago === "credito";
  const vygProductosSinPuntosSet = useMemo(
    () => new Set((vygProductosSinPuntos || []).map(Number)),
    [vygProductosSinPuntos]
  );
  const vygSinPuntosEnCarrito = useMemo(() => {
    if (!moduloActivo || vygProductosSinPuntosSet.size === 0) return [];
    return carrito.filter((p) => vygProductosSinPuntosSet.has(Number(p.product_id)));
  }, [moduloActivo, vygProductosSinPuntosSet, carrito]);
  const vygSaldo = Number(vygCliente?.saldo_puntos) || 0;
  const vygEstado = vygCliente ? estadoPuntosCliente(vygCliente) : null;
  const vygVencido = vygEstado === "vencido";
  const vygDias = vygCliente?.vencen_en ? diasHastaVencimiento(vygCliente.vencen_en) : null;

  const cargaEnCurso = useRef(false);

  // Carga del inventario. Con `silencioso` refresca sin parpadear ni
  // bloquear la pantalla: se usa tras un aviso de WiFi para que las
  // cartitas de productos queden al día al instante (sin cambiar de
  // sección y volver).
  const cargar = useCallback(async (silencioso = false) => {
    if (cargaEnCurso.current) return;
    cargaEnCurso.current = true;
    if (!silencioso) setLoading(true);
    try {
      const [datos, listaClientes] = await Promise.all([
        invoke("listar_inventario_tienda"),
        invoke("listar_clientes").catch(() => []),
      ]);
      const lista = datos ?? [];
      inventarioRef.current = lista;
      setInventario(lista);
      setClientes(listaClientes || []);
      // Alinear el carrito abierto con el inventario nuevo (cambia el stock
      // por WiFi mientras se estaba vendiendo): al instante y sin bloquear.
      const previo = carritoRef.current;
      if (previo.length > 0) {
        const { siguiente, ajustes } = alinearCarritoConInventario(previo, lista);
        setCarrito(siguiente);
        if (ajustes > 0) {
          info(t("Inventario actualizado por WiFi: el carrito se ajustó al stock disponible"));
        }
      }
    } catch (e) {
      if (!silencioso) error(String(e));
    } finally {
      cargaEnCurso.current = false;
      if (!silencioso) setLoading(false);
    }
  }, [error, info, t]);

  useEffect(() => {
    const fijo = localStorage.getItem(STORAGE_KEY);
    if (fijo) {
      setDependiente(fijo);
      setDependienteFijo(true);
    }
    invoke("get_tarjeta_codigo").then(v => { if (v) setTarjetaCodigo(v); }).catch(() => {});
    invoke("get_transferencia_limite").then(v => setTransferenciaLimite(v)).catch(() => {});
    invoke("get_qr_image").then(path => { if (path) setQrImagePath(path); }).catch(() => {});
    invoke("get_business_name").then(v => { if (v) setBusinessName(v); }).catch(() => {});
    invoke("obtener_config_pagos").then(v => { if (v) setConfigPagos(v); }).catch(() => {});
    invoke("obtener_config_moneda").then(v => { if (v) setConfigMoneda(v); }).catch(() => {});
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  // «Vuelve y gana»: productos sin puntos y limpieza al desactivar el módulo.
  useEffect(() => {
    if (!moduloActivo) {
      setVygProductosSinPuntos([]);
      setVygTelefono("");
      setVygCliente(null);
      setVygNombre("");
      setVygResultados([]);
      setVygNoEncontrado(false);
      setVygErrorCliente("");
      setVygCanjeAbierto(false);
      setVygResultadoVenta(null);
      return;
    }
    let vivo = true;
    invoke("vyg_listar_productos_sin_puntos")
      .then((ids) => {
        if (vivo) setVygProductosSinPuntos(Array.isArray(ids) ? ids : []);
      })
      .catch(() => {
        if (vivo) setVygProductosSinPuntos([]);
      });
    return () => {
      vivo = false;
    };
  }, [moduloActivo]);

  useEffect(() => {
    if (esVentaCredito) setVygCanjeAbierto(false);
  }, [esVentaCredito]);

  // Actualización instantánea por WiFi:
  // - En la computadora: llega una venta desde un teléfono (stock, caja e
  //   historial ya cambiaron) → refrescar el punto de venta al instante.
  // - En el teléfono: se aplicó el catálogo de la computadora (stock,
  //   precios, productos) → también refrescar.
  useEffect(() => {
    const quitar = [
      listen("lan-ventas-recibidas", (e) => {
        const p = e.payload || {};
        if ((p.nuevas ?? 0) + (p.fallidas ?? 0) > 0) cargar(true);
      }),
      listen("lan-catalogo-aplicado", () => cargar(true)),
    ];
    return () => quitar.forEach((p) => p.then((fn) => fn()).catch(() => {}));
  }, [cargar]);

  useKeyboardShortcuts({
    "f5": () => cargar(),
    "ctrl+f": () => busquedaRef.current?.focus(),
  });

  const categorias = [...new Set(inventario.map((i) => i.categoria).filter(Boolean))];

  const filtrados = inventario.filter((i) => {
    if (i.cantidad <= 0) return false;
    const matchNombre = (i.nombre ?? '').toLowerCase().includes(busqueda.toLowerCase());
    const matchCat = !filtroCat || i.categoria === filtroCat;
    return matchNombre && matchCat;
  });

  function agregarAlCarrito(item) {
    setVygResultadoVenta(null);
    setCarrito((prev) => {
      const existe = prev.find((p) => p.product_id === item.product_id);
      if (existe) {
        if (existe.cantidad >= item.cantidad) return prev;
        return prev.map((p) =>
          p.product_id === item.product_id ? { ...p, cantidad: redondear(p.cantidad + 1) } : p
        );
      }
      return [...prev, {
        product_id: item.product_id, nombre: item.nombre, cantidad: 1,
        precio_unitario: item.precio_venta ?? 0, stock: item.cantidad ?? 0,
        unidad_medida: item.unidad_medida ?? "",
      }];
    });
  }

  function cambiarCant(id, delta) {
    setCantDraft((prev) => {
      const { [id]: _drop, ...resto } = prev;
      return resto;
    });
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
    setCantDraft((prev) => {
      const { [id]: _drop, ...resto } = prev;
      return resto;
    });
    if (draft === undefined || draft === "") return;
    const n = a2(parseNum(draft));
    if (!(n > 0)) return;
    const prod = carrito.find((p) => p.product_id === id);
    if (prod && n > prod.stock) {
      error(t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", { nombre: prod.nombre, stock: fmt2(prod.stock), unidad: prod.unidad_medida || "" }));
      return;
    }
    setCarrito((prev) =>
      prev.map((p) =>
        p.product_id === id ? { ...p, cantidad: n } : p
      )
    );
  }

  function quitarDelCarrito(id) {
    setCarrito((prev) => prev.filter((p) => p.product_id !== id));
  }

  function toggleDependienteFijo() {
    if (dependienteFijo) {
      localStorage.removeItem(STORAGE_KEY);
      setDependienteFijo(false);
      setDependiente("");
    } else {
      if (dependiente.trim()) {
        localStorage.setItem(STORAGE_KEY, dependiente.trim());
        setDependienteFijo(true);
      }
    }
  }

  function seleccionarCliente(valor) {
    setCliente(valor);
    const encontrado = clientes.find(
      (c) => c.nombre.trim().toLowerCase() === valor.trim().toLowerCase()
    );
    setClienteId(encontrado ? encontrado.id : null);
  }

  async function buscarClienteVyg() {
    const nombre = vygNombre.trim();
    setVygErrorCliente("");
    if (!nombre) {
      error(t("El nombre es obligatorio"));
      return;
    }
    setVygBuscandoNombre(true);
    try {
      const res = await invoke("vyg_buscar_clientes_por_nombre", { texto: nombre });
      setVygResultados(Array.isArray(res) ? res : []);
      if (Array.isArray(res) && res.length === 1) {
        seleccionarClienteVyg(res[0]);
      } else if (Array.isArray(res) && res.length === 0) {
        setVygCliente(null);
        setVygNoEncontrado(true);
      }
    } catch (e) {
      const msg = String(e?.message || e);
      setVygErrorCliente(msg);
      error(msg);
      setVygResultados([]);
    } finally {
      setVygBuscandoNombre(false);
    }
  }

  function seleccionarClienteVyg(cliente) {
    setVygCliente(cliente);
    setVygNombre(cliente.nombre);
    setVygTelefono(cliente.telefono);
    setVygResultados([]);
    setVygNoEncontrado(false);
    setVygErrorCliente("");
  }

  async function registrarClienteVyg() {
    const telefono = vygTelefono.trim();
    const nombre = vygNombre.trim();
    setVygErrorCliente("");
    if (!telefono) {
      error(t("El teléfono es obligatorio"));
      return;
    }
    if (!nombre) {
      error(t("El nombre es obligatorio"));
      return;
    }
    setVygRegistrando(true);
    try {
      const res = await invoke("vyg_registrar_cliente", { telefono, nombre });
      success(t("Cliente registrado: {nombre}", { nombre: res?.nombre || nombre }));
      setVygCliente(res);
      setVygNoEncontrado(false);
      setVygNombre("");
      setVygTelefono(String(res?.telefono ?? telefono));
    } catch (e) {
      const msg = String(e);
      setVygErrorCliente(msg);
      error(msg);
    } finally {
      setVygRegistrando(false);
    }
  }

  function quitarClienteVyg() {
    setVygCliente(null);
    setVygTelefono("");
    setVygNombre("");
    setVygResultados([]);
    setVygNoEncontrado(false);
    setVygErrorCliente("");
    setVygCanjeAbierto(false);
  }

  function manejarCanjeadoVyg(res) {
    setVygCliente((prev) => {
      if (!prev) return prev;
      const siguiente = { ...prev };
      if (res?.saldo_final !== undefined && res?.saldo_final !== null) {
        siguiente.saldo_puntos = res.saldo_final;
      }
      if (res?.vencen_en !== undefined) {
        siguiente.vencen_en = res.vencen_en;
      }
      return siguiente;
    });
    // La merma del canje pudo descontar stock de tienda: refrescar inventario.
    cargar(true);
  }

  async function cobrar() {
    if (carrito.length === 0 || processingRef.current) return;
    if (modoPago === "mixto" && !pagoRecibido) {
      error(t("Confirma que recibiste el pago antes de cobrar"));
      return;
    }
    if (modoPago === "credito" && !cliente.trim()) {
      error(t("El nombre del cliente es obligatorio para ventas a crédito"));
      return;
    }
    if (modoPago === "credito" && limiteClienteExcedido) {
      error(t("Esta venta supera el límite de crédito del cliente"));
      return;
    }
    if (modoPago === "efectivo" && cambioInsuficiente) {
      error(t("El efectivo recibido es menor que el total"));
      return;
    }
    if (esPagoElectronico && referenciaFaltante) {
      error(t("La referencia del pago es obligatoria para este método"));
      return;
    }
    if (esPagoElectronico && tasaFaltante) {
      error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPagoMetodo }));
      return;
    }
    processingRef.current = true;
    setProcessing(true);
    // Se guarda el cliente VYG usado: la limpieza de abajo borra el estado
    // y tras cobrar hace falta el teléfono para consultar los puntos nuevos.
    const vygClienteVenta =
      moduloActivo && modoPago !== "credito" && vygCliente ? vygCliente : null;
    try {
      const items = carrito.map((p) => ({ product_id: p.product_id, cantidad: p.cantidad }));
      const result = await invoke("crear_venta", {
        input: {
          items,
          dependiente: dependiente.trim() || null,
          modo_pago: modoPago,
          monto_transferencia: pago.transferencia,
          monto_efectivo: pago.efectivo,
          cliente: modoPago === "credito" ? cliente.trim() : null,
          cliente_id: modoPago === "credito" ? clienteId : null,
          metodo_pago: esPagoElectronico ? metodoPago : null,
          referencia_pago: esPagoElectronico ? (referenciaPago.trim() || null) : null,
          vyg_cliente_id: vygClienteVenta ? vygClienteVenta.id : null,
        }
      });
      if (modoPago === "credito") {
        success(t("Venta a crédito registrada. Stock descontado. Cobrar después en 'Ventas a Crédito'."));
      } else if (cambio !== null && !cambioInsuficiente) {
        success(t("Venta registrada. Cambio: {cambio}", { cambio: `$${cambio.toFixed(2)}` }));
      } else {
        success(t("Venta registrada. Total: {monto}", { monto: `$${(total ?? 0).toFixed(2)}` }));
      }
      setUltimaVenta(result);
      setUltimoCambio(cambio !== null && !cambioInsuficiente ? cambio : null);
      setUltimoRecibido(modoPago === "efectivo" && efectivoNum !== null ? efectivoNum : null);
      // Vaciar el carrito también en el ref: `cargar()` lo lee antes de que
      // React aplique el estado y, si no, vuelve a insertar lo recién vendido.
      setCarrito([]);
      carritoRef.current = [];
      setCantDraft({});
      setPagoRecibido(false);
      setEfectivoRecibido("");
      setReferenciaPago("");
      setCliente("");
      setClienteId(null);
      setVygTelefono("");
      setVygCliente(null);
      setVygNombre("");
      setVygResultados([]);
      setVygNoEncontrado(false);
      setVygErrorCliente("");
      setVygCanjeAbierto(false);
      if (!dependienteFijo) setDependiente("");
      cargar();
      if (vygClienteVenta) {
        const telefonoVenta = vygClienteVenta.telefono;
        const nombreVenta = vygClienteVenta.nombre;
        // La venta ya quedó cobrada: un fallo de esta consulta no la afecta.
        (async () => {
          try {
            const actualizado = await invoke("vyg_buscar_cliente", {
              telefono: telefonoVenta,
            });
            if (actualizado) {
              const saldoActual = Number(actualizado.saldo_puntos) || 0;
              const vencenEn = actualizado.vencen_en || null;
              const vencidoActual = saldoActual > 0 && vencenEn ? estaVencido(vencenEn) : false;
              setVygResultadoVenta({
                nombre: actualizado.nombre || nombreVenta,
                telefono: actualizado.telefono || telefonoVenta,
                saldo_puntos: saldoActual,
                vencen_en: vencenEn,
                vigente: saldoActual > 0 && !vencidoActual,
              });
            }
          } catch (_) {
            // Sin datos actualizados: la venta sigue siendo válida.
          }
        })();
      }
      return result;
    } catch (e) {
      error(String(e));
    } finally {
      processingRef.current = false;
      setProcessing(false);
    }
  }

  async function cobrarYFacturar() {
    const result = await cobrar();
    if (result) {
      setShowFactura(true);
    }
  }

  function iniciarCobro(accion) {
    if (carrito.length === 0 || processing) return;
    if (modoPago === "mixto" && !pagoRecibido) {
      error(t("Confirma que recibiste el pago antes de cobrar"));
      return;
    }
    if (esPagoElectronico && referenciaFaltante) {
      error(t("La referencia del pago es obligatoria para este método"));
      return;
    }
    if (esPagoElectronico && tasaFaltante) {
      error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPagoMetodo }));
      return;
    }
    if (modoPago === "mixto") {
      accionPendienteRef.current = accion;
      setShowConfirmMixto(true);
      return;
    }
    if (accion === "factura") {
      cobrarYFacturar();
    } else {
      cobrar();
    }
  }

  async function confirmarCobroMixto() {
    setShowConfirmMixto(false);
    const accion = accionPendienteRef.current;
    if (accion === "factura") {
      await cobrarYFacturar();
    } else {
      await cobrar();
    }
  }

  const handlePrint = async () => {
    if (!ultimaVenta) return;
    setPrinting(true);
    try {
      const r = await imprimirTicketSistema({
        negocio: businessName,
        id: ultimaVenta.sale.id,
        fecha: ultimaVenta.sale.created_at,
        dependiente: ultimaVenta.sale.dependiente,
        modo_pago: ultimaVenta.sale.modo_pago,
        monto_transferencia: ultimaVenta.sale.monto_transferencia,
        monto_efectivo: ultimaVenta.sale.monto_efectivo,
        efectivo_recibido: ultimoRecibido,
        cambio: ultimoCambio,
        metodo_pago: ultimaVenta.sale.metodo_pago || null,
        referencia_pago: ultimaVenta.sale.referencia_pago || null,
        comision_pago: ultimaVenta.sale.comision_pago ?? 0,
        moneda_pago: ultimaVenta.sale.moneda_pago || null,
        tasa_cambio: ultimaVenta.sale.tasa_cambio ?? 0,
        monto_moneda_extranjera: ultimaVenta.sale.monto_moneda_extranjera ?? 0,
        items: (ultimaVenta.items || []).map((i) => ({
          nombre: i.nombre,
          cantidad: i.cantidad,
          precio_unitario: i.precio_unitario,
          subtotal: i.subtotal,
        })),
        total: ultimaVenta.sale.total,
      });
      if (r?.via === "escpos") {
        setShowFactura(false);
        success(t("Ticket enviado a la impresora"));
      }
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setPrinting(false);
    }
  };

  return (
    <div className="grid grid-cols-1 xl:grid-cols-[minmax(0,1fr)_420px] gap-4 lg:gap-6 xl:h-[calc(100dvh-120px)] xl:min-h-[560px]">
      <div className="min-w-0 flex flex-col min-h-0">
        <PageHeader
          icon={ShoppingCart}
          title={t("Vender")}
          subtitle={t("Busca un producto, tócala para agregar y cobra.")}
          actions={<Button variant="outline" icon={RefreshCw} onClick={() => cargar()} disabled={loading}>{t("Actualizar")}</Button>}
        />

        <div className="mt-4 flex flex-col gap-3 mb-3 sm:mb-4 shrink-0">
          <div className="flex items-center gap-3 bg-surface-800 rounded-2xl border border-surface-600 focus-within:border-primary-500 transition-colors px-4 py-1">
            <Search size={20} className="text-surface-400 flex-shrink-0" />
            <input
              ref={busquedaRef}
              value={busqueda}
              onChange={(e) => setBusqueda(e.target.value)}
              placeholder={t("Buscar producto...")}
              className="flex-1 bg-transparent border-none outline-none text-surface-50 text-base py-3 placeholder:text-surface-500 w-full min-w-0"
            />
            {busqueda && (
              <button type="button" onClick={() => setBusqueda("")} className="p-2 text-surface-400 hover:text-surface-100" aria-label={t("Borrar búsqueda")}>
                <X size={16} />
              </button>
            )}
          </div>
          <div className="flex gap-2 overflow-x-auto pb-1 max-w-full">
            <button type="button" onClick={() => setFiltroCat("")} className={`px-3 py-2 rounded-xl text-sm font-medium whitespace-nowrap border transition-colors ${!filtroCat ? "bg-primary-500/15 text-primary-400 border-primary-500/40" : "bg-surface-800 text-surface-300 border-surface-700 hover:border-surface-500"}`}>{t("Todos")}</button>
            {categorias.map((c) => (
              <button key={c} type="button" onClick={() => setFiltroCat(c)} className={`px-3 py-2 rounded-xl text-sm font-medium whitespace-nowrap border transition-colors ${filtroCat === c ? "bg-primary-500/15 text-primary-400 border-primary-500/40" : "bg-surface-800 text-surface-300 border-surface-700 hover:border-surface-500"}`}>
                {c}
              </button>
            ))}
          </div>
        </div>

        <div className="flex-1 min-h-0 max-h-[45dvh] xl:max-h-none overflow-y-auto pr-1 -mr-1">
          {loading ? (
            <div className="grid grid-cols-2 md:grid-cols-3 tbl:grid-cols-4 gap-3">
              {[1,2,3,4,5,6,7,8].map(i => (
                <div key={i} className="animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50 p-4 h-32" />
              ))}
            </div>
          ) : filtrados.length === 0 ? (
            <EmptyState
              icon={ShoppingCart}
              title={busqueda || filtroCat ? t("No se encontró") : t("No hay productos para vender")}
              message={busqueda || filtroCat ? t("Prueba con otro nombre o quita el filtro.") : t("Primero agrega productos en la sección de Productos.")}
            />
          ) : (
            <div className="grid grid-cols-2 md:grid-cols-3 tbl:grid-cols-4 gap-3">
              {filtrados.map((item) => {
                const bajoStock = item.cantidad <= (item.stock_minimo || 0) && item.stock_minimo > 0;
                const enCarrito = carrito.find((p) => p.product_id === item.product_id);
                return (
                <button
                  key={item.product_id}
                  onClick={() => agregarAlCarrito(item)}
                  className={`rounded-2xl border p-4 text-left transition-all shadow-sm hover:shadow-md touch-manipulation min-h-[132px] flex flex-col ${enCarrito ? "border-primary-500/50 bg-primary-500/5" : "border-surface-700 bg-surface-800/30 hover:border-primary-500/40 hover:bg-surface-800/60"}`}
                >
                  <p className="font-semibold text-base leading-snug text-surface-50">{item.nombre}</p>
                  <p className="text-primary-400 font-mono font-bold text-lg mt-2">${(item.precio_venta ?? 0).toFixed(2)}</p>
                  <div className="flex flex-wrap gap-1.5 mt-auto pt-3">
                    <span className="text-xs text-surface-400">{t("Quedan: {n}", { n: fmt2(item.cantidad) })}</span>
                    {bajoStock && <Badge variant="danger" size="sm">{t("Poco")}</Badge>}
                    {moduloActivo && vygProductosSinPuntosSet.has(Number(item.product_id)) && (
                      <Badge variant="warning" size="sm">{t("Sin puntos")}</Badge>
                    )}
                    {enCarrito && <Badge variant="primary" size="sm">{t("En lista: {n}", { n: fmt2(enCarrito.cantidad) })}</Badge>}
                  </div>
                </button>
                );
              })}
            </div>
          )}
        </div>
      </div>

      <div className="min-w-0 w-full flex flex-col xl:min-h-0 rounded-2xl border border-surface-700 bg-surface-900/70 p-4 sm:p-5 shadow-xl">
        <div className="flex items-center justify-between gap-2 mb-4">
          <h3 className="text-lg font-bold text-surface-50 flex items-center gap-2">
            <ShoppingCart size={20} className="text-primary-500" /> {t("Lista de venta")}
          </h3>
          <Badge variant={carrito.length ? "primary" : "secondary"} size="sm">{carritoCount} {t("items")}</Badge>
        </div>

        {moduloActivo && vygResultadoVenta && (
          <div className="mb-3 flex items-start justify-between gap-2 rounded-xl border border-success-500/30 bg-success-500/10 px-3 py-2 text-xs text-success-400">
            <div className="flex items-start gap-2 min-w-0">
              <Check size={14} className="mt-0.5 shrink-0" />
              <p className="min-w-0 break-words">
                {!vygResultadoVenta.vigente
                  ? t("Cliente: {nombre} · Sin puntos vigentes", { nombre: vygResultadoVenta.nombre })
                  : vygResultadoVenta.vencen_en
                  ? t("Cliente: {nombre} · Saldo: {saldo} puntos · Vencen: {fecha}", {
                      nombre: vygResultadoVenta.nombre,
                      saldo: formatearPuntos(vygResultadoVenta.saldo_puntos),
                      fecha: formatearFechaVyg(vygResultadoVenta.vencen_en),
                    })
                  : t("Cliente: {nombre} · Saldo: {saldo} puntos", {
                      nombre: vygResultadoVenta.nombre,
                      saldo: formatearPuntos(vygResultadoVenta.saldo_puntos),
                    })}
              </p>
            </div>
            <button
              type="button"
              onClick={() => setVygResultadoVenta(null)}
              aria-label={t("Cerrar")}
              className="p-1 text-success-400 hover:text-success-300 shrink-0"
            >
              <X size={14} />
            </button>
          </div>
        )}

        {moduloActivo && (
          <div className="mb-3 rounded-xl border border-surface-700 bg-surface-800/40 p-3 space-y-2">
            <div className="flex items-center justify-between gap-2">
              <p className="text-xs font-semibold text-surface-200 flex items-center gap-1.5">
                <Gift size={14} className="text-primary-500" /> {t("Vuelve y gana")}
              </p>
              {!esVentaCredito && (
                <span className="text-[11px] text-surface-500 text-right">
                  {t("Los puntos son iguales en efectivo y transferencia")}
                </span>
              )}
            </div>

            {esVentaCredito ? (
              <p className="text-xs text-warning-400 flex items-center gap-1.5">
                <AlertCircle size={13} className="shrink-0" />
                {t("Las ventas a crédito no dan puntos")}
              </p>
            ) : vygCliente ? (
              <div className="rounded-lg border border-surface-700 bg-surface-900/60 p-2.5 space-y-2">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <p className="text-sm font-semibold text-surface-100 truncate">{vygCliente.nombre}</p>
                    <p className="text-xs text-surface-400 font-mono">{vygCliente.telefono}</p>
                  </div>
                  <button
                    type="button"
                    onClick={quitarClienteVyg}
                    aria-label={t("Quitar cliente")}
                    className="p-1.5 text-surface-400 hover:text-surface-100 shrink-0"
                  >
                    <X size={14} />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
                  <span className="text-surface-400">
                    {t("Saldo actual")}:{" "}
                    <span className={`font-mono font-bold ${vygSaldo < 0 ? "text-danger-400" : "text-surface-100"}`}>
                      {formatearPuntos(vygSaldo)} {t("puntos")}
                    </span>
                  </span>
                  {vygCliente.vencen_en && (
                    <span className="text-surface-400">
                      {t("Vencimiento")}:{" "}
                      <span className="text-surface-200">{formatearFechaVyg(vygCliente.vencen_en)}</span>
                    </span>
                  )}
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <Badge
                    variant={
                      vygEstado === "vencido"
                        ? "danger"
                        : vygEstado === "por_vencer"
                        ? "warning"
                        : vygEstado === "sin_puntos"
                        ? "secondary"
                        : "success"
                    }
                    size="sm"
                  >
                    {vygEstado === "vencido"
                      ? t("Vencido")
                      : vygEstado === "por_vencer"
                      ? t("Por vencer")
                      : vygEstado === "sin_puntos"
                      ? t("Sin puntos")
                      : t("Vigente")}
                  </Badge>
                  {vygEstado === "por_vencer" && vygDias !== null && (
                    <span className="text-[11px] text-warning-400 flex items-center gap-1">
                      <AlertTriangle size={12} /> {etiquetaDiasRestantes(vygDias, t)}
                    </span>
                  )}
                  {vygVencido && (
                    <span className="text-[11px] text-danger-400 flex items-center gap-1">
                      <AlertCircle size={12} /> {t("Los puntos de este cliente están vencidos.")}
                    </span>
                  )}
                </div>
                {vygSaldo >= 100 ? (
                  <Button
                    size="sm"
                    variant="success"
                    icon={Gift}
                    className="w-full justify-center"
                    disabled={vygVencido}
                    title={vygVencido ? t("Los puntos de este cliente están vencidos.") : undefined}
                    onClick={() => setVygCanjeAbierto(true)}
                  >
                    {t("Canjear premio")}
                  </Button>
                ) : (
                  <p className="text-[11px] text-surface-500">{t("Mínimo 100 puntos")}</p>
                )}
              </div>
            ) : vygNoEncontrado ? (
              <div className="space-y-2">
                <p className="text-xs text-surface-400">
                  {t("No se encontró ningún cliente con ese nombre. Regístralo para sumar puntos.")}
                </p>
                <div className="flex flex-wrap gap-2">
                  <div className="flex-1 min-w-0">
                    <Input
                      label={t("Teléfono")}
                      value={vygTelefono}
                      onChange={(e) => {
                        setVygTelefono(e.target.value);
                        if (vygErrorCliente) setVygErrorCliente("");
                      }}
                      inputMode="tel"
                      placeholder={t("Teléfono")}
                      aria-label={t("Teléfono")}
                      disabled={vygRegistrando}
                    />
                  </div>
                  <div className="flex-1 min-w-0">
                    <Input
                      label={t("Nombre")}
                      value={vygNombre}
                      onChange={(e) => setVygNombre(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          if (!vygRegistrando) registrarClienteVyg();
                        }
                      }}
                      placeholder={t("Nombre")}
                      aria-label={t("Nombre")}
                      disabled={vygRegistrando}
                      autoFocus
                      error={vygErrorCliente || undefined}
                    />
                  </div>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button
                    size="sm"
                    icon={UserPlus}
                    onClick={registrarClienteVyg}
                    isLoading={vygRegistrando}
                    disabled={vygRegistrando}
                  >
                    {t("Registrar cliente")}
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={vygRegistrando}
                    onClick={() => {
                      setVygNoEncontrado(false);
                      setVygNombre("");
                      setVygTelefono("");
                      setVygResultados([]);
                      setVygErrorCliente("");
                    }}
                  >
                    {t("Cancelar")}
                  </Button>
                </div>
              </div>
            ) : (
              <div className="space-y-2">
                <div className="flex items-end gap-2">
                  <div className="flex-1 min-w-0 relative">
                    <Input
                      value={vygNombre}
                      onChange={(e) => {
                        setVygNombre(e.target.value);
                        if (vygErrorCliente) setVygErrorCliente("");
                      }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          if (!vygBuscandoNombre) buscarClienteVyg();
                        }
                      }}
                      placeholder={t("Buscar cliente por nombre")}
                      aria-label={t("Buscar cliente por nombre")}
                      disabled={vygBuscandoNombre}
                    />
                    {vygResultados.length > 0 && !vygBuscandoNombre && (
                      <div className="absolute z-10 w-full mt-1 rounded-xl border border-surface-600 bg-surface-900 shadow-lg max-h-48 overflow-y-auto">
                        {vygResultados.map((c) => (
                          <button
                            key={c.id}
                            type="button"
                            onClick={() => seleccionarClienteVyg(c)}
                            className="w-full text-left px-4 py-2 text-sm hover:bg-surface-800 border-b border-surface-700/50 last:border-0"
                          >
                            <div className="flex items-center justify-between">
                              <span className="font-medium text-surface-100 truncate">
                                {c.nombre}
                              </span>
                              <span className="text-xs text-surface-500 font-mono shrink-0">
                                {c.telefono}
                              </span>
                            </div>
                            <p className="text-xs text-surface-400 mt-0.5">
                              {t("Saldo: {n} puntos", { n: formatearPuntos(Number(c.saldo_puntos) || 0) })}
                            </p>
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={Search}
                    onClick={buscarClienteVyg}
                    isLoading={vygBuscandoNombre}
                    disabled={vygBuscandoNombre}
                    className="shrink-0"
                  >
                    {t("Buscar")}
                  </Button>
                </div>
                {vygErrorCliente && <p className="text-xs text-danger-400">{vygErrorCliente}</p>}
                {vygResultados.length > 0 && !vygCliente && !vygNoEncontrado && (
                  <p className="text-xs text-surface-400">
                    {t("Seleccionar cliente")}
                  </p>
                )}
              </div>
            )}
          </div>
        )}

        {moduloActivo && vygSinPuntosEnCarrito.length > 0 && (
          <div className="mb-3 flex items-start gap-2 rounded-xl border border-warning-500/30 bg-warning-500/10 px-3 py-2 text-xs text-warning-400">
            <AlertTriangle size={14} className="mt-0.5 shrink-0" />
            <p className="min-w-0 break-words">
              {t("Estos productos no dan puntos: {nombres}", {
                nombres: vygSinPuntosEnCarrito.map((p) => p.nombre).join(", "),
              })}
            </p>
          </div>
        )}

        <div className="mb-3">
          <button type="button" onClick={() => setMostrarNombreVendedor((v) => !v)} className="text-xs text-surface-400 hover:text-surface-200 flex items-center gap-1">
            <User size={12} /> {dependiente ? t("Vendedor: {nombre}", { nombre: dependiente }) : t("Agregar nombre del vendedor (opcional)")}
          </button>
          {mostrarNombreVendedor && (
            <div className="relative mt-2 flex items-center gap-2">
              <div className="relative flex-1">
                <User size={14} className="absolute left-3 top-1/2 -translate-y-1/2 text-surface-500" />
                <Input value={dependiente} onChange={(e) => setDependiente(e.target.value)} placeholder={t("Nombre (opcional)")} className="pl-9" disabled={dependienteFijo} />
              </div>
              <Button variant="ghost" size="icon" onClick={toggleDependienteFijo} className={dependienteFijo ? "text-primary-500" : "text-surface-500"} aria-label={dependienteFijo ? t("Desbloquear") : t("Fijar")}>
                {dependienteFijo ? <Lock size={14} /> : <Unlock size={14} />}
              </Button>
            </div>
          )}
        </div>

        <div className="flex-1 min-h-0 max-h-[28dvh] xl:max-h-none overflow-y-auto space-y-2 mb-3 sm:mb-4 pr-1">
          {carrito.length === 0 ? (
            <div className="text-center py-10 px-3">
              <ShoppingCart className="w-10 h-10 mx-auto mb-2 text-surface-600" />
              <p className="text-surface-300 font-medium">{t("La lista está vacía")}</p>
              <p className="text-surface-500 text-sm mt-1">{t("Toca un producto para agregarlo")}</p>
            </div>
          ) : (
            carrito.map((p) => (
              <div key={p.product_id} className="bg-surface-900/50 rounded-xl p-3 flex items-center justify-between border border-surface-700/50">
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 min-w-0">
                    <p className="text-sm font-medium truncate">{p.nombre}</p>
                    {moduloActivo && vygProductosSinPuntosSet.has(Number(p.product_id)) && (
                      <Badge variant="warning" size="sm" className="shrink-0">{t("Sin puntos")}</Badge>
                    )}
                  </div>
                  <p className="text-primary-500 font-mono text-xs">${a2((p.precio_unitario ?? 0) * (p.cantidad ?? 0)).toFixed(2)}</p>
                </div>
                <div className="flex items-center gap-2 ml-3">
                  <Button
                    variant="outline"
                    size="icon"
                    onClick={() => cambiarCant(p.product_id, -1)}
                    aria-label={t("Reducir cantidad")}
                    className="h-10 w-10 text-surface-200"
                  >
                    <Minus size={16} />
                  </Button>
                  <input
                    value={cantDraft[p.product_id] !== undefined ? cantDraft[p.product_id] : p.cantidad}
                    onChange={(e) => setCantDraft((prev) => ({ ...prev, [p.product_id]: e.target.value }))}
                    onBlur={() => fijarCantidad(p.product_id)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        fijarCantidad(p.product_id);
                        e.currentTarget.blur();
                      }
                    }}
                    inputMode="decimal"
                    className="font-mono text-sm w-16 text-center bg-surface-800/60 border border-surface-600 rounded-lg py-0.5 px-1 text-surface-50 focus:border-primary-500 focus:outline-none"
                    aria-label={t("Cantidad")}
                  />
                  <Button
                    variant="outline"
                    size="icon"
                    onClick={() => cambiarCant(p.product_id, 1)}
                    aria-label={t("Aumentar cantidad")}
                    className="h-10 w-10 text-surface-200"
                  >
                    <Plus size={16} />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => quitarDelCarrito(p.product_id)}
                    aria-label={t("Quitar del carrito")}
                    className="h-10 w-10 text-danger-400 hover:text-danger-300 ml-1"
                  >
                    <X size={16} />
                  </Button>
                </div>
              </div>
            ))
          )}
        </div>

        <div className="shrink-0 border-t border-surface-700 pt-4 space-y-3">
          <div className="flex justify-between items-end">
            <span className="text-surface-300 font-medium text-base">{t("Total a cobrar")}</span>
            <span className="text-primary-400 font-bold font-mono text-3xl">${(total ?? 0).toFixed(2)}</span>
          </div>

          {modoPago === "efectivo" && (
            <div className="rounded-xl bg-surface-800/60 border border-surface-700 p-3 space-y-2">
              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-xs text-surface-400 block mb-1">{t("¿Con cuánto paga?")}</label>
                  <input
                    type="number"
                    inputMode="decimal"
                    min="0"
                    step="0.01"
                    value={efectivoRecibido}
                    onChange={(e) => setEfectivoRecibido(e.target.value)}
                    placeholder={t("Ej: 500")}
                    className="w-full bg-surface-900 border border-surface-600 rounded-xl px-3 py-3 text-base text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
                  />
                </div>
                <div>
                  <label className="text-xs text-surface-400 block mb-1">{t("Cambio")}</label>
                  <div className={`px-3 py-3 rounded-xl text-base font-bold font-mono ${cambio === null ? "bg-surface-900 text-surface-500 border border-surface-700" : cambio < 0 ? "bg-danger-500/10 text-danger-400 border border-danger-500/30" : "bg-success-500/10 text-success-400 border border-success-500/30"}`}>
                    ${cambio === null ? "0.00" : cambio.toFixed(2)}
                  </div>
                </div>
              </div>
              {cambioInsuficiente && <p className="text-sm text-danger-400">{t("Falta dinero: {monto}", { monto: `$${Math.abs(cambio).toFixed(2)}` })}</p>}
            </div>
          )}

          <button type="button" onClick={() => setMostrarOpcionesPago((v) => !v)} className="text-sm text-surface-400 hover:text-surface-200 underline underline-offset-2">
            {mostrarOpcionesPago ? t("Ocultar otras formas de pago") : t("Otra forma de pago (transferencia / fiado)")}
          </button>

          {mostrarOpcionesPago && (
            <div className="space-y-3 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
              <div className="flex gap-2">
                <Button variant={modoPago === "efectivo" ? "primary" : "outline"} size="sm" onClick={() => { setModoPago("efectivo"); setPagoRecibido(false); setCliente(""); setClienteId(null); }} className="flex-1 justify-center" icon={Banknote}>{t("Efectivo")}</Button>
                <Button variant={modoPago === "mixto" ? "primary" : "outline"} size="sm" onClick={() => { setModoPago("mixto"); setPagoRecibido(false); setEfectivoRecibido(""); setCliente(""); setClienteId(null); }} className="flex-1 justify-center" icon={Smartphone}>{t("Transferencia")}</Button>
                <Button variant={modoPago === "credito" ? "primary" : "outline"} size="sm" onClick={() => { setModoPago("credito"); setPagoRecibido(false); setEfectivoRecibido(""); }} className="flex-1 justify-center" icon={CreditCardIcon}>{t("Fiado")}</Button>
              </div>

              {modoPago === "credito" && (
                <div className="space-y-2">
                  <label className="text-xs text-surface-400 block">{t("Nombre del cliente (obligatorio)")}</label>
                  <Input
                    list="clientes-credito-datalist"
                    value={cliente}
                    onChange={(e) => seleccionarCliente(e.target.value)}
                    placeholder={t("Ej: María Pérez")}
                    autoComplete="off"
                  />
                  <datalist id="clientes-credito-datalist">
                    {clientes.map((c) => (
                      <option key={c.id} value={c.nombre} />
                    ))}
                  </datalist>
                  {clienteSeleccionado && (
                    <div className="text-xs text-surface-400 flex flex-wrap gap-x-3 gap-y-1">
                      <span>{t("Saldo pendiente:")} <span className="font-mono text-warning-400">${fmt2(clienteSeleccionado.saldo_pendiente)}</span></span>
                      {clienteSeleccionado.limite_credito > 0 && (
                        <span>{t("Límite:")} <span className="font-mono text-surface-300">${fmt2(clienteSeleccionado.limite_credito)}</span></span>
                      )}
                      {clienteSeleccionado.telefono && <span>{clienteSeleccionado.telefono}</span>}
                    </div>
                  )}
                  {limiteClienteExcedido && (
                    <p className="text-xs text-danger-400 flex items-center gap-1">
                      <AlertCircle size={12} /> {t("Esta venta supera el límite de crédito del cliente")}
                    </p>
                  )}
                  <p className="text-xs text-warning-400 flex items-center gap-1"><AlertCircle size={12} /> {t("Se descontará el producto ahora. El cobro se hace después en “Fiados”.")}</p>
                </div>
              )}

              {modoPago === "mixto" && (
                <div className="space-y-3">
                  <div>
                    <label className="text-xs text-surface-400 block mb-1.5">{t("Método de pago")}</label>
                    <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
                      {METODOS_ELECTRONICOS.map((m) => (
                        <button
                          key={m}
                          type="button"
                          onClick={() => { setMetodoPago(m); setReferenciaPago(""); setPagoRecibido(false); }}
                          className={`px-2 py-1.5 rounded-lg text-xs font-medium border transition-colors ${metodoPago === m ? "bg-primary-500/15 text-primary-400 border-primary-500/40" : "bg-surface-900 text-surface-300 border-surface-700 hover:border-surface-500"}`}
                        >
                          {t(etiquetaMetodo(m))}
                        </button>
                      ))}
                    </div>
                  </div>
                  {pago.transferencia > 0 && (
                    <div className="text-center space-y-2">
                      {qrImagePath && <div className="inline-flex p-2 rounded-lg bg-white cursor-pointer" onClick={() => setShowQrModal(true)}><img src={safeFileSrc(qrImagePath)} alt={t("QR de pago")} className="w-[120px] h-[120px] object-contain" /></div>}
                      <p className="text-sm font-bold text-primary-400 font-mono">{t("Transferir: {monto}", { monto: `$${(pago.transferencia ?? 0).toFixed(2)}` })}</p>
                      <p className="text-xs text-surface-400">{t("Método:")} <span className="text-surface-200 font-medium">{t(etiquetaMetodo(metodoPago))}</span></p>
                      {tarjetaCodigo && <p className="text-xs text-surface-400">{t("Código:")} <span className="font-mono text-surface-200">{tarjetaCodigo}</span></p>}
                      {requiereTasa && tasaPago > 0 && (
                        <div className="rounded-lg bg-primary-500/10 border border-primary-500/30 px-3 py-2">
                          <p className="text-sm text-surface-100">
                            {t("Equivale a:")} <span className="font-bold font-mono text-primary-300">${fmt2(montoMonedaExtranjera)} {monedaPagoMetodo}</span>
                          </p>
                          <p className="text-[11px] text-surface-400 mt-0.5">
                            {t("Tasa: 1 {moneda} = ${tasa} {base}", { moneda: monedaPagoMetodo, tasa: fmt2(tasaPago), base: monedaBaseActual })}
                          </p>
                        </div>
                      )}
                      {comisionEstimada > 0 && (
                        <p className="text-xs text-warning-400">
                          {t("Comisión estimada ({pct}%): ${monto}", { pct: fmt2(comisionPctActual), monto: fmt2(comisionEstimada) })}
                        </p>
                      )}
                      {tasaFaltante && (
                        <p className="text-xs text-danger-400 flex items-center justify-center gap-1">
                          <AlertCircle size={12} /> {t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPagoMetodo })}
                        </p>
                      )}
                      <div className="text-left">
                        <label className="text-xs text-surface-400 block mb-1">
                          {referenciaRequerida ? t("Referencia de pago (obligatoria)") : t("Referencia de pago (opcional)")}
                        </label>
                        <Input
                          value={referenciaPago}
                          onChange={(e) => setReferenciaPago(e.target.value)}
                          placeholder={t("Ej: folio de la transferencia")}
                          maxLength={120}
                        />
                      </div>
                    </div>
                  )}
                  {pago.efectivo > 0 && <p className="text-sm text-center"><span className="text-surface-400">{t("Efectivo:")} </span><span className="font-bold text-surface-50 font-mono">${(pago.efectivo ?? 0).toFixed(2)}</span></p>}
                  <label className="flex items-center gap-2 cursor-pointer">
                    <input type="checkbox" checked={pagoRecibido} onChange={(e) => setPagoRecibido(e.target.checked)} className="accent-primary-500 w-5 h-5" />
                    <span className="text-sm text-surface-200">{t("Ya recibí el pago")}</span>
                  </label>
                </div>
              )}
              {modoPago === "credito" && <button type="button" onClick={() => navigate('/ventas-credito')} className="text-xs text-primary-400 underline">{t("Ver lista de fiados")}</button>}
            </div>
          )}

          <Button
            onClick={() => iniciarCobro("normal")}
            disabled={carrito.length === 0 || processing || cambioInsuficiente || (modoPago === "mixto" && (!pagoRecibido || tasaFaltante || referenciaFaltante)) || (modoPago === "credito" && (!cliente.trim() || limiteClienteExcedido))}
            className="w-full justify-center text-base py-4 font-bold"
            icon={modoPago === "credito" ? CreditCardIcon : Banknote}
            isLoading={processing}
          >
            {modoPago === "credito" ? t("Guardar como fiado") : t("Cobrar ${monto}", { monto: (total ?? 0).toFixed(2) })}
          </Button>
          <Button
            onClick={() => iniciarCobro("factura")}
            disabled={carrito.length === 0 || processing || cambioInsuficiente || (modoPago === "mixto" && (!pagoRecibido || tasaFaltante || referenciaFaltante)) || (modoPago === "credito" && (!cliente.trim() || limiteClienteExcedido))}
            variant="secondary"
            className="w-full justify-center text-sm py-3"
            icon={Printer}
          >
            {t("Cobrar e imprimir comprobante")}
          </Button>
        </div>
      </div>

      <Modal
        isOpen={showFactura}
        onClose={() => setShowFactura(false)}
        title={t("Comprobante de Venta")}
        size="md"
      >
        {ultimaVenta && (
          <div className="print-area-factura">
            <div className="text-center mb-6">
              <h2 className="text-xl font-bold text-surface-50">{businessName || t("VentaBox Inventario")}</h2>
              <p className="text-surface-400 text-sm">{ultimaVenta.sale.created_at}</p>
              <p className="text-primary-500 font-bold mt-1">{t("Venta #{id}", { id: ultimaVenta.sale.id })}</p>
              {ultimaVenta.sale.dependiente && (
                <p className="text-surface-500 text-xs">{t("Dependiente: {nombre}", { nombre: ultimaVenta.sale.dependiente })}</p>
              )}
              {(ultimaVenta.sale.monto_transferencia > 0 || ultimaVenta.sale.monto_efectivo > 0) && (
                <div className="mt-2 text-xs space-y-0.5">
                  {ultimaVenta.sale.modo_pago === "mixto" && (
                    <p className="text-primary-400">{t("Pago mixto")}</p>
                  )}
                  {ultimaVenta.sale.metodo_pago && ultimaVenta.sale.metodo_pago !== "efectivo" && (
                    <p className="text-surface-300">{t("Método:")} {t(etiquetaMetodo(ultimaVenta.sale.metodo_pago) || "Transferencia")}</p>
                  )}
                  {ultimaVenta.sale.monto_transferencia > 0 && (
                    <p className="text-surface-400">{t("Transferencia: {monto} MN", { monto: `$${(ultimaVenta.sale.monto_transferencia ?? 0).toFixed(2)}` })}</p>
                  )}
                  {ultimaVenta.sale.monto_efectivo > 0 && (
                    <p className="text-surface-400">
                      {ultimoRecibido !== null && ultimoRecibido > 0
                        ? t("Recibido: {monto} MN", { monto: `$${ultimoRecibido.toFixed(2)}` })
                        : t("Efectivo: {monto} MN", { monto: `$${(ultimaVenta.sale.monto_efectivo ?? 0).toFixed(2)}` })}
                    </p>
                  )}
                  {ultimaVenta.sale.referencia_pago && (
                    <p className="text-surface-400">{t("Referencia:")} <span className="font-mono">{ultimaVenta.sale.referencia_pago}</span></p>
                  )}
                  {(ultimaVenta.sale.monto_moneda_extranjera ?? 0) > 0.005 && (
                    <p className="text-surface-400">{t("Equivale a:")} ${fmt2(ultimaVenta.sale.monto_moneda_extranjera)} {ultimaVenta.sale.moneda_pago}</p>
                  )}
                  {(ultimaVenta.sale.comision_pago ?? 0) > 0.005 && (
                    <p className="text-surface-400">{t("Comisión:")} ${fmt2(ultimaVenta.sale.comision_pago)}</p>
                  )}
                </div>
              )}
              {ultimoCambio !== null && (
                <p className="mt-2 text-sm text-success-400 font-bold">
                  {t("Cambio: {cambio}", { cambio: `$${ultimoCambio.toFixed(2)}` })}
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
                {ultimaVenta.items.map((item) => (
                  <tr key={item.id} className="border-b border-surface-700/50">
                    <td className="py-2 text-surface-50">{item.nombre}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">{fmt2(item.cantidad)}</td>
                    <td className="py-2 text-right text-surface-300 font-mono">${(item.precio_unitario ?? 0).toFixed(2)}</td>
                    <td className="py-2 text-right text-primary-500 font-mono">${(item.subtotal ?? 0).toFixed(2)}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr className="font-bold text-surface-50 border-t-2 border-surface-700">
                  <td colSpan={3} className="py-3 text-right">{t("Total")}</td>
                  <td className="py-3 text-right text-primary-500 font-mono">${(ultimaVenta.sale.total ?? 0).toFixed(2)}</td>
                </tr>
              </tfoot>
            </table>
          </div>
        )}
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700 no-print">
          <Button variant="secondary" onClick={() => setShowFactura(false)}>{t("Cerrar")}</Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>

      <Modal
        isOpen={showQrModal}
        onClose={() => setShowQrModal(false)}
        title={t("Código QR de pago")}
        size="sm"
      >
        {qrImagePath && (
          <div className="flex justify-center p-4">
            <img src={safeFileSrc(qrImagePath)} alt={t("QR de pago")} className="w-[280px] h-[280px] object-contain" />
          </div>
        )}
        <div className="flex justify-center pt-2 pb-4 text-xs text-surface-400">
          {t("Código:")} <span className="font-mono text-surface-300 ml-1">{tarjetaCodigo}</span>
        </div>
      </Modal>

      {moduloActivo && !esVentaCredito && (
        <VygCanjeModal
          isOpen={vygCanjeAbierto}
          cliente={vygCliente}
          onClose={() => setVygCanjeAbierto(false)}
          onCanjeado={manejarCanjeadoVyg}
        />
      )}

      <ConfirmDialog
        isOpen={showConfirmMixto}
        onClose={() => setShowConfirmMixto(false)}
        onConfirm={confirmarCobroMixto}
        title={t("Confirmar pago mixto")}
        message={t("Vas a cobrar {transferencia} por {metodo} y {efectivo} en efectivo. Total: {total}. ¿Confirmas?", {
          transferencia: `$${(pago.transferencia ?? 0).toFixed(2)}`,
          metodo: t(etiquetaMetodo(metodoPago) || "Transferencia"),
          efectivo: `$${(pago.efectivo ?? 0).toFixed(2)}`,
          total: `$${(total ?? 0).toFixed(2)}`,
        })}
        confirmText={t("Confirmar y Cobrar")}
        variant="info"
      />
    </div>
  );
}
