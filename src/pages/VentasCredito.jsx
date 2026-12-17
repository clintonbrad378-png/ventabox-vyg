import { useState, useEffect, useCallback } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CreditCard, RefreshCw, DollarSign, AlertCircle, CheckCircle, Clock, User, ChevronDown, ChevronUp, Banknote, Smartphone, Edit, X, Plus, Minus, Save, RotateCcw, Trash2, AlertTriangle, Users, MessageCircle, UserPlus } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { useAuth } from "../context/AuthContext";
import { fmt2, a2 } from "../utils/numbers";
import {
  METODOS_ELECTRONICOS,
  etiquetaMetodo,
  monedaBase,
  monedaDeMetodo,
  tasaDeMetodo,
  comisionPct,
} from "../utils/pagos";
import { Button, SectionCard, Badge, Modal, Input, ConfirmDialog } from "../components/ui";
import { applyTicketPage } from "../utils/print";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../components/ui/Table";

function safeFileSrc(path) {
  if (!path) return "";
  try { return convertFileSrc(path); } catch { return ""; }
}

export default function VentasCredito() {
  const { success, error } = useToast();
  const { t, lang } = useLang();
  const { modo } = useAuth();
  const [creditos, setCreditos] = useState([]);
  const [loading, setLoading] = useState(true);
  const [expandido, setExpandido] = useState(null);
  const [cobrando, setCobrando] = useState(null);
  const [modoPagoCobro, setModoPagoCobro] = useState("efectivo");
  const [metodoPagoCobro, setMetodoPagoCobro] = useState("transferencia");
  const [referenciaCobro, setReferenciaCobro] = useState("");
  const [configPagos, setConfigPagos] = useState({});
  const [configMoneda, setConfigMoneda] = useState({ moneda_base: "CUP", tasa_usd: 0, tasa_mlc: 0, tasa_eur: 0 });
  const [montoEfectivo, setMontoEfectivo] = useState("");
  const [montoTransferencia, setMontoTransferencia] = useState("");
  const [pagoRecibido, setPagoRecibido] = useState(false);
  const [businessName, setBusinessName] = useState("VentaBox Inventario");
  const [transferenciaLimite, setTransferenciaLimite] = useState(1500);
  const [tarjetaCodigo, setTarjetaCodigo] = useState("");
  const [qrImagePath, setQrImagePath] = useState(null);
  const [showQrModal, setShowQrModal] = useState(false);
  const [editando, setEditando] = useState(null);
  const [itemsEdit, setItemsEdit] = useState([]);
  const [cancelando, setCancelando] = useState(null);
  const [montoAbono, setMontoAbono] = useState("");
  const [clientes, setClientes] = useState([]);
  const [showClientes, setShowClientes] = useState(false);
  const [clienteForm, setClienteForm] = useState(null);
  const [guardandoCliente, setGuardandoCliente] = useState(false);
  const [eliminandoCliente, setEliminandoCliente] = useState(null);
  const [eliminandoCargando, setEliminandoCargando] = useState(false);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const [data, listaClientes] = await Promise.all([
        invoke("listar_ventas_credito"),
        invoke("listar_clientes").catch(() => []),
      ]);
      setCreditos(data);
      setClientes(listaClientes || []);
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  useEffect(() => {
    invoke("get_business_name").then(v => { if (v) setBusinessName(v); }).catch(() => {});
    invoke("get_transferencia_limite").then(v => setTransferenciaLimite(v)).catch(() => {});
    invoke("get_tarjeta_codigo").then(v => { if (v) setTarjetaCodigo(v); }).catch(() => {});
    invoke("get_qr_image").then(path => { if (path) setQrImagePath(path); }).catch(() => {});
    invoke("obtener_config_pagos").then(v => { if (v) setConfigPagos(v); }).catch(() => {});
    invoke("obtener_config_moneda").then(v => { if (v) setConfigMoneda(v); }).catch(() => {});
  }, []);

  const monedaBaseCobro = monedaBase(configMoneda);
  const esCobroElectronico = modoPagoCobro !== "efectivo";
  const monedaPagoCobro = esCobroElectronico ? monedaDeMetodo(metodoPagoCobro, monedaBaseCobro) : monedaBaseCobro;
  const tasaPagoCobro = esCobroElectronico ? tasaDeMetodo(metodoPagoCobro, configMoneda) : 1;
  const montoTransfCobro = parseFloat(montoTransferencia) || 0;
  const requiereTasaCobro = esCobroElectronico && montoTransfCobro > 0.005 && monedaPagoCobro !== monedaBaseCobro;
  const tasaFaltanteCobro = requiereTasaCobro && !(tasaPagoCobro > 0);
  const montoExtranjeroCobro = esCobroElectronico && tasaPagoCobro > 0 ? a2(montoTransfCobro / tasaPagoCobro) : 0;
  const comisionPctCobro = esCobroElectronico ? comisionPct(configPagos, metodoPagoCobro) : 0;
  const comisionEstimadaCobro = esCobroElectronico ? a2(montoTransfCobro * comisionPctCobro / 100) : 0;
  const referenciaRequeridaCobro = esCobroElectronico && montoTransfCobro > 0.005 && metodoPagoCobro !== "transferencia";
  const referenciaFaltanteCobro = referenciaRequeridaCobro && !referenciaCobro.trim();

  const handlePrint = () => {
    applyTicketPage();
    setTimeout(() => window.print(), 100);
  };

  function toggleExpand(id) {
    setExpandido(prev => prev === id ? null : id);
  }

  function restanteDe(venta) {
    return venta.restante ?? venta.total;
  }

  function iniciarCobro(venta) {
    const resta = restanteDe(venta);
    setCobrando(venta);
    setModoPagoCobro("efectivo");
    setMetodoPagoCobro("transferencia");
    setReferenciaCobro("");
    setMontoAbono(resta.toFixed(2));
    setMontoEfectivo(resta.toFixed(2));
    setMontoTransferencia("0.00");
    setPagoRecibido(false);
  }

  function cancelarCobro() {
    setCobrando(null);
    setPagoRecibido(false);
    setReferenciaCobro("");
    setShowQrModal(false);
  }

  function calcularPago(abono) {
    const monto = abono !== undefined ? abono : (parseFloat(montoAbono) || 0);
    if (modoPagoCobro === "efectivo") {
      setMontoEfectivo(monto.toFixed(2));
      setMontoTransferencia("0.00");
    } else if (modoPagoCobro === "transferencia") {
      setMontoEfectivo("0.00");
      setMontoTransferencia(monto.toFixed(2));
    } else if (modoPagoCobro === "mixto") {
      if (metodoPagoCobro === "mlc" || metodoPagoCobro === "zelle" || monto <= transferenciaLimite) {
        setMontoTransferencia(monto.toFixed(2));
        setMontoEfectivo("0.00");
      } else {
        setMontoTransferencia(transferenciaLimite.toFixed(2));
        setMontoEfectivo((monto - transferenciaLimite).toFixed(2));
      }
    }
  }

  function cambiarMontoAbono(valor) {
    setMontoAbono(valor);
    calcularPago(parseFloat(valor) || 0);
  }

  useEffect(() => { calcularPago(); }, [modoPagoCobro, metodoPagoCobro, cobrando, transferenciaLimite]);

  async function confirmarCobro() {
    if (!cobrando) return;
    if (modoPagoCobro === "mixto" && !pagoRecibido) {
      error(t("Confirma que recibiste el pago antes de cobrar"));
      return;
    }
    const mEfectivo = parseFloat(montoEfectivo) || 0;
    const mTransf = parseFloat(montoTransferencia) || 0;
    const abono = parseFloat(montoAbono) || 0;
    const restante = restanteDe(cobrando);

    if (!(abono > 0)) {
      error(t("El monto del abono debe ser mayor a 0"));
      return;
    }
    if (abono > restante + 0.01) {
      error(t("El abono no puede superar lo que resta por cobrar"));
      return;
    }
    if (modoPagoCobro === "efectivo" && Math.abs(mEfectivo - abono) > 0.01) {
      error(t("El monto en efectivo no coincide con el abono"));
      return;
    }
    if (modoPagoCobro === "transferencia" && Math.abs(mTransf - abono) > 0.01) {
      error(t("El monto de transferencia no coincide con el abono"));
      return;
    }
    if (modoPagoCobro === "mixto" && Math.abs((mEfectivo + mTransf) - abono) > 0.01) {
      error(t("La suma de los montos no coincide con el abono"));
      return;
    }
    if (esCobroElectronico && mTransf > 0.005 && metodoPagoCobro !== "transferencia" && !referenciaCobro.trim()) {
      error(t("La referencia del pago es obligatoria para este método"));
      return;
    }
    if (esCobroElectronico && mTransf > 0.005 && monedaPagoCobro !== monedaBaseCobro && !(tasaPagoCobro > 0)) {
      error(t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPagoCobro }));
      return;
    }

    try {
      const resultado = await invoke("cobrar_venta_credito", {
        input: {
          sale_id: cobrando.id,
          modo_pago: modoPagoCobro,
          monto_transferencia: mTransf,
          monto_efectivo: mEfectivo,
          monto: abono,
          metodo_pago: esCobroElectronico && mTransf > 0.005 ? metodoPagoCobro : null,
          referencia_pago: esCobroElectronico && mTransf > 0.005 ? (referenciaCobro.trim() || null) : null,
        }
      });
      if ((resultado?.restante ?? 0) > 0.005) {
        success(t("Abono registrado. Restan ${monto}", { monto: resultado.restante.toFixed(2) }));
      } else {
        success(t("Crédito cobrado correctamente"));
      }
      cancelarCobro();
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  async function enviarRecordatorio(venta) {
    let digitos = (venta.telefono || "").replace(/[^0-9]/g, "");
    if (!digitos) {
      error(t("El cliente no tiene teléfono registrado"));
      return;
    }
    if (digitos.length === 8) digitos = `53${digitos}`;
    const restante = restanteDe(venta);
    const texto = t("Hola {cliente}, te recordamos tu saldo pendiente en {negocio}: ${monto} (venta #{id}). Gracias.", {
      cliente: venta.cliente || "",
      negocio: businessName,
      monto: restante.toFixed(2),
      id: venta.id,
    });
    const url = `https://wa.me/${digitos}?text=${encodeURIComponent(texto)}`;
    try {
      await openUrl(url);
    } catch (e) {
      error(String(e));
    }
  }

  function abrirNuevoCliente() {
    setClienteForm({ nombre: "", telefono: "", direccion: "", notas: "", limite_credito: "0" });
  }

  function abrirEditarCliente(cliente) {
    setClienteForm({
      id: cliente.id,
      nombre: cliente.nombre || "",
      telefono: cliente.telefono || "",
      direccion: cliente.direccion || "",
      notas: cliente.notas || "",
      limite_credito: String(cliente.limite_credito || 0),
    });
  }

  async function guardarCliente() {
    if (!clienteForm) return;
    setGuardandoCliente(true);
    try {
      const payload = {
        nombre: clienteForm.nombre,
        telefono: clienteForm.telefono || "",
        direccion: clienteForm.direccion || "",
        notas: clienteForm.notas || "",
        limite_credito: parseFloat(clienteForm.limite_credito) || 0,
      };
      if (clienteForm.id) {
        await invoke("editar_cliente", { id: clienteForm.id, input: payload });
      } else {
        await invoke("crear_cliente", { input: payload });
      }
      success(t("Cliente guardado correctamente"));
      setClienteForm(null);
      cargar();
    } catch (e) {
      error(String(e));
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
      cargar();
    } catch (e) {
      error(String(e));
    } finally {
      setEliminandoCargando(false);
    }
  }

  function confirmarCancelar(venta) {
    setCancelando(venta);
  }

  function cancelarCancelacion() {
    setCancelando(null);
  }

  async function ejecutarCancelacion() {
    if (!cancelando) return;
    try {
      await invoke("cancelar_venta_credito", { saleId: cancelando.id });
      success(t("Venta a crédito cancelada y stock restaurado"));
      cancelarCancelacion();
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  function iniciarEdicion(venta) {
    setEditando(venta);
    setItemsEdit(venta.items.map(item => ({
      product_id: item.product_id,
      cantidad: item.cantidad,
      nombre: item.nombre,
      precio_unitario: item.precio_unitario,
    })));
  }

  function cancelarEdicion() {
    setEditando(null);
    setItemsEdit([]);
  }

  function cambiarCantidadEdit(product_id, delta) {
    setItemsEdit(prev => prev.map(item => {
      if (item.product_id !== product_id) return item;
      const nueva = Math.max(0.01, (item.cantidad || 0) + delta);
      return { ...item, cantidad: parseFloat(nueva.toFixed(2)) };
    }));
  }

  function fijarCantidadEdit(product_id, valor) {
    const n = parseFloat(valor);
    if (isNaN(n) || n <= 0) return;
    setItemsEdit(prev => prev.map(item =>
      item.product_id === product_id ? { ...item, cantidad: n } : item
    ));
  }

  function eliminarItemEdit(product_id) {
    setItemsEdit(prev => prev.filter(item => item.product_id !== product_id));
  }

  async function guardarEdicion() {
    if (!editando || itemsEdit.length === 0) {
      error(t("Debe haber al menos un producto"));
      return;
    }
    try {
      const items = itemsEdit.map(item => ({
        product_id: item.product_id,
        cantidad: item.cantidad,
      }));
      await invoke("editar_venta_credito", {
        input: {
          sale_id: editando.id,
          items,
        }
      });
      success(t("Venta a crédito actualizada"));
      cancelarEdicion();
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  const estadoColor = {
    pendiente: { bg: "bg-warning-500/20", text: "text-warning-400", icon: Clock, label: t("Pendiente") },
    completada: { bg: "bg-success-500/20", text: "text-success-400", icon: CheckCircle, label: t("Completada") },
  };

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <CreditCard size={22} strokeWidth={1.5} className="text-warning-500" />
            {t("Ventas a Crédito")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Ventas pendientes de cobro - Stock ya descontado")}</p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Button variant="outline" icon={Users} onClick={() => setShowClientes(true)}>
            {t("Clientes")}
          </Button>
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
        </div>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto">
        {loading ? (
          <div className="space-y-4">
            {[1,2,3].map(i => (
              <div key={i} className="animate-pulse rounded-2xl border border-surface-700 bg-surface-800/50 p-5" />
            ))}
          </div>
        ) : creditos.length === 0 ? (
          <SectionCard>
            <div className="text-center py-12">
              <CreditCard className="w-14 h-14 text-surface-600 mx-auto mb-3 opacity-50" />
              <p className="text-surface-500">{t("No hay ventas a crédito pendientes")}</p>
            </div>
          </SectionCard>
        ) : (
          <div className="space-y-4">
            {creditos.map((c) => (
              <SectionCard key={c.id} className="overflow-hidden">
                <button
                  onClick={() => toggleExpand(c.id)}
                  className="w-full flex items-center justify-between p-5 hover:bg-surface-800/50 transition-colors"
                >
                  <div className="flex items-center gap-4">
                    <span className={`font-semibold ${estadoColor[c.estado || 'pendiente'].text}`}>
                      {estadoColor[c.estado || 'pendiente'].label}
                    </span>
                    <span className="text-primary-500 font-bold">#{c.id}</span>
                    <span className="text-surface-500 text-sm">{c.created_at.split(' ')[0]}</span>
                    {c.cliente && <span className="text-surface-400 text-sm flex items-center gap-1"><User size={12} /> {c.cliente}</span>}
                  </div>
                  <div className="flex items-center gap-3 flex-wrap justify-end">
                    <div className="text-right">
                      <span className="text-primary-500 font-bold font-mono text-lg">${fmt2(restanteDe(c))}</span>
                      {(c.monto_pagado || 0) > 0.005 && (
                        <p className="text-[11px] text-surface-500 font-mono whitespace-nowrap">
                          {t("Total:")} ${fmt2(c.total)} · {t("Pagado:")} ${fmt2(c.monto_pagado)}
                        </p>
                      )}
                    </div>
                    {c.estado !== "completada" && c.telefono && (
                      <Button
                        variant="outline"
                        size="sm"
                        icon={MessageCircle}
                        onClick={(e) => { e.stopPropagation(); enviarRecordatorio(c); }}
                        className="whitespace-nowrap"
                        title={t("Recordar por WhatsApp")}
                      >
                        {t("Recordar")}
                      </Button>
                    )}
                    {c.estado !== "completada" && !cobrando && !editando && (
                      <>
                        <Button
                          variant="primary"
                          size="sm"
                          icon={DollarSign}
                          onClick={(e) => { e.stopPropagation(); iniciarCobro(c); }}
                          className="whitespace-nowrap"
                        >
                          {t("Cobrar")}
                        </Button>
                        {(c.monto_pagado || 0) <= 0.005 && (
                          <>
                            <Button
                              variant="outline"
                              size="sm"
                              icon={Edit}
                              onClick={(e) => { e.stopPropagation(); iniciarEdicion(c); }}
                              className="whitespace-nowrap"
                            >
                              {t("Editar")}
                            </Button>
                            <Button
                              variant="outline"
                              size="sm"
                              icon={Trash2}
                              onClick={(e) => { e.stopPropagation(); confirmarCancelar(c); }}
                              className="whitespace-nowrap text-danger-500 hover:bg-danger-500/10 hover:text-danger-400 border-danger-500/30"
                            >
                              {t("Cancelar")}
                            </Button>
                          </>
                        )}
                      </>
                    )}
                    <span className={`text-surface-500 ${expandido === c.id ? "rotate-180" : ""} transition-transform`}>
                      <ChevronDown size={16} strokeWidth={1.5} />
                    </span>
                  </div>
                </button>

                {expandido === c.id && (
                  <div className="border-t border-surface-700 px-5 py-4 animate-fade-in">
                    <div className="space-y-3">
                      {c.dependiente && (
                        <div className="text-sm text-surface-500 flex items-center gap-2">
                          <User size={14} /> {t("Dependiente: {nombre}", { nombre: c.dependiente })}
                        </div>
                      )}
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
                            {c.items.map((item) => (
                              <TableRow key={item.id}>
                                <Td>{item.nombre}</Td>
                                <Td className="text-right font-mono">{fmt2(item.cantidad)}</Td>
                                <Td className="text-right font-mono">${item.precio_unitario.toFixed(2)}</Td>
                                <Td className="text-right font-mono">${item.precio_costo.toFixed(2)}</Td>
                                <Td className="text-right font-mono text-success-500 font-semibold">${(item.ganancia || 0).toFixed(2)}</Td>
                                <Td className="text-right font-mono text-primary-500">${item.subtotal.toFixed(2)}</Td>
                              </TableRow>
                            ))}
                          </TableBody>
                        </Table>
                      </div>
                      {(c.pagos || []).length > 0 && (
                        <div>
                          <p className="text-xs font-semibold text-surface-400 uppercase tracking-wide mb-2">
                            {t("Abonos registrados")}
                          </p>
                          <Table>
                            <TableHeader>
                              <TableRow>
                                <Th className="text-left">{t("Fecha")}</Th>
                                <Th className="text-left">{t("Pago")}</Th>
                                <Th className="text-right">{t("Monto")}</Th>
                              </TableRow>
                            </TableHeader>
                            <TableBody>
                              {c.pagos.map((p) => (
                                <TableRow key={p.id}>
                                  <Td className="text-surface-400 font-mono text-xs">{p.created_at}</Td>
                                  <Td className="text-surface-300">
                                    <div>
                                      {p.metodo_pago && p.metodo_pago !== "efectivo"
                                        ? t(etiquetaMetodo(p.metodo_pago) || "Transferencia")
                                        : p.modo_pago === "efectivo" ? t("Efectivo") : p.modo_pago === "transferencia" ? t("Transferencia") : t("Mixto")}
                                    </div>
                                    {p.referencia_pago && (
                                      <div className="text-[11px] text-surface-500 font-mono">{p.referencia_pago}</div>
                                    )}
                                    {(p.comision_pago ?? 0) > 0.005 && (
                                      <div className="text-[11px] text-warning-400">{t("Comisión:")} ${fmt2(p.comision_pago)}</div>
                                    )}
                                    {(p.monto_moneda_extranjera ?? 0) > 0.005 && (
                                      <div className="text-[11px] text-surface-500">{t("Equivale a:")} ${fmt2(p.monto_moneda_extranjera)} {p.moneda_pago}</div>
                                    )}
                                  </Td>
                                  <Td className="text-right font-mono text-success-400">${fmt2(p.monto)}</Td>
                                </TableRow>
                              ))}
                            </TableBody>
                          </Table>
                        </div>
                      )}
                    </div>
                  </div>
                )}

                {cobrando?.id === c.id && (
                  <div className="border-t border-surface-700 px-5 py-4 animate-fade-in bg-primary-500/5">
                    <h4 className="font-semibold mb-3 flex items-center gap-2">{t("Cobrar Crédito #")}{c.id}</h4>
                    <div className="grid grid-cols-3 gap-2 mb-4 text-center">
                      <div className="rounded-lg border border-surface-700 bg-surface-800/50 p-2">
                        <p className="text-[11px] text-surface-500">{t("Total")}</p>
                        <p className="font-mono font-semibold text-surface-100">${fmt2(c.total)}</p>
                      </div>
                      <div className="rounded-lg border border-surface-700 bg-surface-800/50 p-2">
                        <p className="text-[11px] text-surface-500">{t("Pagado")}</p>
                        <p className="font-mono font-semibold text-success-400">${fmt2(c.monto_pagado || 0)}</p>
                      </div>
                      <div className="rounded-lg border border-warning-500/30 bg-warning-500/5 p-2">
                        <p className="text-[11px] text-surface-500">{t("Resta")}</p>
                        <p className="font-mono font-semibold text-warning-400">${fmt2(restanteDe(c))}</p>
                      </div>
                    </div>
                    <div className="mb-4">
                      <label className="text-xs text-surface-400 block mb-1">{t("Monto del abono")}</label>
                      <div className="flex gap-2 items-start">
                        <Input
                          type="number"
                          inputMode="decimal"
                          step="0.01"
                          min="0.01"
                          max={restanteDe(c)}
                          value={montoAbono}
                          onChange={(e) => cambiarMontoAbono(e.target.value)}
                        />
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => cambiarMontoAbono(restanteDe(c).toFixed(2))}
                          className="whitespace-nowrap"
                        >
                          {t("Todo")}
                        </Button>
                      </div>
                      <p className="text-xs text-surface-500 mt-1">
                        {t("Puedes abonar una parte; el resto queda pendiente.")}
                      </p>
                    </div>
                    <div className="grid grid-cols-2 gap-3 mb-4">
                      <Button
                        variant={modoPagoCobro === "efectivo" ? "primary" : "outline"}
                        size="sm"
                        onClick={() => { setModoPagoCobro("efectivo"); calcularPago(); }}
                        className="justify-center"
                        icon={Banknote}
                      >
                        {t("Efectivo")}
                      </Button>
                      <Button
                        variant={modoPagoCobro === "transferencia" ? "primary" : "outline"}
                        size="sm"
                        onClick={() => { setModoPagoCobro("transferencia"); calcularPago(); }}
                        className="justify-center"
                        icon={Smartphone}
                      >
                        {t("Transferencia")}
                      </Button>
                      <Button
                        variant={modoPagoCobro === "mixto" ? "primary" : "outline"}
                        size="sm"
                        onClick={() => { setModoPagoCobro("mixto"); calcularPago(); }}
                        className="justify-center col-span-2"
                        icon={Smartphone}
                      >
                        {t("Mixto")}
                      </Button>
                    </div>

                    {modoPagoCobro !== "efectivo" && (
                      <div className="mb-4">
                        <label className="text-xs text-surface-400 block mb-1.5">{t("Método de pago")}</label>
                        <div className="grid grid-cols-2 sm:grid-cols-3 gap-2">
                          {METODOS_ELECTRONICOS.map((m) => (
                            <button
                              key={m}
                              type="button"
                              onClick={() => { setMetodoPagoCobro(m); setReferenciaCobro(""); setPagoRecibido(false); }}
                              className={`px-2 py-1.5 rounded-lg text-xs font-medium border transition-colors ${metodoPagoCobro === m ? "bg-primary-500/15 text-primary-400 border-primary-500/40" : "bg-surface-900 text-surface-300 border-surface-700 hover:border-surface-500"}`}
                            >
                              {t(etiquetaMetodo(m))}
                            </button>
                          ))}
                        </div>
                      </div>
                    )}

                    {modoPagoCobro !== "efectivo" && qrImagePath && (
                      <div className="flex flex-col items-center gap-1 mb-4">
                        <div
                          className="p-2 rounded-lg bg-white cursor-pointer"
                          onClick={() => setShowQrModal(true)}
                          title={t("Ampliar código QR")}
                        >
                          <img
                            src={safeFileSrc(qrImagePath)}
                            alt={t("QR de pago")}
                            className="w-[130px] h-[130px] object-contain"
                          />
                        </div>
                        <p className="text-xs text-surface-400">
                          {t("Código:")} <span className="font-mono text-surface-300">{tarjetaCodigo}</span>
                        </p>
                      </div>
                    )}

                    {modoPagoCobro === "mixto" && (
                      <div className="text-xs text-surface-500 text-center mb-2">
                        {t("Máx. transferencia: {limite} MN", { limite: transferenciaLimite })}
                      </div>
                    )}

                    {modoPagoCobro !== "transferencia" && (
                      <div className="mb-4">
                        <label className="text-xs text-surface-400 block mb-1">{t("Efectivo recibido")}</label>
                        <Input
                          type="number"
                          inputMode="decimal"
                          step="0.01"
                          min="0"
                          value={montoEfectivo}
                          onChange={(e) => setMontoEfectivo(e.target.value)}
                          className="w-full bg-surface-800 border border-surface-600 rounded-lg px-3 py-2 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
                        />
                      </div>
                    )}

                    {modoPagoCobro !== "efectivo" && (
                      <div className="mb-4">
                        <label className="text-xs text-surface-400 block mb-1">{t("Monto transferencia")}</label>
                        <Input
                          type="number"
                          inputMode="decimal"
                          step="0.01"
                          min="0"
                          value={montoTransferencia}
                          onChange={(e) => setMontoTransferencia(e.target.value)}
                          className="w-full bg-surface-800 border border-surface-600 rounded-lg px-3 py-2 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
                        />
                      </div>
                    )}

                    {modoPagoCobro !== "efectivo" && montoTransfCobro > 0.005 && (
                      <div className="mb-4 space-y-2">
                        <p className="text-xs text-surface-400">
                          {t("Método:")} <span className="text-surface-200 font-medium">{t(etiquetaMetodo(metodoPagoCobro) || "Transferencia")}</span>
                        </p>
                        {requiereTasaCobro && tasaPagoCobro > 0 && (
                          <div className="rounded-lg bg-primary-500/10 border border-primary-500/30 px-3 py-2">
                            <p className="text-sm text-surface-100">
                              {t("Equivale a:")} <span className="font-bold font-mono text-primary-300">${fmt2(montoExtranjeroCobro)} {monedaPagoCobro}</span>
                            </p>
                            <p className="text-[11px] text-surface-400 mt-0.5">
                              {t("Tasa: 1 {moneda} = ${tasa} {base}", { moneda: monedaPagoCobro, tasa: fmt2(tasaPagoCobro), base: monedaBaseCobro })}
                            </p>
                          </div>
                        )}
                        {comisionEstimadaCobro > 0 && (
                          <p className="text-xs text-warning-400">
                            {t("Comisión estimada ({pct}%): ${monto}", { pct: fmt2(comisionPctCobro), monto: fmt2(comisionEstimadaCobro) })}
                          </p>
                        )}
                        {tasaFaltanteCobro && (
                          <p className="text-xs text-danger-400 flex items-center gap-1">
                            <AlertCircle size={12} /> {t("Configura la tasa de cambio de {moneda} en Ajustes", { moneda: monedaPagoCobro })}
                          </p>
                        )}
                        <div>
                          <label className="text-xs text-surface-400 block mb-1">
                            {referenciaRequeridaCobro ? t("Referencia de pago (obligatoria)") : t("Referencia de pago (opcional)")}
                          </label>
                          <Input
                            value={referenciaCobro}
                            onChange={(e) => setReferenciaCobro(e.target.value)}
                            placeholder={t("Ej: folio de la transferencia")}
                            maxLength={120}
                          />
                        </div>
                      </div>
                    )}

                    {modoPagoCobro === "mixto" && (
                      <label className="flex items-center gap-2 cursor-pointer mb-4">
                        <input
                          type="checkbox"
                          checked={pagoRecibido}
                          onChange={(e) => setPagoRecibido(e.target.checked)}
                          className="accent-primary-500 w-4 h-4"
                        />
                        <span className="text-xs text-surface-300">{t("Confirmo que recibí el pago")}</span>
                      </label>
                    )}

                    <div className="flex gap-2">
                      <Button
                        variant="secondary"
                        onClick={cancelarCobro}
                        className="flex-1"
                      >
                        {t("Cancelar")}
                      </Button>
                      <Button
                        variant="primary"
                        onClick={confirmarCobro}
                        className="flex-1"
                        icon={CheckCircle}
                        disabled={tasaFaltanteCobro || referenciaFaltanteCobro || (modoPagoCobro === "mixto" && !pagoRecibido)}
                      >
                        {(parseFloat(montoAbono) || 0) < restanteDe(c) - 0.005
                          ? t("Registrar abono")
                          : t("Confirmar Cobro")}
                      </Button>
                    </div>
                  </div>
                )}

                {editando?.id === c.id && (
                  <div className="border-t border-surface-700 px-5 py-4 animate-fade-in bg-primary-500/5">
                    <h4 className="font-semibold mb-3 flex items-center gap-2">{t("Editar Crédito #")}{c.id}</h4>
                    <div className="space-y-2 mb-4 max-h-60 overflow-y-auto">
                      {itemsEdit.map((item, idx) => (
                        <div key={item.product_id} className="flex items-center gap-2 bg-surface-800/50 rounded-lg p-2 border border-surface-700/50">
                          <span className="flex-1 text-sm font-medium">{item.nombre}</span>
                          <Button variant="ghost" size="icon" onClick={() => cambiarCantidadEdit(item.product_id, -0.01)} className="text-surface-500">
                            <Minus size={12} strokeWidth={2} />
                          </Button>
                          <input
                            type="number"
                            inputMode="decimal"
                            step="0.01"
                            min="0.01"
                            value={item.cantidad}
                            onChange={(e) => fijarCantidadEdit(item.product_id, e.target.value)}
                            onBlur={() => fijarCantidadEdit(item.product_id, e.target.value)}
                            className="w-20 text-center bg-surface-800 border border-surface-600 rounded-lg px-2 py-1 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
                          />
                          <Button variant="ghost" size="icon" onClick={() => cambiarCantidadEdit(item.product_id, 0.01)} className="text-surface-500">
                            <Plus size={12} strokeWidth={2} />
                          </Button>
                          <Button variant="ghost" size="icon" onClick={() => eliminarItemEdit(item.product_id)} className="text-danger-500" aria-label={t("Eliminar")}>
                            <X size={12} strokeWidth={2} />
                          </Button>
                        </div>
                      ))}
                      {itemsEdit.length === 0 && (
                        <p className="text-center text-surface-500 text-sm py-4">{t("Sin productos. Agrega al menos uno.")}</p>
                      )}
                    </div>
                    <div className="flex gap-2">
                      <Button variant="secondary" onClick={cancelarEdicion} className="flex-1" icon={RotateCcw}>
                        {t("Cancelar")}
                      </Button>
                      <Button variant="primary" onClick={guardarEdicion} className="flex-1" icon={Save}>
                        {t("Guardar Cambios")}
                      </Button>
                    </div>
                  </div>
                )}
              </SectionCard>
            ))}
          </div>
        )}
      </div>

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

      <Modal
        isOpen={!!cancelando}
        onClose={cancelarCancelacion}
        title={t("Cancelar Venta a Crédito")}
        size="sm"
      >
        {cancelando && (
          <div className="space-y-4">
            <div className="flex items-center gap-3 p-4 bg-danger-500/10 border border-danger-500/30 rounded-xl">
              <AlertCircle size={24} className="text-danger-500 flex-shrink-0" />
              <div>
                <p className="font-semibold text-surface-50">{t("¿Cancelar venta a crédito #{id}?", { id: cancelando.id })}</p>
                <p className="text-sm text-surface-400 mt-1">{t("Se restaurará el stock de todos los productos y la venta se eliminará permanentemente.")}</p>
                {cancelando.cliente && (
                  <p className="text-xs text-surface-500 mt-1">{t("Cliente: {nombre}", { nombre: cancelando.cliente })}</p>
                )}
                <p className="text-sm text-primary-500 font-mono mt-1">{t("Total: {total}", { total: `$${cancelando.total.toFixed(2)}` })}</p>
              </div>
            </div>
            <div className="flex gap-2 pt-2">
              <Button variant="secondary" onClick={cancelarCancelacion} className="flex-1">
                {t("No, Mantener")}
              </Button>
              <Button variant="danger" onClick={ejecutarCancelacion} className="flex-1" icon={Trash2}>
                {t("Sí, Cancelar Venta")}
              </Button>
            </div>
          </div>
        )}
      </Modal>

      <Modal
        isOpen={showClientes}
        onClose={() => setShowClientes(false)}
        title={t("Clientes")}
        size="lg"
      >
        <div className="space-y-4">
          <div className="flex items-center justify-between gap-2">
            <p className="text-sm text-surface-400">
              {t("Clientes registrados y su saldo pendiente")}
            </p>
            <Button variant="primary" size="sm" icon={UserPlus} onClick={abrirNuevoCliente}>
              {t("Nuevo cliente")}
            </Button>
          </div>
          {clientes.length === 0 ? (
            <p className="text-sm text-surface-500 text-center py-6">
              {t("Aún no hay clientes registrados")}
            </p>
          ) : (
            <div className="space-y-2 max-h-[55vh] overflow-y-auto pr-1">
              {clientes.map((cli) => (
                <div
                  key={cli.id}
                  className="flex items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-800/50 p-3"
                >
                  <div className="min-w-0">
                    <p className="font-medium text-surface-100 truncate">{cli.nombre}</p>
                    <p className="text-xs text-surface-500 flex flex-wrap gap-x-3 gap-y-0.5 mt-0.5">
                      {cli.telefono && <span>{cli.telefono}</span>}
                      {cli.direccion && <span className="truncate">{cli.direccion}</span>}
                      {cli.limite_credito > 0 && (
                        <span>{t("Límite: ${monto}", { monto: fmt2(cli.limite_credito) })}</span>
                      )}
                    </p>
                  </div>
                  <div className="flex items-center gap-2 flex-shrink-0">
                    <div className="text-right mr-1">
                      <p className={`font-mono font-semibold ${cli.saldo_pendiente > 0.005 ? "text-warning-400" : "text-surface-500"}`}>
                        ${fmt2(cli.saldo_pendiente)}
                      </p>
                      <p className="text-[10px] text-surface-500">{t("pendiente")}</p>
                    </div>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => abrirEditarCliente(cli)}
                      title={t("Editar")}
                    >
                      <Edit size={14} />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => setEliminandoCliente(cli)}
                      title={t("Eliminar")}
                      className="text-danger-500"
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
        isOpen={!!clienteForm}
        onClose={() => { if (!guardandoCliente) setClienteForm(null); }}
        title={clienteForm?.id ? t("Editar cliente") : t("Nuevo cliente")}
        size="sm"
      >
        {clienteForm && (
          <div className="space-y-3">
            <Input
              label={t("Nombre")}
              value={clienteForm.nombre}
              onChange={(e) => setClienteForm({ ...clienteForm, nombre: e.target.value })}
              placeholder={t("Ej: María Pérez")}
            />
            <Input
              label={t("Teléfono (WhatsApp)")}
              value={clienteForm.telefono}
              onChange={(e) => setClienteForm({ ...clienteForm, telefono: e.target.value })}
              placeholder={t("Ej: 55512345")}
            />
            <Input
              label={t("Dirección")}
              value={clienteForm.direccion}
              onChange={(e) => setClienteForm({ ...clienteForm, direccion: e.target.value })}
            />
            <Input
              label={t("Límite de crédito ($, 0 = sin límite)")}
              type="number"
              inputMode="decimal"
              step="0.01"
              min="0"
              value={clienteForm.limite_credito}
              onChange={(e) => setClienteForm({ ...clienteForm, limite_credito: e.target.value })}
            />
            <Input
              label={t("Notas")}
              value={clienteForm.notas}
              onChange={(e) => setClienteForm({ ...clienteForm, notas: e.target.value })}
            />
            <div className="flex gap-2 pt-2">
              <Button
                variant="secondary"
                onClick={() => setClienteForm(null)}
                disabled={guardandoCliente}
                className="flex-1"
              >
                {t("Cancelar")}
              </Button>
              <Button
                variant="primary"
                onClick={guardarCliente}
                isLoading={guardandoCliente}
                disabled={!clienteForm.nombre.trim()}
                className="flex-1"
                icon={Save}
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
            ? t("¿Eliminar a {nombre}? Si tiene ventas asociadas solo se desactivará y conservará su historial.", { nombre: eliminandoCliente.nombre })
            : ""
        }
        confirmText={t("Eliminar")}
        isLoading={eliminandoCargando}
      />
    </div>
  );
}