import { useState, useEffect, useCallback } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { CreditCard, RefreshCw, DollarSign, AlertCircle, CheckCircle, Clock, User, ChevronDown, ChevronUp, Banknote, Smartphone, Edit, X, Plus, Minus, Save, RotateCcw, Trash2, AlertTriangle } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { useAuth } from "../context/AuthContext";
import { fmt2 } from "../utils/numbers";
import { Button, SectionCard, Badge, Modal, Input } from "../components/ui";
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

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const data = await invoke("listar_ventas_credito");
      setCreditos(data);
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
  }, []);

  const handlePrint = () => {
    applyTicketPage();
    setTimeout(() => window.print(), 100);
  };

  function toggleExpand(id) {
    setExpandido(prev => prev === id ? null : id);
  }

  function iniciarCobro(venta) {
    setCobrando(venta);
    setModoPagoCobro("efectivo");
    setMontoEfectivo(venta.total.toFixed(2));
    setMontoTransferencia("0.00");
    setPagoRecibido(false);
  }

  function cancelarCobro() {
    setCobrando(null);
    setPagoRecibido(false);
    setShowQrModal(false);
  }

  function calcularPago() {
    const total = cobrando?.total || 0;
    if (modoPagoCobro === "efectivo") {
      setMontoEfectivo(total.toFixed(2));
      setMontoTransferencia("0.00");
    } else if (modoPagoCobro === "transferencia") {
      setMontoEfectivo("0.00");
      setMontoTransferencia(total.toFixed(2));
    } else if (modoPagoCobro === "mixto") {
      if (total <= transferenciaLimite) {
        setMontoTransferencia(total.toFixed(2));
        setMontoEfectivo("0.00");
      } else {
        setMontoTransferencia(transferenciaLimite.toFixed(2));
        setMontoEfectivo((total - transferenciaLimite).toFixed(2));
      }
    }
  }

  useEffect(() => { calcularPago(); }, [modoPagoCobro, cobrando, transferenciaLimite]);

  async function confirmarCobro() {
    if (!cobrando) return;
    if (modoPagoCobro === "mixto" && !pagoRecibido) {
      error(t("Confirma que recibiste el pago antes de cobrar"));
      return;
    }
    const mEfectivo = parseFloat(montoEfectivo) || 0;
    const mTransf = parseFloat(montoTransferencia) || 0;
    const total = cobrando.total;

    if (modoPagoCobro === "efectivo" && Math.abs(mEfectivo - total) > 0.01) {
      error(t("El monto en efectivo no coincide con el total"));
      return;
    }
    if (modoPagoCobro === "transferencia" && Math.abs(mTransf - total) > 0.01) {
      error(t("El monto de transferencia no coincide con el total"));
      return;
    }
    if (modoPagoCobro === "mixto" && Math.abs((mEfectivo + mTransf) - total) > 0.01) {
      error(t("La suma de los montos no coincide con el total"));
      return;
    }

    try {
      await invoke("cobrar_venta_credito", {
        input: {
          sale_id: cobrando.id,
          modo_pago: modoPagoCobro,
          monto_transferencia: mTransf,
          monto_efectivo: mEfectivo,
        }
      });
      success(t("Crédito cobrado correctamente"));
      cancelarCobro();
      cargar();
    } catch (e) {
      error(String(e));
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
        <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
          {t("Actualizar")}
        </Button>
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
                  <div className="flex items-center gap-3">
                    <span className="text-primary-500 font-bold font-mono text-lg">${c.total.toFixed(2)}</span>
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
                    </div>
                  </div>
                )}

                {cobrando?.id === c.id && (
                  <div className="border-t border-surface-700 px-5 py-4 animate-fade-in bg-primary-500/5">
                    <h4 className="font-semibold mb-3 flex items-center gap-2">{t("Cobrar Crédito #")}{c.id}</h4>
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
                        disabled={!tarjetaCodigo}
                        className="justify-center"
                        icon={Smartphone}
                      >
                        {t("Transferencia")}
                      </Button>
                      <Button
                        variant={modoPagoCobro === "mixto" ? "primary" : "outline"}
                        size="sm"
                        onClick={() => { setModoPagoCobro("mixto"); calcularPago(); }}
                        disabled={!tarjetaCodigo}
                        className="justify-center col-span-2"
                        icon={Smartphone}
                      >
                        {t("Mixto")}
                      </Button>
                    </div>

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
                      >
                        {t("Confirmar Cobro")}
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
    </div>
  );
}