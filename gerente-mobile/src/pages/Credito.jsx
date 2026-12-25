import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Banknote,
  CheckCircle,
  ChevronDown,
  DollarSign,
  Edit,
  HandCoins,
  RefreshCw,
  Save,
  Smartphone,
  Trash2,
  User,
  UserPlus,
  Users,
  Wifi,
  X,
} from "lucide-react";
import {
  Badge,
  Button,
  CollapsibleSection,
  ConfirmDialog,
  EmptyState,
  Input,
  Modal,
  PageHeader,
} from "../components/ui";
import { useToast } from "../hooks/useToast";
import { useLang } from "../i18n";
import { useEspejoOps } from "../hooks/useEspejoOps";
import { encolarOp } from "../utils/ops";
import { a2, fmt2, parseNum } from "../utils/numbers";
import {
  etiquetaMetodo,
  monedaBase,
  monedaDeMetodo,
  tasaDeMetodo,
} from "../utils/pagos";
import ComprobanteModal from "./components/ComprobanteModal";
import MetodoPagoElectronico from "./components/MetodoPagoElectronico";

// Crédito móvil (Fase 1B): fiados pendientes con detalle, abonos parciales y
// gestión de clientes. El comprobante se muestra en pantalla; imprimir llega
// en la Fase 4.
export default function Credito() {
  const { success, error, warning } = useToast();
  const { t } = useLang();
  const sync = useEspejoOps();

  const [creditos, setCreditos] = useState([]);
  const [clientes, setClientes] = useState([]);
  const [loading, setLoading] = useState(true);
  const [fallo, setFallo] = useState(null);
  const [expandido, setExpandido] = useState(null);

  const [cobrando, setCobrando] = useState(null);
  const [montoAbono, setMontoAbono] = useState("");
  const [modoCobro, setModoCobro] = useState("efectivo");
  const [metodoCobro, setMetodoCobro] = useState("transferencia");
  const [referenciaCobro, setReferenciaCobro] = useState("");
  const [procesando, setProcesando] = useState(false);
  const [comprobante, setComprobante] = useState(null);
  // Abono aplicado localmente que no se pudo encolar para la PC: se ofrece
  // reintento en vez de dejar un abono fantasma sin rastro en la cola.
  const [opAbonoReintento, setOpAbonoReintento] = useState(null);

  const [configPagos, setConfigPagos] = useState({});
  const [configMoneda, setConfigMoneda] = useState({ moneda_base: "CUP" });
  const [businessName, setBusinessName] = useState("");

  const [showClientes, setShowClientes] = useState(false);
  const [formCliente, setFormCliente] = useState(null);
  const [guardandoCliente, setGuardandoCliente] = useState(false);
  const [eliminandoCliente, setEliminandoCliente] = useState(null);
  const [eliminandoCargando, setEliminandoCargando] = useState(false);

  // Fiados que vienen de la PC (espejo): se abonan encolando una op.
  const [cobrandoPc, setCobrandoPc] = useState(null);
  const [montoPc, setMontoPc] = useState("");
  const [modoPc, setModoPc] = useState("efectivo");
  const [metodoPc, setMetodoPc] = useState("transferencia");
  const [referenciaPc, setReferenciaPc] = useState("");
  const [procesandoPc, setProcesandoPc] = useState(false);

  // Secuencia de cargas: si se solapan (p. ej. la recarga tras cobrar y otra
  // acción), solo la última respuesta puede escribir el estado.
  const cargaSeq = useRef(0);
  // Guardas síncronas contra doble toque en los cobros (local y de la PC).
  const procesandoRef = useRef(false);
  const procesandoPcRef = useRef(false);

  const cargar = useCallback(async () => {
    const req = ++cargaSeq.current;
    setLoading(true);
    setFallo(null);
    try {
      const [data, lista] = await Promise.all([
        invoke("listar_ventas_credito"),
        invoke("listar_clientes").catch(() => []),
      ]);
      if (req !== cargaSeq.current) return;
      setCreditos(Array.isArray(data) ? data : []);
      setClientes(Array.isArray(lista) ? lista : []);
    } catch (e) {
      if (req !== cargaSeq.current) return;
      const msg = String(e?.message || e);
      setFallo(msg);
      error(msg);
    } finally {
      if (req === cargaSeq.current) setLoading(false);
    }
  }, [error]);

  useEffect(() => {
    cargar();
  }, [cargar]);

  useEffect(() => {
    invoke("get_business_name").then((v) => { if (v) setBusinessName(v); }).catch(() => {});
    invoke("obtener_config_pagos").then((v) => { if (v) setConfigPagos(v); }).catch(() => {});
    invoke("obtener_config_moneda").then((v) => { if (v) setConfigMoneda(v); }).catch(() => {});
  }, []);

  function restanteDe(venta) {
    return venta.restante ?? venta.total;
  }

  const totalPendiente = creditos.reduce((s, c) => s + restanteDe(c), 0);

  const esTransferencia = modoCobro === "transferencia";
  const abonoNum = a2(parseNum(montoAbono));
  const base = monedaBase(configMoneda);
  const monedaPago = monedaDeMetodo(metodoCobro, base);
  const tasa = tasaDeMetodo(metodoCobro, configMoneda);
  const requiereTasa = esTransferencia && abonoNum > 0.005 && monedaPago !== base;
  const tasaFaltante = requiereTasa && !(tasa > 0);
  const referenciaRequerida =
    esTransferencia && abonoNum > 0.005 && metodoCobro !== "transferencia";
  const referenciaFaltante = referenciaRequerida && !referenciaCobro.trim();

  function toggleExpand(id) {
    setExpandido((prev) => (prev === id ? null : id));
  }

  function iniciarCobro(venta) {
    const resta = restanteDe(venta);
    setExpandido(venta.id);
    setCobrando(venta);
    setMontoAbono(resta.toFixed(2));
    setModoCobro("efectivo");
    setMetodoCobro("transferencia");
    setReferenciaCobro("");
  }

  function cancelarCobro() {
    setCobrando(null);
    setReferenciaCobro("");
    setOpAbonoReintento(null);
  }

  async function confirmarAbono() {
    if (!cobrando || procesandoRef.current) return;
    // Se fija la venta: cancelar el panel durante el await no debe romper
    // el comprobante que se arma al volver del backend.
    const venta = cobrando;
    const restante = restanteDe(venta);
    const abono = a2(parseNum(montoAbono));
    if (!(abono > 0)) {
      error(t("El monto del abono debe ser mayor a 0"));
      return;
    }
    if (abono > restante + 0.01) {
      error(t("El abono no puede superar lo que resta por cobrar"));
      return;
    }
    const montoEfectivo = esTransferencia ? 0 : abono;
    const montoTransferencia = esTransferencia ? abono : 0;
    if (esTransferencia && referenciaFaltante) {
      error(t("La referencia del pago es obligatoria para este método"));
      return;
    }
    if (esTransferencia && tasaFaltante) {
      error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPago }));
      return;
    }

    procesandoRef.current = true;
    setProcesando(true);
    try {
      let opId;
      // 1. Primero se cobra en el teléfono. Solo si tiene éxito se encala la
      // operación para la PC: así no queda un abono fantasma si la app cae
      // entre ambos pasos.
      let res;
      try {
        res = await invoke("cobrar_venta_credito", {
          input: {
            sale_id: venta.id,
            modo_pago: esTransferencia ? "transferencia" : "efectivo",
            monto_transferencia: montoTransferencia,
            monto_efectivo: montoEfectivo,
            monto: abono,
            metodo_pago: esTransferencia ? metodoCobro : null,
            referencia_pago: esTransferencia ? referenciaCobro.trim() || null : null,
          },
        });
      } catch (e) {
        // Respaldo: descarta cualquier operación huérfana que pudiera quedar
        // en la cola de un intento previo.
        if (opId) {
          try {
            await invoke("descartar_op", { id: opId });
          } catch (e2) {
            warning(t("El cobro falló y no se pudo descartar la operación en cola: {error}", {
              error: String(e2?.message || e2).slice(0, 120),
            }));
          }
        }
        throw e;
      }
      const restanteNuevo = Number(res?.restante) || 0;
      if (restanteNuevo > 0.005) {
        success(t("Abono registrado. Restan ${monto}", { monto: fmt2(restanteNuevo) }));
      } else {
        success(t("Crédito cobrado correctamente"));
      }
      setComprobante({
        credito: venta,
        abono,
        modo: esTransferencia
          ? `${t("Método:")} ${t(etiquetaMetodo(metodoCobro) || "Transferencia")}`
          : t("Efectivo"),
        referencia: esTransferencia ? referenciaCobro.trim() : "",
        restante: restanteNuevo,
        fecha: new Date().toLocaleString(),
      });
      // 2. Encola la op para que la PC se enteré del abono.
      const datosOp = {
        sale_id: null,
        folio_local: String(venta.id),
        monto: abono,
        modo_pago: esTransferencia ? "transferencia" : "efectivo",
        monto_efectivo: montoEfectivo,
        monto_transferencia: montoTransferencia,
        metodo_pago: esTransferencia ? metodoCobro : null,
        referencia_pago: esTransferencia ? referenciaCobro.trim() || null : null,
      };
      try {
        opId = await encolarOp("abono", datosOp);
      } catch (e) {
        setOpAbonoReintento({ tipo: "abono", datos: datosOp });
        warning(t("El abono se aplicó, pero no se encoló para la PC. Reintenta el envío."));
        return; // panel abierto: el usuario ve el botón de reintento
      }
      cancelarCobro();
      await cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      procesandoRef.current = false;
      setProcesando(false);
    }
  }

  async function reintentarEncolarAbono() {
    if (!opAbonoReintento || procesandoRef.current) return;
    procesandoRef.current = true;
    setProcesando(true);
    try {
      await encolarOp(opAbonoReintento.tipo, opAbonoReintento.datos);
      setOpAbonoReintento(null);
      success(t("Abono encolado para la PC"));
      await sync.refrescar();
      cancelarCobro();
      await cargar();
    } catch (e) {
      error(t("No se pudo encolar el abono: {error}", {
        error: String(e?.message || e).slice(0, 120),
      }));
    } finally {
      procesandoRef.current = false;
      setProcesando(false);
    }
  }

  // ── Fiados de la PC (espejo) ────────────────────────────────────────
  function iniciarCobroPc(credito) {
    setCobrandoPc(credito);
    setMontoPc((Number(credito.restante) || 0).toFixed(2));
    setModoPc("efectivo");
    setMetodoPc("transferencia");
    setReferenciaPc("");
  }

  function cancelarCobroPc() {
    setCobrandoPc(null);
    setReferenciaPc("");
  }

  // Encola el abono del fiado de la PC y, si hay destino, lo envía de una vez
  // (enviarOps manda antes las ventas pendientes para que la PC conozca los
  // folios) y refresca el espejo con `/api/estado`.
  async function confirmarAbonoPc() {
    if (!cobrandoPc || procesandoPcRef.current) return;
    const credito = cobrandoPc;
    const abono = a2(parseNum(montoPc));
    if (!(abono > 0)) {
      error(t("El monto del abono debe ser mayor a 0"));
      return;
    }
    if (abono > restantePc + 0.01) {
      error(t("El abono no puede superar lo que resta por cobrar"));
      return;
    }
    // Mismas reglas que el abono local: referencia obligatoria para métodos
    // electrónicos que no son «transferencia» y tasa configurada si la moneda
    // del método no es la base.
    if (esTransferenciaPc && referenciaFaltantePc) {
      error(t("La referencia del pago es obligatoria para este método"));
      return;
    }
    if (esTransferenciaPc && tasaFaltantePc) {
      error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPc }));
      return;
    }
    procesandoPcRef.current = true;
    setProcesandoPc(true);
    try {
      await encolarOp("abono", {
        sale_id: credito.sale_id,
        folio_local: null,
        monto: abono,
        modo_pago: esTransferenciaPc ? "transferencia" : "efectivo",
        monto_efectivo: esTransferenciaPc ? 0 : abono,
        monto_transferencia: esTransferenciaPc ? abono : 0,
        metodo_pago: esTransferenciaPc ? metodoPc : null,
        referencia_pago: esTransferenciaPc ? referenciaPc.trim() || null : null,
      });
      success(t("Abono en cola para la PC"));
      cancelarCobroPc();
      if (sync.hayDestino) {
        await sync.enviarOps();
      } else {
        await sync.refrescar();
      }
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      procesandoPcRef.current = false;
      setProcesandoPc(false);
    }
  }

  // ── Clientes ────────────────────────────────────────────────────────
  function abrirNuevoCliente() {
    setFormCliente({ nombre: "", telefono: "", direccion: "", notas: "", limite_credito: "0" });
  }

  function abrirEditarCliente(cliente) {
    setFormCliente({
      id: cliente.id,
      nombre: cliente.nombre || "",
      telefono: cliente.telefono || "",
      direccion: cliente.direccion || "",
      notas: cliente.notas || "",
      limite_credito: String(cliente.limite_credito || 0),
    });
  }

  async function guardarCliente() {
    if (!formCliente) return;
    setGuardandoCliente(true);
    try {
      const payload = {
        nombre: formCliente.nombre.trim(),
        telefono: formCliente.telefono || "",
        direccion: formCliente.direccion || "",
        notas: formCliente.notas || "",
        limite_credito: a2(parseNum(formCliente.limite_credito)) || 0,
      };
      if (formCliente.id) {
        await invoke("editar_cliente", { id: formCliente.id, input: payload });
      } else {
        await invoke("crear_cliente", { input: payload });
        // La PC recibe los clientes nuevos por la cola (no hay op de edición).
        try {
          await encolarOp("cliente", {
            nombre: payload.nombre,
            telefono: payload.telefono.trim() || null,
            direccion: payload.direccion.trim() || null,
            notas: payload.notas.trim() || null,
            limite_credito: payload.limite_credito,
          });
        } catch (e) {
          warning(t("El cliente se guardó, pero no se pudo encolar para la PC: {error}", {
            error: String(e?.message || e).slice(0, 120),
          }));
        }
      }
      success(t("Cliente guardado correctamente"));
      setFormCliente(null);
      await cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardandoCliente(false);
    }
  }

  async function ejecutarEliminarCliente() {
    if (!eliminandoCliente) return;
    setEliminandoCargando(true);
    try {
      const msg = await invoke("eliminar_cliente", { id: eliminandoCliente.id });
      success(String(msg));
      setEliminandoCliente(null);
      await cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setEliminandoCargando(false);
    }
  }

  const creditosPc = Array.isArray(sync.datos.creditos) ? sync.datos.creditos : null;
  const restantePc =
    Number(cobrandoPc?.restante ?? (Number(cobrandoPc?.total ?? 0) - Number(cobrandoPc?.monto_pagado ?? 0))) || 0;
  const abonoPcNum = a2(parseNum(montoPc));
  const esTransferenciaPc = modoPc === "transferencia";
  const monedaPc = monedaDeMetodo(metodoPc, base);
  const tasaPc = tasaDeMetodo(metodoPc, configMoneda);
  const requiereTasaPc = esTransferenciaPc && abonoPcNum > 0.005 && monedaPc !== base;
  const tasaFaltantePc = requiereTasaPc && !(tasaPc > 0);
  const referenciaRequeridaPc =
    esTransferenciaPc && abonoPcNum > 0.005 && metodoPc !== "transferencia";
  const referenciaFaltantePc = referenciaRequeridaPc && !referenciaPc.trim();

  const restanteCobrando = cobrando ? restanteDe(cobrando) : 0;
  const puedeConfirmar =
    !!cobrando &&
    !procesando &&
    abonoNum > 0 &&
    abonoNum <= restanteCobrando + 0.01 &&
    !(esTransferencia && (tasaFaltante || referenciaFaltante));

  return (
    <div className="space-y-4 p-4">
      <PageHeader
        icon={HandCoins}
        title={t("Crédito")}
        subtitle={t("Fiados pendientes y abonos")}
        actions={
          <>
            <Button variant="outline" size="sm" icon={Users} onClick={() => setShowClientes(true)}>
              {t("Clientes")}
            </Button>
            <Button variant="outline" size="sm" icon={RefreshCw} onClick={cargar} disabled={loading}>
              {t("Actualizar")}
            </Button>
          </>
        }
      />

      {!loading && creditos.length > 0 && (
        <div className="flex items-center justify-between gap-3 rounded-2xl border border-warning-500/30 bg-warning-500/5 p-4">
          <div>
            <p className="text-[11px] font-semibold uppercase tracking-wider text-surface-500">
              {t("Por cobrar (fiado)")}
            </p>
            <p className="mt-0.5 text-xs text-surface-400">
              {t("{n} por cobrar", { n: creditos.length })}
            </p>
          </div>
          <p className="font-mono text-2xl font-bold text-warning-400 tabular-nums">
            ${fmt2(totalPendiente)}
          </p>
        </div>
      )}

      {loading ? (
        <div className="space-y-3">
          {[1, 2, 3].map((n) => (
            <div key={n} className="h-36 animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50" />
          ))}
        </div>
      ) : fallo ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={AlertTriangle}
            title={t("No se pudieron cargar los fiados")}
            message={fallo}
            action={
              <Button variant="secondary" size="sm" icon={RefreshCw} onClick={cargar}>
                {t("Reintentar")}
              </Button>
            }
          />
        </div>
      ) : creditos.length === 0 ? (
        <div className="rounded-2xl border border-surface-700 bg-surface-800/50">
          <EmptyState
            icon={HandCoins}
            title={t("No hay ventas a crédito pendientes")}
            message={t("Los fiados que registres en Ventas aparecerán aquí hasta que se cobren.")}
          />
        </div>
      ) : (
        <div className="space-y-3">
          {creditos.map((c) => {
            const restante = restanteDe(c);
            return (
              <article
                key={c.id}
                className="overflow-hidden rounded-2xl border border-surface-700 bg-surface-800/50"
              >
                <button
                  type="button"
                  onClick={() => toggleExpand(c.id)}
                  className="w-full p-4 text-left"
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="min-w-0">
                      <p className="flex items-center gap-1.5 truncate font-semibold text-surface-50">
                        <User size={14} className="shrink-0" />
                        {c.cliente || t("Sin nombre")}
                      </p>
                      <p className="mt-0.5 text-[11px] text-surface-500">
                        #{c.id} · {c.created_at}
                      </p>
                    </div>
                    <div className="flex shrink-0 items-center gap-1.5">
                      <Badge variant="warning" size="sm" dot>{t("Pendiente")}</Badge>
                      <ChevronDown
                        size={16}
                        className={`text-surface-500 transition-transform ${expandido === c.id ? "rotate-180" : ""}`}
                      />
                    </div>
                  </div>
                  <div className="mt-3 grid grid-cols-3 gap-2 text-center">
                    <div className="rounded-lg border border-surface-700 bg-surface-900/40 px-1 py-1.5">
                      <p className="text-[10px] text-surface-500">{t("Total")}</p>
                      <p className="font-mono text-xs font-semibold text-surface-100">${fmt2(c.total)}</p>
                    </div>
                    <div className="rounded-lg border border-surface-700 bg-surface-900/40 px-1 py-1.5">
                      <p className="text-[10px] text-surface-500">{t("Pagado")}</p>
                      <p className="font-mono text-xs font-semibold text-success-400">${fmt2(c.monto_pagado || 0)}</p>
                    </div>
                    <div className="rounded-lg border border-warning-500/30 bg-warning-500/5 px-1 py-1.5">
                      <p className="text-[10px] text-surface-500">{t("Resta")}</p>
                      <p className="font-mono text-xs font-semibold text-warning-400">${fmt2(restante)}</p>
                    </div>
                  </div>
                </button>

                <div className="flex items-center justify-between gap-2 border-t border-surface-700 px-4 py-2.5">
                  <span className="text-[11px] text-surface-500">{t("Cant:")} {(c.items || []).length}</span>
                  <Button
                    variant="primary"
                    size="sm"
                    icon={DollarSign}
                    onClick={() => iniciarCobro(c)}
                    disabled={!!cobrando}
                  >
                    {t("Cobrar")}
                  </Button>
                </div>

                {expandido === c.id && (
                  <div className="space-y-3 border-t border-surface-700 px-4 py-3">
                    {c.dependiente && (
                      <p className="flex items-center gap-2 text-xs text-surface-500">
                        <User size={12} /> {t("Dependiente: {nombre}", { nombre: c.dependiente })}
                      </p>
                    )}
                    <div className="space-y-1.5">
                      {(c.items || []).map((item) => (
                        <div key={item.id} className="flex items-center justify-between gap-2 text-sm">
                          <div className="min-w-0">
                            <p className="truncate text-surface-200">{item.nombre}</p>
                            <p className="font-mono text-[11px] text-surface-500">
                              {fmt2(item.cantidad)} × ${fmt2(item.precio_unitario)}
                            </p>
                          </div>
                          <p className="shrink-0 font-mono text-primary-400">${fmt2(item.subtotal)}</p>
                        </div>
                      ))}
                    </div>
                    <div>
                      <p className="mb-1 text-xs font-semibold uppercase tracking-wide text-surface-400">
                        {t("Abonos registrados")}
                      </p>
                      {(c.pagos || []).length === 0 ? (
                        <p className="text-xs text-surface-500">{t("Sin abonos registrados")}</p>
                      ) : (
                        <div className="space-y-1.5">
                          {c.pagos.map((p) => (
                            <div
                              key={p.id}
                              className="flex items-center justify-between gap-2 rounded-lg bg-surface-900/40 px-2 py-1.5 text-xs"
                            >
                              <div className="min-w-0">
                                <p className="text-surface-300">
                                  {p.metodo_pago && p.metodo_pago !== "efectivo"
                                    ? t(etiquetaMetodo(p.metodo_pago) || "Transferencia")
                                    : p.modo_pago === "efectivo"
                                      ? t("Efectivo")
                                      : t("Transferencia")}
                                </p>
                                <p className="truncate font-mono text-[10px] text-surface-500">
                                  {p.created_at}
                                  {p.referencia_pago ? ` · ${p.referencia_pago}` : ""}
                                </p>
                              </div>
                              <p className="shrink-0 font-mono font-semibold text-success-400">
                                ${fmt2(p.monto)}
                              </p>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                )}

                {cobrando?.id === c.id && (
                  <div className="space-y-3 border-t border-surface-700 bg-primary-500/5 p-4">
                    <div className="flex items-center justify-between">
                      <h4 className="text-sm font-semibold text-surface-50">
                        {t("Cobrar Crédito #")}{c.id}
                      </h4>
                      <button
                        type="button"
                        onClick={cancelarCobro}
                        className="p-1 text-surface-400"
                        aria-label={t("Cerrar")}
                      >
                        <X size={16} />
                      </button>
                    </div>

                    <div>
                      <label className="mb-1 block text-xs text-surface-400">{t("Monto del abono")}</label>
                      <div className="flex items-start gap-2">
                        <Input
                          type="number"
                          inputMode="decimal"
                          step="0.01"
                          min="0.01"
                          max={restanteCobrando}
                          value={montoAbono}
                          onChange={(e) => setMontoAbono(e.target.value)}
                        />
                        <Button
                          variant="outline"
                          onClick={() => setMontoAbono(restanteCobrando.toFixed(2))}
                        >
                          {t("Todo")}
                        </Button>
                      </div>
                      <p className="mt-1 text-xs text-surface-500">
                        {t("Puedes abonar una parte; el resto queda pendiente.")}
                      </p>
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                      <button
                        type="button"
                        onClick={() => setModoCobro("efectivo")}
                        className={`flex min-h-11 items-center justify-center gap-2 rounded-xl border text-sm font-medium transition-colors ${
                          modoCobro === "efectivo"
                            ? "border-primary-500 bg-primary-500/15 text-primary-300"
                            : "border-surface-700 bg-surface-900/50 text-surface-300 active:bg-surface-700"
                        }`}
                      >
                        <Banknote size={16} /> {t("Efectivo")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setModoCobro("transferencia")}
                        className={`flex min-h-11 items-center justify-center gap-2 rounded-xl border text-sm font-medium transition-colors ${
                          modoCobro === "transferencia"
                            ? "border-primary-500 bg-primary-500/15 text-primary-300"
                            : "border-surface-700 bg-surface-900/50 text-surface-300 active:bg-surface-700"
                        }`}
                      >
                        <Smartphone size={16} /> {t("Transferencia")}
                      </button>
                    </div>

                    {esTransferencia && (
                      <div className="space-y-2 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
                        <div className="flex items-center justify-between text-sm">
                          <span className="text-surface-400">{t("Monto a transferir")}</span>
                          <span className="font-mono font-bold text-primary-400">${fmt2(abonoNum)}</span>
                        </div>
                        <MetodoPagoElectronico
                          metodo={metodoCobro}
                          onMetodo={setMetodoCobro}
                          referencia={referenciaCobro}
                          onReferencia={setReferenciaCobro}
                          monto={abonoNum}
                          configPagos={configPagos}
                          configMoneda={configMoneda}
                        />
                      </div>
                    )}

                    {opAbonoReintento && (
                      <div className="rounded-xl border border-warning-500/30 bg-warning-500/5 p-3 mb-3">
                        <p className="text-[11px] text-warning-400">
                          {t("El abono se aplicó, pero no se guardó en la cola para la PC.")}
                        </p>
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={reintentarEncolarAbono}
                          disabled={procesando}
                          className="mt-1.5 w-full"
                        >
                          {t("Reintentar envío a la PC")}
                        </Button>
                      </div>
                    )}
                    <div className="flex gap-2">
                      <Button variant="secondary" onClick={cancelarCobro} className="flex-1">
                        {t("Cancelar")}
                      </Button>
                      <Button
                        variant="primary"
                        icon={CheckCircle}
                        onClick={confirmarAbono}
                        isLoading={procesando}
                        disabled={!puedeConfirmar || opAbonoReintento}
                        className="flex-1"
                      >
                        {abonoNum < restanteCobrando - 0.005
                          ? t("Registrar abono")
                          : t("Confirmar Cobro")}
                      </Button>
                    </div>
                  </div>
                )}
              </article>
            );
          })}
        </div>
      )}

      {/* ── Fiados de la PC (espejo) ──────────────────────────────── */}
      <CollapsibleSection
        title={t("Fiados de la PC")}
        icon={Wifi}
        defaultOpen={false}
        storageKey="credito-pc"
        contentClassName="p-4"
        badge={<Badge variant="secondary" size="sm">{creditosPc?.length ?? 0}</Badge>}
        action={
          <button
            type="button"
            onClick={() => sync.sincronizarEstado()}
            disabled={sync.sincronizando}
            aria-label={t("Actualizar desde la PC")}
            className="shrink-0 rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700 disabled:opacity-50"
          >
            <RefreshCw size={16} className={sync.sincronizando ? "animate-spin" : ""} />
          </button>
        }
      >
        <div className="space-y-3">
          {creditosPc === null ? (
            <p className="text-sm text-surface-500">
              {t("Aún no hay datos de la PC: actualiza con el botón de refresco.")}
            </p>
          ) : creditosPc.length === 0 ? (
            <p className="text-sm text-surface-500">{t("No hay fiados pendientes en la PC.")}</p>
          ) : (
            creditosPc.map((c) => {
              const idPc = c.sale_id ?? c.id;
              const restantePcItem =
                Number(c.restante ?? (Number(c.total ?? 0) - Number(c.monto_pagado ?? 0))) || 0;
              const itemsPc = Array.isArray(c.items) ? c.items : [];
              // Sin identificador de venta ni resto calculable no hay panel de abono confiable.
              if (!idPc || !Number.isFinite(Number(c.restante ?? 0)) && !Number.isFinite(Number(c.total ?? 0))) {
                return null;
              }
              return (
                <article
                  key={idPc}
                  className="overflow-hidden rounded-2xl border border-surface-700 bg-surface-800/50"
                >
                  <div className="p-4">
                    <div className="flex items-start justify-between gap-3">
                      <div className="min-w-0">
                        <p className="flex items-center gap-1.5 truncate font-semibold text-surface-50">
                          <User size={14} className="shrink-0" />
                          {c.cliente || t("Sin nombre")}
                        </p>
                        <p className="mt-0.5 text-[11px] text-surface-500">
                          #{idPc} · {c.created_at}
                        </p>
                      </div>
                      <Badge variant="warning" size="sm" dot>{t("Pendiente")}</Badge>
                    </div>

                    <div className="mt-3 grid grid-cols-3 gap-2 text-center">
                      <div className="rounded-lg border border-surface-700 bg-surface-900/40 px-1 py-1.5">
                        <p className="text-[10px] text-surface-500">{t("Total")}</p>
                        <p className="font-mono text-xs font-semibold text-surface-100">${fmt2(c.total)}</p>
                      </div>
                      <div className="rounded-lg border border-surface-700 bg-surface-900/40 px-1 py-1.5">
                        <p className="text-[10px] text-surface-500">{t("Pagado")}</p>
                        <p className="font-mono text-xs font-semibold text-success-400">${fmt2(c.monto_pagado || 0)}</p>
                      </div>
                      <div className="rounded-lg border border-warning-500/30 bg-warning-500/5 px-1 py-1.5">
                        <p className="text-[10px] text-surface-500">{t("Resta")}</p>
                        <p className="font-mono text-xs font-semibold text-warning-400">${fmt2(restantePcItem)}</p>
                      </div>
                    </div>

                    {itemsPc.length > 0 && (
                      <div className="mt-3 space-y-1.5">
                        {itemsPc.map((item, i) => (
                          <div key={i} className="flex items-center justify-between gap-2 text-sm">
                          <div className="min-w-0">
                            <p className="truncate text-surface-200">{item.nombre}</p>
                            <p className="font-mono text-[11px] text-surface-500">
                              {fmt2(item.cantidad)} × ${fmt2(item.precio_unitario)}
                            </p>
                          </div>
                          <p className="shrink-0 font-mono text-primary-400">${fmt2(item.subtotal)}</p>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-surface-700 px-4 py-2.5">
                  <span className="text-[11px] text-surface-500">
                    {t("Pagado")}: ${fmt2(c.monto_pagado || 0)}
                  </span>
                  <Button
                    variant="primary"
                    size="sm"
                    icon={DollarSign}
                    onClick={() => iniciarCobroPc(c)}
                    disabled={!!cobrandoPc || procesandoPc}
                  >
                    {t("Abonar")}
                  </Button>
                </div>

                {cobrandoPc?.sale_id === idPc && (
                  <div className="space-y-3 border-t border-surface-700 bg-primary-500/5 p-4">
                    <div className="flex items-center justify-between">
                      <h4 className="text-sm font-semibold text-surface-50">{t("Abonar en la PC")}</h4>
                      <button
                        type="button"
                        onClick={cancelarCobroPc}
                        className="p-1 text-surface-400"
                        aria-label={t("Cerrar")}
                      >
                        <X size={16} />
                      </button>
                    </div>

                    <div>
                      <label className="mb-1 block text-xs text-surface-400">{t("Monto del abono")}</label>
                      <div className="flex items-start gap-2">
                        <Input
                          type="number"
                          inputMode="decimal"
                          step="0.01"
                          min="0.01"
                          max={restantePc}
                          value={montoPc}
                          onChange={(e) => setMontoPc(e.target.value)}
                        />
                        <Button variant="outline" onClick={() => setMontoPc(restantePc.toFixed(2))}>
                          {t("Todo")}
                        </Button>
                      </div>
                    </div>

                    <div className="grid grid-cols-2 gap-2">
                      <button
                        type="button"
                        onClick={() => setModoPc("efectivo")}
                        className={`flex min-h-11 items-center justify-center gap-2 rounded-xl border text-sm font-medium transition-colors ${
                          modoPc === "efectivo"
                            ? "border-primary-500 bg-primary-500/15 text-primary-300"
                            : "border-surface-700 bg-surface-900/50 text-surface-300 active:bg-surface-700"
                        }`}
                      >
                        <Banknote size={16} /> {t("Efectivo")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setModoPc("transferencia")}
                        className={`flex min-h-11 items-center justify-center gap-2 rounded-xl border text-sm font-medium transition-colors ${
                          modoPc === "transferencia"
                            ? "border-primary-500 bg-primary-500/15 text-primary-300"
                            : "border-surface-700 bg-surface-900/50 text-surface-300 active:bg-surface-700"
                        }`}
                      >
                        <Smartphone size={16} /> {t("Transferencia")}
                      </button>
                    </div>

                    {esTransferenciaPc && (
                      <div className="space-y-2 rounded-xl border border-surface-700 bg-surface-800/40 p-3">
                        <div className="flex items-center justify-between text-sm">
                          <span className="text-surface-400">{t("Monto a transferir")}</span>
                          <span className="font-mono font-bold text-primary-400">${fmt2(abonoPcNum)}</span>
                        </div>
                        <MetodoPagoElectronico
                          metodo={metodoPc}
                          onMetodo={setMetodoPc}
                          referencia={referenciaPc}
                          onReferencia={setReferenciaPc}
                          monto={abonoPcNum}
                          configPagos={configPagos}
                          configMoneda={configMoneda}
                        />
                      </div>
                    )}

                    <div className="flex gap-2">
                      <Button variant="secondary" onClick={cancelarCobroPc} className="flex-1">
                        {t("Cancelar")}
                      </Button>
                      <Button
                        variant="primary"
                        icon={CheckCircle}
                        onClick={confirmarAbonoPc}
                        isLoading={procesandoPc}
                        disabled={
                          !(abonoPcNum > 0) ||
                          abonoPcNum > restantePc + 0.01 ||
                          tasaFaltantePc ||
                          referenciaFaltantePc ||
                          procesandoPc
                        }
                        className="flex-1"
                      >
                        {t("Registrar abono")}
                      </Button>
                    </div>
                  </div>
                )}
              </article>
            );
          })
            )}
        </div>
      </CollapsibleSection>

      {/* ── Clientes ─────────────────────────────────────────────── */}
      <Modal
        isOpen={showClientes}
        onClose={() => setShowClientes(false)}
        title={t("Clientes")}
        size="lg"
      >
        <div className="space-y-3">
          <div className="flex items-center justify-between gap-2">
            <p className="text-sm text-surface-400">
              {t("Clientes registrados y su saldo pendiente")}
            </p>
            <Button variant="primary" size="sm" icon={UserPlus} onClick={abrirNuevoCliente}>
              {t("Nuevo cliente")}
            </Button>
          </div>
          <p className="text-[11px] text-warning-400">
            {t("Editar y eliminar clientes solo afecta este teléfono: si la PC eliminó al cliente, no vuelve al sincronizar.")}
          </p>
          {clientes.length === 0 ? (
            <p className="py-6 text-center text-sm text-surface-500">
              {t("Aún no hay clientes registrados")}
            </p>
          ) : (
            <div className="space-y-2">
              {clientes.map((cli) => (
                <div
                  key={cli.id}
                  className="flex items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-800/50 p-3"
                >
                  <div className="min-w-0">
                    <p className="truncate font-medium text-surface-100">{cli.nombre}</p>
                    <p className="mt-0.5 truncate text-[11px] text-surface-500">
                      {[cli.telefono, cli.direccion].filter(Boolean).join(" · ") || t("Sin datos de contacto")}
                    </p>
                    {cli.limite_credito > 0 && (
                      <p className="text-[11px] text-surface-500">
                        {t("Límite: ${monto}", { monto: fmt2(cli.limite_credito) })}
                      </p>
                    )}
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <div className="mr-1 text-right">
                      <p className={`font-mono text-sm font-semibold ${cli.saldo_pendiente > 0.005 ? "text-warning-400" : "text-surface-500"}`}>
                        ${fmt2(cli.saldo_pendiente)}
                      </p>
                      <p className="text-[10px] text-surface-500">{t("pendiente")}</p>
                    </div>
                    <Button variant="ghost" size="icon" onClick={() => abrirEditarCliente(cli)} aria-label={t("Editar")}>
                      <Edit size={14} />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      className="text-danger-500"
                      onClick={() => setEliminandoCliente(cli)}
                      aria-label={t("Eliminar")}
                    >
                      <Trash2 size={14} />
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </Modal>

      <Modal
        isOpen={!!formCliente}
        onClose={() => { if (!guardandoCliente) setFormCliente(null); }}
        title={formCliente?.id ? t("Editar cliente") : t("Nuevo cliente")}
        size="sm"
      >
        {formCliente && (
          <div className="space-y-3">
            <Input
              label={t("Nombre")}
              value={formCliente.nombre}
              onChange={(e) => setFormCliente({ ...formCliente, nombre: e.target.value })}
              placeholder={t("Ej: María Pérez")}
            />
            <Input
              label={t("Teléfono (WhatsApp)")}
              value={formCliente.telefono}
              onChange={(e) => setFormCliente({ ...formCliente, telefono: e.target.value })}
              placeholder={t("Ej: 55512345")}
            />
            <Input
              label={t("Dirección")}
              value={formCliente.direccion}
              onChange={(e) => setFormCliente({ ...formCliente, direccion: e.target.value })}
            />
            <Input
              label={t("Límite de crédito ($, 0 = sin límite)")}
              type="number"
              inputMode="decimal"
              step="0.01"
              min="0"
              value={formCliente.limite_credito}
              onChange={(e) => setFormCliente({ ...formCliente, limite_credito: e.target.value })}
            />
            <Input
              label={t("Notas")}
              value={formCliente.notas}
              onChange={(e) => setFormCliente({ ...formCliente, notas: e.target.value })}
            />
            <div className="flex gap-2 pt-2">
              <Button
                variant="secondary"
                onClick={() => setFormCliente(null)}
                disabled={guardandoCliente}
                className="flex-1"
              >
                {t("Cancelar")}
              </Button>
              <Button
                variant="primary"
                icon={Save}
                onClick={guardarCliente}
                isLoading={guardandoCliente}
                disabled={!formCliente.nombre.trim()}
                className="flex-1"
              >
                {t("Guardar")}
              </Button>
            </div>
          </div>
        )}
      </Modal>

      <ConfirmDialog
        isOpen={!!eliminandoCliente}
        onClose={() => { if (!eliminandoCargando) setEliminandoCliente(null); }}
        onConfirm={ejecutarEliminarCliente}
        title={t("Eliminar cliente")}
        message={
          eliminandoCliente
            ? t("¿Eliminar a {nombre}? Si tiene ventas asociadas solo se desactivará y conservará su historial.", {
                nombre: eliminandoCliente.nombre,
              })
            : ""
        }
        confirmText={t("Eliminar")}
        isLoading={eliminandoCargando}
      />

      <ComprobanteModal
        isOpen={!!comprobante}
        onClose={() => setComprobante(null)}
        titulo={t("Comprobante de abono")}
        negocio={businessName}
        folio={comprobante ? t("Abono de crédito #{id}", { id: comprobante.credito.id }) : ""}
      >
        {comprobante && (
          <div className="space-y-3">
            <div className="space-y-0.5 text-center text-xs text-surface-400">
              <p>{comprobante.fecha}</p>
              <p>{t("Cliente: {nombre}", { nombre: comprobante.credito.cliente || t("Sin nombre") })}</p>
              <p>{comprobante.modo}</p>
              {comprobante.referencia && (
                <p>
                  {t("Referencia:")} <span className="font-mono">{comprobante.referencia}</span>
                </p>
              )}
            </div>
            <div className="grid grid-cols-3 gap-2 text-center">
              <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-2">
                <p className="text-[10px] text-surface-500">{t("Total")}</p>
                <p className="font-mono text-sm font-semibold text-surface-100">${fmt2(comprobante.credito.total)}</p>
              </div>
              <div className="rounded-xl border border-success-500/30 bg-success-500/5 p-2">
                <p className="text-[10px] text-surface-500">{t("Abonado")}</p>
                <p className="font-mono text-sm font-semibold text-success-400">${fmt2(comprobante.abono)}</p>
              </div>
              <div className="rounded-xl border border-warning-500/30 bg-warning-500/5 p-2">
                <p className="text-[10px] text-surface-500">{t("Resta")}</p>
                <p className="font-mono text-sm font-semibold text-warning-400">${fmt2(comprobante.restante)}</p>
              </div>
            </div>
          </div>
        )}
      </ComprobanteModal>
    </div>
  );
}
