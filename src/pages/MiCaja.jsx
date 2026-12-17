import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Wallet, RefreshCw, Banknote, CreditCard, ShoppingCart, AlertCircle, Lock, Package, Filter, Clock, Calculator, Unlock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { useAuth } from "../context/AuthContext";
import { fmt2 } from "../utils/numbers";
import { etiquetaMetodo } from "../utils/pagos";
import { fechaLocal } from "../utils/date";
import WifiCajaCard from "./components/WifiCajaCard";
import {
  Button, Input, Select, SectionCard, Badge,
  Table, TableHeader, TableBody, TableRow, TableFooter, Th, Td, KpiCard, PageHeader, CollapsibleSection, EmptyState,
} from "../components/ui";

const STORAGE_EXISTENCIAS = "vb_caja_existencias";

function hoyISO() {
  return fechaLocal();
}

function horaCorta(createdAt) {
  return (createdAt || "").slice(11, 16);
}

function badgePago(modo, metodo) {
  if (metodo && metodo !== "efectivo") {
    return { variant: "primary", label: etiquetaMetodo(metodo) || "Transferencia" };
  }
  if (modo === "transferencia") return { variant: "primary", label: "Transferencia" };
  if (modo === "mixto") return { variant: "warning", label: "Mixto" };
  if (modo === "credito") return { variant: "secondary", label: "Crédito" };
  return { variant: "success", label: "Efectivo" };
}

const DENOMINACIONES = [1000, 500, 200, 100, 50, 20, 10, 5, 3, 1];

export default function MiCaja() {
  const { success, error } = useToast();
  const { t } = useLang();
  const { usuario } = useAuth();
  const [fecha, setFecha] = useState(hoyISO());
  const [dependiente, setDependiente] = useState("");
  const [caja, setCaja] = useState(null);
  const [loading, setLoading] = useState(true);
  const [soloVendidas, setSoloVendidas] = useState(false);
  const [existencias, setExistencias] = useState([]);
  const [cargandoExistencias, setCargandoExistencias] = useState(false);
  // Turno / arqueo de caja
  const [cajaTurno, setCajaTurno] = useState(null);
  const [sesiones, setSesiones] = useState([]);
  const [fondoInicial, setFondoInicial] = useState("");
  const [abriendo, setAbriendo] = useState(false);
  const [movTipo, setMovTipo] = useState("ingreso");
  const [movMonto, setMovMonto] = useState("");
  const [movDescripcion, setMovDescripcion] = useState("");
  const [registrandoMov, setRegistrandoMov] = useState(false);
  const [showCierre, setShowCierre] = useState(false);
  const [conteo, setConteo] = useState({});
  const [usarConteo, setUsarConteo] = useState(true);
  const [contadoManual, setContadoManual] = useState("");
  const [notasCierre, setNotasCierre] = useState("");
  const [cerrando, setCerrando] = useState(false);

  const cargarTurno = useCallback(async () => {
    try {
      const [estado, hist] = await Promise.all([
        invoke("estado_caja"),
        invoke("listar_sesiones_caja", { limite: 20 }).catch(() => []),
      ]);
      setCajaTurno(estado || null);
      setSesiones(hist || []);
    } catch (e) {
      error(String(e?.message || e));
    }
  }, [error]);

  useEffect(() => { cargarTurno(); }, [cargarTurno]);

  const totalDenominaciones = DENOMINACIONES.reduce(
    (s, d) => s + d * (parseInt(conteo[d], 10) || 0),
    0
  );
  const efectivoContado = usarConteo ? totalDenominaciones : (parseFloat(contadoManual) || 0);
  const diferenciaPreview = cajaTurno
    ? efectivoContado - (cajaTurno.esperado_actual || 0)
    : 0;

  async function abrirCaja() {
    const fondo = parseFloat(fondoInicial) || 0;
    if (fondo < 0) {
      error(t("El fondo inicial no puede ser negativo"));
      return;
    }
    setAbriendo(true);
    try {
      await invoke("abrir_caja", {
        fondoInicial: fondo,
        usuario: usuario?.nombre || null,
      });
      success(t("Caja abierta"));
      setFondoInicial("");
      await cargarTurno();
    } catch (e) {
      error(String(e));
    } finally {
      setAbriendo(false);
    }
  }

  async function registrarMovimiento() {
    const monto = parseFloat(movMonto) || 0;
    if (!(monto > 0)) {
      error(t("El monto debe ser mayor a 0"));
      return;
    }
    setRegistrandoMov(true);
    try {
      await invoke("registrar_movimiento_caja", {
        tipo: movTipo,
        monto,
        descripcion: movDescripcion || null,
      });
      success(t("Movimiento registrado"));
      setMovMonto("");
      setMovDescripcion("");
      await cargarTurno();
    } catch (e) {
      error(String(e));
    } finally {
      setRegistrandoMov(false);
    }
  }

  async function cerrarCaja() {
    setCerrando(true);
    try {
      const res = await invoke("cerrar_caja", {
        efectivoContado,
        notas: notasCierre || null,
      });
      const dif = res?.diferencia || 0;
      if (Math.abs(dif) <= 0.005) {
        success(t("Caja cerrada sin diferencias"));
      } else if (dif > 0) {
        success(t("Caja cerrada. Sobrante: ${monto}", { monto: fmt2(dif) }));
      } else {
        success(t("Caja cerrada. Faltante: ${monto}", { monto: fmt2(Math.abs(dif)) }));
      }
      setShowCierre(false);
      setConteo({});
      setUsarConteo(true);
      setContadoManual("");
      setNotasCierre("");
      await cargarTurno();
    } catch (e) {
      error(String(e));
    } finally {
      setCerrando(false);
    }
  }

  const cargar = useCallback(async (f = fecha, dep = dependiente) => {
    setLoading(true);
    try {
      const res = await invoke("resumen_caja", {
        fecha: f,
        dependiente: dep || null,
      });
      setCaja(res);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, [error, fecha, dependiente]);

  const cargarExistencias = useCallback(async (f = fecha, dep = dependiente) => {
    setCargandoExistencias(true);
    try {
      const res = await invoke("existencias_dia", {
        fecha: f,
        dependiente: dep || null,
      });
      setExistencias(res || []);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargandoExistencias(false);
    }
  }, [error, fecha, dependiente]);

  useEffect(() => { cargar(); }, [cargar]);

  useEffect(() => { cargarExistencias(); }, [cargarExistencias]);

  const k = caja?.kpis || null;
  const filtrado = dependiente !== "";
  const nombreDep = dependiente || t("Todos");
  const filasExistencias = (soloVendidas
    ? existencias.filter((e) => e.vendidas > 0).sort((a, b) => b.vendidas - a.vendidas)
    : existencias);
  const totalRecaudado = filasExistencias.reduce((s, e) => s + (e.importe || 0), 0);
  const totalPorCobrar = filasExistencias.reduce((s, e) => s + (e.por_cobrar || 0), 0);

  return (
    <div className="space-y-6">
      <PageHeader
        icon={Wallet}
        title={t("Mi Caja")}
        subtitle={t("Mira cuánto dinero entró y qué falta por cobrar")}
        actions={(
          <div className="flex gap-2 flex-wrap items-end">
            <Input type="date" value={fecha} onChange={(e) => { if (e.target.value) setFecha(e.target.value); }} max={hoyISO()} className="w-40" />
            <Select
              value={dependiente}
              onChange={(e) => setDependiente(e.target.value)}
              options={[
                { value: "", label: t("Todas las personas") },
                ...(caja?.dependientes || []).map((d) => ({ value: d, label: d || t("Sin nombre") })),
              ]}
              className="w-52"
            />
            <Button variant="outline" icon={RefreshCw} onClick={() => { cargar(); cargarExistencias(); cargarTurno(); }} disabled={loading}>{t("Actualizar")}</Button>
          </div>
        )}
      >
        {k?.dia_cerrado && <Badge variant="secondary" size="sm" className="mt-2 inline-flex items-center gap-1"><Lock size={12} /> {t("Día cerrado")}</Badge>}
      </PageHeader>

      <SectionCard
        title={t("Arqueo de caja / Turno")}
        icon={Banknote}
        action={
          cajaTurno
            ? <Badge variant="success" size="sm">{t("Caja abierta")}</Badge>
            : <Badge variant="secondary" size="sm">{t("Caja cerrada")}</Badge>
        }
      >
        {!cajaTurno ? (
          <div className="flex flex-wrap items-end gap-3">
            <div className="w-48">
              <Input
                label={t("Fondo inicial ($)")}
                type="number"
                inputMode="decimal"
                step="0.01"
                min="0"
                value={fondoInicial}
                onChange={(e) => setFondoInicial(e.target.value)}
                placeholder="0.00"
              />
            </div>
            <Button variant="primary" icon={Unlock} onClick={abrirCaja} isLoading={abriendo}>
              {t("Abrir caja")}
            </Button>
            <p className="text-xs text-surface-500 w-full">
              {t("Abre el turno con el efectivo de cambio (fondo inicial) para poder contar y cerrar la caja.")}
            </p>
          </div>
        ) : (
          <div className="space-y-5">
            <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-surface-400">
              <span>{t("Abierta:")} <span className="font-mono text-surface-200">{cajaTurno.abierta_at}</span></span>
              {cajaTurno.usuario && <span>{t("Usuario:")} <span className="text-surface-200">{cajaTurno.usuario}</span></span>}
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-3 xl:grid-cols-6 gap-3">
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Fondo inicial")}</p>
                <p className="font-mono font-semibold text-surface-100 mt-1">${fmt2(cajaTurno.fondo_inicial)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Ventas en efectivo")}</p>
                <p className="font-mono font-semibold text-success-400 mt-1">${fmt2(cajaTurno.ventas_efectivo)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Abonos en efectivo")}</p>
                <p className="font-mono font-semibold text-warning-400 mt-1">${fmt2(cajaTurno.cobros_credito_efectivo)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Ingresos")}</p>
                <p className="font-mono font-semibold text-surface-100 mt-1">${fmt2(cajaTurno.ingresos)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Retiros")}</p>
                <p className="font-mono font-semibold text-surface-100 mt-1">${fmt2(cajaTurno.retiros)}</p>
              </div>
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
                <p className="text-xs text-surface-400">{t("Gastos de caja")}</p>
                <p className="font-mono font-semibold text-danger-400 mt-1">${fmt2(cajaTurno.gastos)}</p>
              </div>
            </div>

            <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-4 flex items-center justify-between gap-3 flex-wrap">
              <div>
                <p className="text-sm text-surface-300">{t("Efectivo esperado en caja")}</p>
                <p className="text-xs text-surface-500">
                  {t("Fondo + ventas en efectivo + abonos en efectivo + ingresos − retiros − gastos")}
                </p>
              </div>
              <p className="text-3xl font-bold font-mono text-success-400">${fmt2(cajaTurno.esperado_actual || 0)}</p>
            </div>

            <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-3">
              <p className="text-sm font-semibold text-surface-200">{t("Registrar movimiento de caja")}</p>
              <div className="grid grid-cols-1 sm:grid-cols-[160px_140px_minmax(0,1fr)_auto] gap-2 items-end">
                <Select
                  value={movTipo}
                  onChange={(e) => setMovTipo(e.target.value)}
                  options={[
                    { value: "ingreso", label: t("Ingreso") },
                    { value: "retiro", label: t("Retiro") },
                    { value: "gasto", label: t("Gasto de caja") },
                  ]}
                />
                <Input
                  type="number"
                  inputMode="decimal"
                  step="0.01"
                  min="0"
                  value={movMonto}
                  onChange={(e) => setMovMonto(e.target.value)}
                  placeholder={t("Monto")}
                />
                <Input
                  value={movDescripcion}
                  onChange={(e) => setMovDescripcion(e.target.value)}
                  placeholder={t("Descripción (opcional)")}
                />
                <Button variant="outline" onClick={registrarMovimiento} isLoading={registrandoMov}>
                  {t("Registrar")}
                </Button>
              </div>
              {(cajaTurno.movimientos || []).length > 0 && (
                <div className="max-h-48 overflow-y-auto">
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <Th className="text-left">{t("Hora")}</Th>
                        <Th className="text-left">{t("Tipo")}</Th>
                        <Th className="text-left">{t("Descripción")}</Th>
                        <Th className="text-right">{t("Monto")}</Th>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {cajaTurno.movimientos.map((m) => (
                        <TableRow key={m.id}>
                          <Td className="text-surface-400 font-mono text-xs">{(m.created_at || "").slice(11, 16)}</Td>
                          <Td className="text-surface-300">
                            {m.tipo === "ingreso" ? t("Ingreso") : m.tipo === "retiro" ? t("Retiro") : t("Gasto de caja")}
                          </Td>
                          <Td className="text-surface-400">{m.descripcion || "—"}</Td>
                          <Td className={`text-right font-mono ${m.tipo === "ingreso" ? "text-success-400" : "text-danger-400"}`}>
                            {m.tipo === "ingreso" ? "+" : "−"}${fmt2(m.monto)}
                          </Td>
                        </TableRow>
                      ))}
                    </TableBody>
                  </Table>
                </div>
              )}
            </div>

            <div className="border-t border-surface-700 pt-4">
              <Button variant="outline" icon={Calculator} onClick={() => setShowCierre((v) => !v)}>
                {showCierre ? t("Ocultar arqueo") : t("Realizar arqueo y cerrar caja")}
              </Button>
              {showCierre && (
                <div className="mt-4 space-y-4 rounded-xl border border-surface-700 bg-surface-900/40 p-4">
                  <p className="text-sm font-semibold text-surface-200">{t("Conteo por denominaciones")}</p>
                  <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
                    {DENOMINACIONES.map((d) => (
                      <label key={d} className="flex items-center gap-2 text-xs text-surface-400">
                        <span className="font-mono w-12 text-right">${d}</span>
                        <input
                          type="number"
                          min="0"
                          step="1"
                          value={conteo[d] ?? ""}
                          onChange={(e) => setConteo((prev) => ({ ...prev, [d]: e.target.value }))}
                          className="w-full bg-surface-800 border border-surface-600 rounded-lg px-2 py-1 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500"
                        />
                      </label>
                    ))}
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
                    <div>
                      <label className="text-xs text-surface-400 block mb-1">{t("Total por denominaciones")}</label>
                      <div className="rounded-xl border border-surface-700 bg-surface-800/60 px-3 py-2.5 font-mono text-surface-100">
                        ${fmt2(totalDenominaciones)}
                      </div>
                    </div>
                    <Input
                      label={t("Efectivo contado")}
                      type="number"
                      inputMode="decimal"
                      step="0.01"
                      min="0"
                      value={usarConteo ? totalDenominaciones.toFixed(2) : contadoManual}
                      onChange={(e) => { setUsarConteo(false); setContadoManual(e.target.value); }}
                    />
                    {!usarConteo && (
                      <Button
                        variant="ghost"
                        size="sm"
                        onClick={() => { setUsarConteo(true); setContadoManual(""); }}
                      >
                        {t("Usar total por denominaciones")}
                      </Button>
                    )}
                  </div>
                  <div className={`flex items-center justify-between rounded-xl border px-4 py-3 ${
                    Math.abs(diferenciaPreview) <= 0.005
                      ? "border-success-500/30 bg-success-500/5"
                      : diferenciaPreview > 0
                        ? "border-primary-500/30 bg-primary-500/5"
                        : "border-danger-500/30 bg-danger-500/5"
                  }`}>
                    <span className="text-sm text-surface-300">{t("Diferencia (contado − esperado)")}</span>
                    <span className={`font-mono font-bold text-lg ${
                      Math.abs(diferenciaPreview) <= 0.005
                        ? "text-success-400"
                        : diferenciaPreview > 0
                          ? "text-primary-400"
                          : "text-danger-400"
                    }`}>
                      ${fmt2(diferenciaPreview)}
                    </span>
                  </div>
                  <Input
                    label={t("Notas del cierre (opcional)")}
                    value={notasCierre}
                    onChange={(e) => setNotasCierre(e.target.value)}
                  />
                  <Button variant="danger" onClick={cerrarCaja} isLoading={cerrando} icon={Lock}>
                    {t("Cerrar caja")}
                  </Button>
                </div>
              )}
            </div>
          </div>
        )}
      </SectionCard>

      <CollapsibleSection
        title={t("Historial de cierres de caja")}
        icon={Clock}
        defaultOpen={false}
        badge={sesiones.length > 0 ? <Badge variant="secondary" size="sm">{sesiones.length}</Badge> : null}
      >
        {sesiones.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Aún no hay cierres de caja")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Cierre")}</Th>
                <Th className="text-left">{t("Usuario")}</Th>
                <Th className="text-right">{t("Fondo")}</Th>
                <Th className="text-right">{t("Esperado")}</Th>
                <Th className="text-right">{t("Contado")}</Th>
                <Th className="text-right">{t("Diferencia")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {sesiones.map((s) => (
                <TableRow key={s.id}>
                  <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{s.cerrada_at || s.abierta_at}</Td>
                  <Td className="text-surface-300">{s.usuario || "—"}</Td>
                  <Td className="text-right font-mono text-surface-300">${fmt2(s.fondo_inicial)}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(s.efectivo_esperado || 0)}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(s.efectivo_contado || 0)}</Td>
                  <Td className={`text-right font-mono font-semibold ${
                    Math.abs(s.diferencia || 0) <= 0.005
                      ? "text-success-400"
                      : (s.diferencia || 0) > 0
                        ? "text-primary-400"
                        : "text-danger-400"
                  }`}>
                    ${fmt2(s.diferencia || 0)}
                  </Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>

      <SectionCard title={t("Dinero de hoy")} icon={Banknote}>
        <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
          <div className="rounded-2xl border border-surface-700 bg-surface-900/40 p-4">
            <p className="text-sm text-surface-400">{t("Total recaudado")}</p>
            <p className="text-3xl font-bold font-mono text-surface-50 mt-1">{loading ? "…" : `$${fmt2(k?.total_recaudado || 0)}`}</p>
            <p className="text-xs text-surface-500 mt-2">{t("{n} venta(s)", { n: k?.num_ventas || 0 })}</p>
          </div>
          <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-4">
            <p className="text-sm text-surface-400">{t("Efectivo en caja")}</p>
            <p className="text-3xl font-bold font-mono text-success-400 mt-1">{loading ? "…" : `$${fmt2(k?.total_efectivo || 0)}`}</p>
          </div>
          <div className="rounded-2xl border border-primary-500/30 bg-primary-500/5 p-4">
            <p className="text-sm text-surface-400">{t("Transferencias")}</p>
            <p className="text-3xl font-bold font-mono text-primary-400 mt-1">{loading ? "…" : `$${fmt2(k?.total_transferencia || 0)}`}</p>
          </div>
          <div className={`rounded-2xl border p-4 ${(k?.num_pendientes || 0) > 0 ? "border-warning-500/30 bg-warning-500/5" : "border-surface-700 bg-surface-900/40"}`}>
            <p className="text-sm text-surface-400">{t("Falta por cobrar (fiado)")}</p>
            <p className="text-3xl font-bold font-mono text-warning-400 mt-1">{loading ? "…" : `$${fmt2(k?.pendiente_total || 0)}`}</p>
            <p className="text-xs text-surface-500 mt-2">{t("{n} por cobrar", { n: k?.num_pendientes || 0 })}</p>
          </div>
        </div>
      </SectionCard>

      <CollapsibleSection title={t("Conexión WiFi / caja")} icon={Wallet} defaultOpen={false}>
        <WifiCajaCard />
      </CollapsibleSection>

      {!filtrado && (caja?.por_dependiente || []).length > 1 && (
        <CollapsibleSection title={t("Por persona")} icon={Wallet} defaultOpen={false}>
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Dependiente del turno")}</Th>
                <Th className="text-right">{t("Ventas")}</Th>
                <Th className="text-right">{t("Efectivo")}</Th>
                <Th className="text-right">{t("Transferencia")}</Th>
                <Th className="text-right">{t("Total")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.por_dependiente.map((d) => (
                <TableRow key={d.dependiente}>
                  <Td className="text-surface-100 font-medium">{d.dependiente || t("Sin especificar")}</Td>
                  <Td className="text-right text-surface-400">{d.num_ventas}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(d.efectivo)}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(d.transferencia)}</Td>
                  <Td className="text-right font-mono text-surface-100 font-bold">${fmt2(d.total)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CollapsibleSection>
      )}

      <CollapsibleSection
        title={t("Productos vendidos")}
        icon={ShoppingCart}
        defaultOpen={true}
        badge={(caja?.productos || []).length > 0 ? <Badge variant="secondary" size="sm">{caja.productos.length}</Badge> : null}
      >
        {(caja?.productos || []).length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin productos vendidos en este filtro.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Producto")}</Th>
                <Th className="text-right">{t("Cantidad")}</Th>
                <Th className="text-right">{t("Importe")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.productos.map((p) => (
                <TableRow key={p.product_id}>
                  <Td className="text-surface-100 font-medium">{p.nombre}</Td>
                  <Td className="text-right text-surface-200">{fmt2(p.cantidad)} {p.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(p.importe)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>

      <CollapsibleSection
        title={t("Existencias y recaudado del día")}
        icon={Package}
        defaultOpen={false}
        storageKey={STORAGE_EXISTENCIAS}
        badge={<Badge variant="secondary" size="sm">{filasExistencias.length}</Badge>}
        action={(
          <Button
            size="sm"
            variant={soloVendidas ? "primary" : "outline"}
            icon={Filter}
            onClick={() => setSoloVendidas((v) => !v)}
          >
            {t("Solo vendidas")}
          </Button>
        )}
      >
        {cargandoExistencias ? (
          <p className="text-sm text-surface-500">…</p>
        ) : filasExistencias.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin existencias para mostrar.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Producto")}</Th>
                <Th className="text-right">{t("Cantidad Inicial")}</Th>
                <Th className="text-right">{t("Vendidas")}</Th>
                <Th className="text-right">{t("Restantes")}</Th>
                <Th className="text-right">{t("Subtotal")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {filasExistencias.map((e) => (
                <TableRow key={e.product_id}>
                  <Td className="text-surface-100 font-medium">
                    <span className="inline-flex items-center gap-2">
                      {e.nombre}
                      {e.es_estimado && <Badge variant="warning" size="sm">{t("Estimado")}</Badge>}
                    </span>
                  </Td>
                  <Td className="text-right font-mono text-surface-300">
                    {e.es_estimado ? "≈ " : ""}{fmt2(e.inicial)} {e.unidad_medida}
                  </Td>
                  <Td className="text-right font-mono text-surface-200">{fmt2(e.vendidas)} {e.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">{fmt2(e.restantes)} {e.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(e.importe || 0)}</Td>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <Td colSpan={4} className="text-surface-100 font-semibold">{t("Total recaudado")}</Td>
                <Td className="text-right font-mono text-surface-50 font-bold">${fmt2(totalRecaudado)}</Td>
              </TableRow>
            </TableFooter>
          </Table>
        )}
        {totalPorCobrar > 0.005 && (
          <p className="text-xs text-warning-400/90 mt-3">
            {t("Por cobrar (fiado)")}: ${fmt2(totalPorCobrar)} · {t("No cuenta como recaudado hasta cobrarse.")}
          </p>
        )}
        {filtrado && (
          <p className="text-xs text-surface-500 mt-3">
            {t("Las ventas se filtran por dependiente; el inicial y los restantes son del negocio completo.")}
          </p>
        )}
      </CollapsibleSection>

      {(caja?.pendientes || []).length > 0 && (
        <CollapsibleSection
          title={t("Fiados (falta cobrar)")}
          icon={AlertCircle}
          defaultOpen={true}
          badge={<Badge variant="warning" size="sm">{caja.pendientes.length}</Badge>}
        >
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Cliente")}</Th>
                <Th className="text-right">{t("Total")}</Th>
                <Th className="text-left">{t("Dependiente")}</Th>
                <Th className="text-right">{t("Fecha")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.pendientes.map((p) => (
                <TableRow key={p.id}>
                  <Td className="text-surface-100 font-medium">{p.cliente || t("Sin nombre")}</Td>
                  <Td className="text-right font-mono text-warning-400">${fmt2(p.total)}</Td>
                  <Td className="text-surface-400">{p.dependiente || t("Sin especificar")}</Td>
                  <Td className="text-right text-surface-500 font-mono text-xs">{(p.created_at || "").slice(0, 10)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CollapsibleSection>
      )}

      <CollapsibleSection
        title={t("Ventas del día")}
        defaultOpen={false}
        icon={CreditCard}
        action={(caja?.ventas || []).length > 0 && (
          <Badge variant="secondary" size="sm">{t("{n} venta(s)", { n: caja.ventas.length })}</Badge>
        )}
      >
        {(caja?.ventas || []).length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin ventas en este filtro.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Hora")}</Th>
                <Th className="text-left">{t("Dependiente")}</Th>
                <Th className="text-left">{t("Pago")}</Th>
                <Th className="text-right">{t("Efectivo")}</Th>
                <Th className="text-right">{t("Transferencia")}</Th>
                <Th className="text-right">{t("Total")}</Th>
                <Th className="text-right">{t("Estado")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.ventas.map((v) => {
                const pago = badgePago(v.modo_pago, v.metodo_pago);
                return (
                  <TableRow key={v.id}>
                    <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{horaCorta(v.created_at)}</Td>
                    <Td className="text-surface-200">{v.dependiente || t("Sin especificar")}</Td>
                    <Td>
                      <Badge variant={pago.variant} size="sm">{t(pago.label)}</Badge>
                      {v.referencia_pago && (
                        <p className="text-[10px] text-surface-500 font-mono mt-1">{v.referencia_pago}</p>
                      )}
                    </Td>
                    <Td className="text-right font-mono text-surface-200">${fmt2(v.monto_efectivo)}</Td>
                    <Td className="text-right font-mono text-surface-200">${fmt2(v.monto_transferencia)}</Td>
                    <Td className="text-right font-mono text-surface-100 font-bold">${fmt2(v.total)}</Td>
                    <Td className="text-right">
                      <Badge variant={v.estado === "pendiente" ? "warning" : "success"} size="sm">
                        {v.estado === "pendiente" ? t("Pendiente") : t("Cobrada")}
                      </Badge>
                    </Td>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>
    </div>
  );
}
