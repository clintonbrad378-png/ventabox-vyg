import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertCircle,
  Banknote,
  CreditCard as CreditCardIcon,
  Minus,
  Plus,
  RefreshCw,
  Search,
  ShoppingCart,
  Smartphone,
  X,
} from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDialog,
  EmptyState,
  PageHeader,
  Select,
} from "../components/ui";
import { useToast } from "../hooks/useToast";
import { useFotosProductos } from "../hooks/useFotosProductos";
import { useLang } from "../i18n";
import { a2, fmt2, parseNum, redondear } from "../utils/numbers";
import {
  etiquetaMetodo,
  monedaBase,
  monedaDeMetodo,
  tasaDeMetodo,
} from "../utils/pagos";
import ComprobanteModal from "./components/ComprobanteModal";
import MetodoPagoElectronico from "./components/MetodoPagoElectronico";

// Alinea el carrito con el inventario recién cargado: actualiza stock y precio,
// recorta cantidades y retira lo que ya no tiene existencias.
function alinearCarrito(prev, inventario) {
  let ajustes = 0;
  const siguiente = prev
    .map((p) => {
      const nuevo = inventario.find((i) => i.product_id === p.product_id);
      if (!nuevo || (nuevo.cantidad ?? 0) <= 0) {
        ajustes += 1;
        return null;
      }
      const stock = nuevo.cantidad;
      const cantidad = Math.min(p.cantidad, stock);
      if (cantidad !== p.cantidad || stock !== p.stock) ajustes += 1;
      return {
        ...p,
        stock,
        cantidad,
        precio_unitario: nuevo.precio_venta ?? p.precio_unitario,
      };
    })
    .filter(Boolean);
  return { siguiente, ajustes };
}

// POS móvil (Fase 1B): búsqueda + categorías + grilla táctil, carrito y cobro
// en efectivo, por transferencia o fiado. Sin QR, impresión ni atajos.
export default function Ventas() {
  const { success, error, warning } = useToast();
  const { t } = useLang();
  // Solo lectura: miniatura de la foto local en la grilla de productos.
  const { fotos } = useFotosProductos();

  const [inventario, setInventario] = useState([]);
  const [categorias, setCategorias] = useState([]);
  const [clientes, setClientes] = useState([]);
  const [busqueda, setBusqueda] = useState("");
  const [filtroCat, setFiltroCat] = useState("");
  const [carrito, setCarrito] = useState([]);
  const [cantDraft, setCantDraft] = useState({});

  const [modoPago, setModoPago] = useState("efectivo");
  const [efectivoRecibido, setEfectivoRecibido] = useState("");
  const [metodoPago, setMetodoPago] = useState("transferencia");
  const [referenciaPago, setReferenciaPago] = useState("");
  const [clienteId, setClienteId] = useState("");

  const [businessName, setBusinessName] = useState("");
  // Cupo de transferencia de la PC. Se inicia en null: mientras no se obtenga,
  // el cobro por transferencia queda bloqueado (nunca se asume 1500 a escondidas).
  const [transferenciaLimite, setTransferenciaLimite] = useState(null);
  const [transferenciaLimiteListo, setTransferenciaLimiteListo] = useState(false);
  const [configPagos, setConfigPagos] = useState({});
  const [configMoneda, setConfigMoneda] = useState({ moneda_base: "CUP" });

  const [loading, setLoading] = useState(true);
  const [fallo, setFallo] = useState(null);
  const [cobrando, setCobrando] = useState(false);
  // Guarda síncrona contra doble toque: el estado de React se aplica después
  // del handler y dos toques rápidos podrían registrar la venta dos veces.
  const cobrandoRef = useRef(false);
  const [confirmarFiado, setConfirmarFiado] = useState(false);
  const [comprobante, setComprobante] = useState(null);

  // Secuencia de cargas: al solaparse una recarga silenciosa (tras cobrar)
  // con otra petición, solo la última respuesta puede escribir el estado.
  const cargaSeq = useRef(0);

  const cargar = useCallback(
    async (silencioso = false) => {
      const req = ++cargaSeq.current;
      if (!silencioso) {
        setLoading(true);
        setFallo(null);
      }
      try {
        const [inv, cats, clis] = await Promise.all([
          invoke("listar_inventario_tienda"),
          invoke("listar_categorias").catch(() => []),
          invoke("listar_clientes").catch(() => []),
        ]);
        if (req !== cargaSeq.current) return;
        const lista = Array.isArray(inv) ? inv : [];
        setInventario(lista);
        setCategorias(Array.isArray(cats) ? cats : []);
        setClientes(Array.isArray(clis) ? clis : []);
        setCarrito((prev) => {
          if (prev.length === 0) return prev;
          const { siguiente, ajustes } = alinearCarrito(prev, lista);
          if (ajustes > 0) {
            warning(
              t("El carrito se ajustó al inventario: {n} ítem(es) retirados o modificados", {
                n: ajustes,
              })
            );
          }
          return siguiente;
        });
      } catch (e) {
        if (req !== cargaSeq.current) return;
        const msg = String(e?.message || e);
        // Una recarga silenciosa fallida no debe tapar el catálogo: la venta
        // ya se registró y solo se avisa con el toast.
        if (!silencioso) setFallo(msg);
        error(msg);
      } finally {
        if (req === cargaSeq.current) setLoading(false);
      }
    },
    [error, warning]
  );

  useEffect(() => {
    cargar();
  }, [cargar]);

  useEffect(() => {
    invoke("get_business_name").then((v) => { if (v) setBusinessName(v); }).catch(() => {});
    invoke("get_transferencia_limite")
      .then((v) => {
        setTransferenciaLimite(v == null ? null : Number(v));
        setTransferenciaLimiteListo(true);
      })
      .catch(() => {
        setTransferenciaLimite(null);
        setTransferenciaLimiteListo(true);
        error(
          t("No se obtuvo el cupo de transferencia de la PC; el cobro por transferencia queda bloqueado hasta obtenerlo.")
        );
      });
    invoke("obtener_config_pagos").then((v) => { if (v) setConfigPagos(v); }).catch(() => {});
    invoke("obtener_config_moneda").then((v) => { if (v) setConfigMoneda(v); }).catch(() => {});
  }, []);

  const categoriasVisibles = useMemo(() => {
    const set = new Set([
      ...categorias,
      ...inventario.map((i) => i.categoria).filter(Boolean),
    ]);
    return [...set].sort((a, b) => a.localeCompare(b));
  }, [categorias, inventario]);

  const filtrados = useMemo(() => {
    const q = busqueda.trim().toLowerCase();
    return inventario.filter((i) => {
      if ((Number(i.cantidad) || 0) <= 0) return false;
      const matchNombre = !q || String(i.nombre || "").toLowerCase().includes(q);
      const matchCat = !filtroCat || i.categoria === filtroCat;
      return matchNombre && matchCat;
    });
  }, [inventario, busqueda, filtroCat]);

  const total = useMemo(
    () => carrito.reduce((s, p) => s + a2((p.precio_unitario ?? 0) * (p.cantidad ?? 0)), 0),
    [carrito]
  );
  const carritoCount = carrito.reduce((s, p) => s + (p.cantidad || 0), 0);

  const esElectronico = modoPago === "transferencia";
  const base = monedaBase(configMoneda);
  const monedaPago = monedaDeMetodo(metodoPago, base);
  const tasa = tasaDeMetodo(metodoPago, configMoneda);
  // Mismo reparto que la app grande (calcularPago): en moneda base la
  // transferencia cubre hasta el límite configurado y el resto se cobra en
  // efectivo; MLC y Zelle van completos en su moneda, sin límite en MN.
  const transferenciaMonto = useMemo(() => {
    if (!esElectronico) return 0;
    if (metodoPago === "mlc" || metodoPago === "zelle") return total;
    return Math.min(total, Math.max(0, Number(transferenciaLimite) || 0));
  }, [esElectronico, metodoPago, total, transferenciaLimite]);
  const efectivoResto = esElectronico ? redondear(Math.max(0, total - transferenciaMonto)) : 0;
  const requiereTasa = esElectronico && transferenciaMonto > 0.005 && monedaPago !== base;
  const tasaFaltante = requiereTasa && !(tasa > 0);
  const referenciaRequerida =
    esElectronico && transferenciaMonto > 0.005 && metodoPago !== "transferencia";
  const referenciaFaltante = referenciaRequerida && !referenciaPago.trim();

  const efectivoNum = efectivoRecibido.trim() === "" ? null : parseNum(efectivoRecibido);
  const cambio =
    efectivoNum === null || Number.isNaN(efectivoNum)
      ? null
      : redondear(efectivoNum - total);
  const cambioInsuficiente = cambio !== null && cambio < 0;

  const clienteSel = clientes.find((c) => String(c.id) === String(clienteId)) || null;
  const limiteExcedido = !!(
    clienteSel &&
    clienteSel.limite_credito > 0 &&
    (Number(clienteSel.saldo_pendiente) || 0) + total > clienteSel.limite_credito + 0.01
  );

  const puedeCobrar =
    carrito.length > 0 &&
    !cobrando &&
    !(modoPago === "transferencia" && transferenciaLimite == null) &&
    !(modoPago === "efectivo" && cambioInsuficiente) &&
    !(modoPago === "transferencia" && (tasaFaltante || referenciaFaltante)) &&
    !(modoPago === "credito" && (!clienteSel || limiteExcedido));

  function agregarAlCarrito(item) {
    const stock = Number(item.cantidad) || 0;
    setCarrito((prev) => {
      const existe = prev.find((p) => p.product_id === item.product_id);
      if (existe) {
        if (existe.cantidad >= stock) return prev;
        return prev.map((p) =>
          p.product_id === item.product_id
            ? { ...p, cantidad: Math.min(redondear(p.cantidad + 1), stock) }
            : p
        );
      }
      return [
        ...prev,
        {
          product_id: item.product_id,
          nombre: item.nombre,
          cantidad: Math.min(1, stock),
          precio_unitario: item.precio_venta ?? 0,
          stock,
          unidad_medida: item.unidad_medida ?? "",
        },
      ];
    });
  }

  function cambiarCantidad(id, delta) {
    setCantDraft((prev) => {
      const { [id]: _drop, ...resto } = prev;
      return resto;
    });
    setCarrito((prev) =>
      prev
        .map((p) => {
          if (p.product_id !== id) return p;
          const nueva = redondear(p.cantidad + delta);
          if (nueva <= 0) return null;
          if (nueva > p.stock) return p;
          return { ...p, cantidad: nueva };
        })
        .filter(Boolean)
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
      error(
        t("Stock insuficiente de '{nombre}': disponible {stock} {unidad}", {
          nombre: prod.nombre,
          stock: fmt2(prod.stock),
          unidad: prod.unidad_medida || "",
        })
      );
      return;
    }
    setCarrito((prev) =>
      prev.map((p) => (p.product_id === id ? { ...p, cantidad: n } : p))
    );
  }

  function quitarDelCarrito(id) {
    setCarrito((prev) => prev.filter((p) => p.product_id !== id));
  }

  function cobrar() {
    if (!puedeCobrar) {
      if (carrito.length === 0) error(t("La lista está vacía"));
      else if (modoPago === "transferencia" && transferenciaLimite == null)
        error(t("El cupo de transferencia aún no se obtuvo de la PC. Actualiza o configura el WiFi."));
      else if (modoPago === "efectivo" && cambioInsuficiente)
        error(t("El efectivo recibido es menor que el total"));
      else if (modoPago === "transferencia" && referenciaFaltante)
        error(t("La referencia del pago es obligatoria para este método"));
      else if (modoPago === "transferencia" && tasaFaltante)
        error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPago }));
      else if (modoPago === "credito" && !clienteSel)
        error(t("Selecciona el cliente del fiado"));
      else if (modoPago === "credito" && limiteExcedido)
        error(t("Esta venta supera el límite de crédito del cliente"));
      return;
    }
    if (modoPago === "credito") {
      setConfirmarFiado(true);
      return;
    }
    ejecutarCobro();
  }

  async function ejecutarCobro() {
    if (cobrandoRef.current) return;
    cobrandoRef.current = true;
    setCobrando(true);
    const esFiado = modoPago === "credito";
    const esTransferencia = modoPago === "transferencia";
    const cambioActual =
      !esFiado && modoPago === "efectivo" ? cambio : null;
    const recibidoActual =
      !esFiado && modoPago === "efectivo" ? efectivoNum : null;
    try {
      const items = carrito.map((p) => ({
        product_id: p.product_id,
        cantidad: p.cantidad,
      }));
      // Se captura antes del await: el usuario puede tocar el carrito o el
      // método mientras el backend responde y el comprobante debe reflejar
      // lo que realmente se cobró.
      const totalVenta = total;
      const transferenciaActual = esTransferencia ? transferenciaMonto : 0;
      const efectivoActual = esTransferencia
        ? efectivoResto
        : modoPago === "efectivo"
          ? totalVenta
          : 0;
      const forma = esFiado
        ? `${t("Fiado")} · ${clienteSel?.nombre || ""}`
        : esTransferencia
          ? `${t("Método:")} ${t(etiquetaMetodo(metodoPago) || "Transferencia")}`
          : t("Efectivo");
      const referencia = esTransferencia ? referenciaPago.trim() : "";
      const result = await invoke("crear_venta", {
        input: {
          items,
          dependiente: null,
          modo_pago: esFiado
            ? "credito"
            : esTransferencia && efectivoResto > 0.005
              ? "mixto"
              : esTransferencia
                ? "transferencia"
                : "efectivo",
          monto_transferencia: transferenciaActual,
          monto_efectivo: efectivoActual,
          cliente: esFiado ? clienteSel?.nombre ?? null : null,
          cliente_id: esFiado ? clienteSel?.id ?? null : null,
          metodo_pago: esTransferencia ? metodoPago : null,
          referencia_pago: esTransferencia ? referenciaPago.trim() || null : null,
        },
      });

      if (esFiado) {
        success(t("Venta a crédito registrada. Stock descontado. Cobrar después en la pestaña Crédito."));
      } else if (cambioActual !== null && cambioActual >= 0) {
        success(t("Venta registrada. Cambio: {cambio}", { cambio: `$${fmt2(cambioActual)}` }));
      } else {
        success(t("Venta registrada. Total: {monto}", { monto: `$${fmt2(totalVenta)}` }));
      }

      setComprobante({
        venta: result,
        forma,
        referencia,
        recibido: recibidoActual,
        cambio: cambioActual !== null && cambioActual >= 0 ? cambioActual : null,
      });

      setCarrito([]);
      setCantDraft({});
      setEfectivoRecibido("");
      setReferenciaPago("");
      setClienteId("");
      setConfirmarFiado(false);
      await cargar(true);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      cobrandoRef.current = false;
      setCobrando(false);
    }
  }

  const opcionesClientes = clientes.map((c) => ({
    value: String(c.id),
    label:
      c.limite_credito > 0
        ? `${c.nombre} · ${t("Límite:")} $${fmt2(c.limite_credito)}`
        : c.nombre,
  }));

  return (
    <div className="space-y-4 p-4">
      <PageHeader
        icon={ShoppingCart}
        title={t("Ventas")}
        subtitle={t("Busca un producto, tócalo para agregar y cobra.")}
        actions={
          <Button variant="outline" size="sm" icon={RefreshCw} onClick={() => cargar()} disabled={loading}>
            {t("Actualizar")}
          </Button>
        }
      />

      {/* ── Catálogo táctil ─────────────────────────────────────────── */}
      <div className="space-y-2">
        <div className="flex items-center gap-2 rounded-xl border border-surface-600 bg-surface-800 px-3 transition-colors focus-within:border-primary-500">
          <Search size={16} className="shrink-0 text-surface-500" />
          <input
            value={busqueda}
            onChange={(e) => setBusqueda(e.target.value)}
            placeholder={t("Buscar producto...")}
            className="w-full flex-1 border-none bg-transparent py-2.5 text-base text-surface-50 outline-none placeholder:text-surface-500"
          />
          {busqueda && (
            <button type="button" onClick={() => setBusqueda("")} className="p-1 text-surface-400" aria-label={t("Borrar búsqueda")}>
              <X size={16} />
            </button>
          )}
        </div>
        <div className="-mx-4 flex gap-2 overflow-x-auto px-4 pb-1">
          <button
            type="button"
            onClick={() => setFiltroCat("")}
            className={`shrink-0 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
              filtroCat === ""
                ? "border-primary-500 bg-primary-500/15 text-primary-300"
                : "border-surface-700 bg-surface-800/60 text-surface-400 active:bg-surface-700"
            }`}
          >
            {t("Todas")}
          </button>
          {categoriasVisibles.map((cat) => (
            <button
              key={cat}
              type="button"
              onClick={() => setFiltroCat(filtroCat === cat ? "" : cat)}
              className={`shrink-0 rounded-full border px-3 py-1 text-xs font-medium transition-colors ${
                filtroCat === cat
                  ? "border-primary-500 bg-primary-500/15 text-primary-300"
                  : "border-surface-700 bg-surface-800/60 text-surface-400 active:bg-surface-700"
              }`}
            >
              {cat}
            </button>
          ))}
        </div>
      </div>

      {loading ? (
        <div className="grid grid-cols-2 gap-3">
          {[1, 2, 3, 4, 5, 6].map((n) => (
            <div key={n} className="h-28 animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50" />
          ))}
        </div>
      ) : fallo ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={AlertCircle}
            title={t("No se pudo cargar el inventario")}
            message={fallo}
            action={
              <Button variant="secondary" size="sm" icon={RefreshCw} onClick={() => cargar()}>
                {t("Reintentar")}
              </Button>
            }
          />
        </div>
      ) : filtrados.length === 0 ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={ShoppingCart}
            title={busqueda || filtroCat ? t("Sin resultados") : t("No hay productos con stock")}
            message={busqueda || filtroCat ? t("No hay resultados para tu búsqueda") : undefined}
          />
        </div>
      ) : (
        <div className="grid grid-cols-2 gap-3">
          {filtrados.map((item) => {
            const enCarrito = carrito.find((p) => p.product_id === item.product_id);
            const poco = item.stock_minimo > 0 && item.cantidad <= item.stock_minimo;
            const foto = fotos.get(item.product_id);
            return (
              <button
                key={item.product_id}
                type="button"
                onClick={() => agregarAlCarrito(item)}
                className={`flex min-h-[108px] flex-col rounded-2xl border p-3 text-left transition-colors ${
                  enCarrito
                    ? "border-primary-500/60 bg-primary-500/10"
                    : "border-surface-700 bg-surface-800/40 active:bg-surface-700"
                }`}
              >
                <div className="flex items-start gap-2">
                  {foto && (
                    <img
                      src={foto}
                      alt=""
                      className="h-10 w-10 shrink-0 rounded-lg border border-surface-600 object-cover"
                    />
                  )}
                  <p className="line-clamp-2 text-sm font-semibold leading-snug text-surface-50">
                    {item.nombre}
                  </p>
                </div>
                <p className="mt-1 font-mono text-lg font-bold text-primary-400">
                  ${fmt2(item.precio_venta)}
                </p>
                <div className="mt-auto flex flex-wrap items-center gap-1 pt-2">
                  <span className="text-[11px] text-surface-400">
                    {t("Quedan: {n}", { n: fmt2(item.cantidad) })} {item.unidad_medida}
                  </span>
                  {poco && <Badge variant="danger" size="sm">{t("Poco")}</Badge>}
                  {enCarrito && (
                    <Badge variant="primary" size="sm">
                      {t("En lista: {n}", { n: fmt2(enCarrito.cantidad) })}
                    </Badge>
                  )}
                </div>
              </button>
            );
          })}
        </div>
      )}

      {/* ── Carrito ────────────────────────────────────────────────── */}
      <div className="rounded-2xl border border-surface-700 bg-surface-900/70 p-4 shadow-lg">
        <div className="mb-3 flex items-center justify-between gap-2">
          <h3 className="flex items-center gap-2 text-base font-bold text-surface-50">
            <ShoppingCart size={18} className="text-primary-500" /> {t("Lista de venta")}
          </h3>
          <Badge variant={carrito.length ? "primary" : "secondary"} size="sm">
            {t("{n} items", { n: carritoCount })}
          </Badge>
        </div>

        {carrito.length === 0 ? (
          <div className="px-3 py-6 text-center">
            <ShoppingCart className="mx-auto mb-2 h-8 w-8 text-surface-600" />
            <p className="font-medium text-surface-300">{t("La lista está vacía")}</p>
            <p className="mt-1 text-sm text-surface-500">{t("Toca un producto para agregarlo")}</p>
          </div>
        ) : (
          <div className="space-y-2">
            {carrito.map((p) => (
              <div key={p.product_id} className="rounded-xl border border-surface-700/60 bg-surface-800/40 p-3">
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium text-surface-100">{p.nombre}</p>
                    <p className="text-[11px] text-surface-500">
                      ${fmt2(p.precio_unitario)} · {t("Stock: {n} {unidad}", { n: fmt2(p.stock), unidad: p.unidad_medida })}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => quitarDelCarrito(p.product_id)}
                    className="p-1.5 text-danger-400"
                    aria-label={t("Quitar del carrito")}
                  >
                    <X size={16} />
                  </button>
                </div>
                <div className="mt-2 flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => cambiarCantidad(p.product_id, -1)}
                      aria-label={t("Reducir cantidad")}
                      className="flex h-10 w-10 items-center justify-center rounded-xl border border-surface-600 text-surface-200 active:bg-surface-700"
                    >
                      <Minus size={16} />
                    </button>
                    <input
                      value={cantDraft[p.product_id] !== undefined ? cantDraft[p.product_id] : p.cantidad}
                      onChange={(e) => setCantDraft((prev) => ({ ...prev, [p.product_id]: e.target.value }))}
                      onBlur={() => fijarCantidad(p.product_id)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          e.currentTarget.blur();
                        }
                      }}
                      inputMode="decimal"
                      className="w-16 rounded-lg border border-surface-600 bg-surface-800/60 py-1.5 text-center font-mono text-base text-surface-50 focus:border-primary-500 focus:outline-none"
                      aria-label={t("Cantidad")}
                    />
                    <button
                      type="button"
                      onClick={() => cambiarCantidad(p.product_id, 1)}
                      aria-label={t("Aumentar cantidad")}
                      className="flex h-10 w-10 items-center justify-center rounded-xl border border-surface-600 text-surface-200 active:bg-surface-700"
                    >
                      <Plus size={16} />
                    </button>
                  </div>
                  <p className="font-mono font-bold text-primary-400">
                    ${fmt2(a2((p.precio_unitario ?? 0) * (p.cantidad ?? 0)))}
                  </p>
                </div>
              </div>
            ))}
          </div>
        )}

        <div className="mt-3 flex items-end justify-between border-t border-surface-700 pt-3">
          <span className="text-sm font-medium text-surface-300">{t("Total a cobrar")}</span>
          <span className="font-mono text-2xl font-bold text-primary-400">${fmt2(total)}</span>
        </div>
      </div>

      {/* ── Cobro ─────────────────────────────────────────────────── */}
      <div className="space-y-3 rounded-2xl border border-surface-700 bg-surface-900/70 p-4 shadow-lg">
        <div className="grid grid-cols-3 gap-2">
          {[
            { id: "efectivo", icon: Banknote, label: t("Efectivo") },
            { id: "transferencia", icon: Smartphone, label: t("Transferencia") },
            { id: "credito", icon: CreditCardIcon, label: t("Fiado") },
          ].map(({ id, icon: Icon, label }) => (
            <button
              key={id}
              type="button"
              onClick={() => setModoPago(id)}
              className={`flex flex-col items-center gap-1 rounded-xl border px-2 py-2.5 text-xs font-medium transition-colors ${
                modoPago === id
                  ? "border-primary-500 bg-primary-500/15 text-primary-300"
                  : "border-surface-700 bg-surface-900/50 text-surface-400 active:bg-surface-700"
              }`}
            >
              <Icon size={18} />
              {label}
            </button>
          ))}
        </div>

        {modoPago === "efectivo" && (
          <div className="space-y-2 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="mb-1 block text-xs text-surface-400">{t("¿Con cuánto paga?")}</label>
                <input
                  type="number"
                  inputMode="decimal"
                  min="0"
                  step="0.01"
                  value={efectivoRecibido}
                  onChange={(e) => setEfectivoRecibido(e.target.value)}
                  placeholder={t("Ej: 500")}
                  className="w-full rounded-xl border border-surface-600 bg-surface-900 px-3 py-3 font-mono text-base text-surface-50 focus:outline-none focus:ring-2 focus:ring-primary-500"
                />
              </div>
              <div>
                <label className="mb-1 block text-xs text-surface-400">{t("Cambio")}</label>
                <div
                  className={`rounded-xl px-3 py-3 font-mono text-base font-bold ${
                    cambio === null
                      ? "border border-surface-700 bg-surface-900 text-surface-500"
                      : cambio < 0
                        ? "border border-danger-500/30 bg-danger-500/10 text-danger-400"
                        : "border border-success-500/30 bg-success-500/10 text-success-400"
                  }`}
                >
                  ${cambio === null ? "0.00" : fmt2(cambio)}
                </div>
              </div>
            </div>
            {cambioInsuficiente && (
              <p className="text-sm text-danger-400">
                {t("Falta dinero: {monto}", { monto: `$${fmt2(Math.abs(cambio || 0))}` })}
              </p>
            )}
          </div>
        )}

        {modoPago === "transferencia" && (
          <div className="space-y-3 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
            <div className="flex items-center justify-between text-sm">
              <span className="text-surface-400">{t("Monto a transferir")}</span>
              <span className="font-mono font-bold text-primary-400">${fmt2(transferenciaMonto)}</span>
            </div>
            {transferenciaLimite == null && (
              <p className="text-xs text-danger-400">
                {t("Cupo de transferencia no obtenido de la PC; cobro por transferencia bloqueado.")}
              </p>
            )}
            {efectivoResto > 0 && (
              <div className="flex items-center justify-between text-sm">
                <span className="text-surface-400">{t("Efectivo:")}</span>
                <span className="font-mono font-bold text-surface-50">${fmt2(efectivoResto)}</span>
              </div>
            )}
            <MetodoPagoElectronico
              metodo={metodoPago}
              onMetodo={setMetodoPago}
              referencia={referenciaPago}
              onReferencia={setReferenciaPago}
              monto={transferenciaMonto}
              configPagos={configPagos}
              configMoneda={configMoneda}
              limite={transferenciaLimite}
            />
          </div>
        )}

        {modoPago === "credito" && (
          <div className="space-y-2 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
            {clientes.length === 0 ? (
              <>
                <p className="text-sm text-surface-400">{t("Aún no hay clientes registrados")}</p>
                <p className="text-xs text-surface-500">{t("Crea clientes desde la pestaña Crédito.")}</p>
              </>
            ) : (
              <Select
                label={t("Cliente (obligatorio)")}
                value={clienteId}
                onChange={(e) => setClienteId(e.target.value)}
                placeholder={t("Selecciona un cliente")}
                options={opcionesClientes}
              />
            )}
            {clienteSel && (
              <div className="flex flex-wrap gap-x-3 gap-y-1 text-xs text-surface-400">
                <span>
                  {t("Saldo pendiente:")}{" "}
                  <span className="font-mono text-warning-400">${fmt2(clienteSel.saldo_pendiente)}</span>
                </span>
                {clienteSel.limite_credito > 0 && (
                  <span>
                    {t("Límite:")}{" "}
                    <span className="font-mono text-surface-300">${fmt2(clienteSel.limite_credito)}</span>
                  </span>
                )}
              </div>
            )}
            {limiteExcedido && (
              <p className="flex items-center gap-1 text-xs text-danger-400">
                <AlertCircle size={12} /> {t("Esta venta supera el límite de crédito del cliente")}
              </p>
            )}
            <p className="flex items-start gap-1.5 text-xs text-warning-400">
              <AlertCircle size={12} className="mt-0.5 shrink-0" />
              {t("Se descontará el stock ahora y se cobrará después en la pestaña Crédito.")}
            </p>
          </div>
        )}

        <Button
          onClick={cobrar}
          disabled={!puedeCobrar}
          isLoading={cobrando}
          icon={modoPago === "credito" ? CreditCardIcon : Banknote}
          className="w-full justify-center py-3.5 text-base font-bold"
        >
          {modoPago === "credito"
            ? t("Guardar como fiado")
            : t("Cobrar ${monto}", { monto: fmt2(total) })}
        </Button>
      </div>

      <ComprobanteModal
        isOpen={!!comprobante}
        onClose={() => setComprobante(null)}
        titulo={t("Comprobante de Venta")}
        negocio={businessName}
        folio={comprobante ? t("Venta #{id}", { id: comprobante.venta.sale.id }) : ""}
      >
        {comprobante && (
          <div className="space-y-3">
            <div className="space-y-0.5 text-center text-xs text-surface-400">
              <p>{comprobante.venta.sale.created_at}</p>
              {comprobante.forma && <p>{comprobante.forma}</p>}
              {comprobante.referencia && (
                <p>
                  {t("Referencia:")} <span className="font-mono">{comprobante.referencia}</span>
                </p>
              )}
              {comprobante.recibido !== null && (
                <p>{t("Recibido: {monto} MN", { monto: `$${fmt2(comprobante.recibido)}` })}</p>
              )}
              {comprobante.cambio !== null && (
                <p className="font-semibold text-success-400">
                  {t("Cambio: {cambio}", { cambio: `$${fmt2(comprobante.cambio)}` })}
                </p>
              )}
            </div>

            <div className="divide-y divide-surface-700/60 rounded-xl border border-surface-700">
              {comprobante.venta.items.map((item) => (
                <div key={item.id} className="flex items-center justify-between gap-2 p-2.5 text-sm">
                  <div className="min-w-0">
                    <p className="truncate text-surface-100">{item.nombre}</p>
                    <p className="font-mono text-[11px] text-surface-500">
                      {fmt2(item.cantidad)} × ${fmt2(item.precio_unitario)}
                    </p>
                  </div>
                  <p className="shrink-0 font-mono text-primary-400">${fmt2(item.subtotal)}</p>
                </div>
              ))}
            </div>

            <div className="flex items-center justify-between rounded-xl bg-surface-800/60 px-3 py-2">
              <span className="font-medium text-surface-200">{t("Total")}</span>
              <span className="font-mono text-xl font-bold text-primary-400">
                ${fmt2(comprobante.venta.sale.total)}
              </span>
            </div>
          </div>
        )}
      </ComprobanteModal>

      <ConfirmDialog
        isOpen={confirmarFiado}
        onClose={() => { if (!cobrando) setConfirmarFiado(false); }}
        onConfirm={ejecutarCobro}
        title={t("Confirmar fiado")}
        message={t(
          "Se descontará el stock ahora y quedará pendiente de cobro en Crédito. ¿Registrar fiado de {monto} a {cliente}?",
          { monto: `$${fmt2(total)}`, cliente: clienteSel?.nombre || "" }
        )}
        confirmText={t("Registrar fiado")}
        variant="info"
        isLoading={cobrando}
      />
    </div>
  );
}
