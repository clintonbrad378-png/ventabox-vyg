import { useState, useEffect, useCallback, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Wallet, RefreshCw, Banknote, CreditCard, ShoppingCart, AlertCircle, Lock, Package, Filter, Clock, Calculator, Unlock, FileText, FileSpreadsheet } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang, localeLang } from "../i18n";
import { useAuth } from "../context/AuthContext";
import { fmt2, a2 } from "../utils/numbers";
import { etiquetaMetodo, monedaBase } from "../utils/pagos";
import { fechaLocal } from "../utils/date";
import { exportarDocumento, claveGuardado } from "../utils/exportar";
import WifiCajaCard from "./components/WifiCajaCard";
import ConteoDenominaciones from "./components/ConteoDenominaciones";
import {
  Button, Input, Select, SectionCard, Badge,
  Table, TableHeader, TableBody, TableRow, TableFooter, Th, Td, PageHeader, CollapsibleSection,
} from "../components/ui";

const STORAGE_EXISTENCIAS = "vb_caja_existencias";
const STORAGE_CONTABILIDAD = "vb_caja_contabilidad";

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

// Denominaciones físicas (billetes y monedas) según la moneda base configurada:
// - CUP: billetes grandes (20000, 5000, 2000) + pesos + centavos.
// - USD/MLC/EUR: serie estándar (incluye el cuarto de dólar) + centavos.
// El conteo cuenta piezas enteras; el valor de cada pieza puede tener centavos.
const DENOMINACIONES_POR_MONEDA = {
  CUP: [20000, 5000, 2000, 1000, 500, 200, 100, 50, 20, 10, 5, 3, 1, 0.5, 0.2, 0.1, 0.05, 0.01],
  USD: [100, 50, 20, 10, 5, 2, 1, 0.5, 0.25, 0.1, 0.05, 0.01],
  MLC: [100, 50, 20, 10, 5, 2, 1, 0.5, 0.25, 0.1, 0.05, 0.01],
  EUR: [100, 50, 20, 10, 5, 2, 1, 0.5, 0.25, 0.1, 0.05, 0.01],
};

// Fallback a CUP si la moneda configurada no está en el mapa (mismo criterio
// que monedaBase() en utils/pagos.js).
function denominacionesDe(moneda) {
  return DENOMINACIONES_POR_MONEDA[moneda] || DENOMINACIONES_POR_MONEDA.CUP;
}

export default function MiCaja() {
  const { success, error, warning } = useToast();
  const { t, lang } = useLang();
  const { usuario } = useAuth();
  const [fecha, setFecha] = useState(hoyISO());
  const [dependiente, setDependiente] = useState("");
  const [caja, setCaja] = useState(null);
  const [loading, setLoading] = useState(true);
  const [soloVendidas, setSoloVendidas] = useState(false);
  const [existencias, setExistencias] = useState([]);
  const [cargandoExistencias, setCargandoExistencias] = useState(false);
  const [exportandoExistencias, setExportandoExistencias] = useState(null); // "pdf" | "excel" | null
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
  const [monedaBaseCaja, setMonedaBaseCaja] = useState("CUP");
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

  // Si el turno cambia (se cierra o se abre otro), el conteo anterior ya no aplica.
  // Se compara el id para no borrar lo contado mientras el mismo turno se refresca.
  const turnoId = cajaTurno?.id ?? null;
  const turnoIdAnterior = useRef();
  useEffect(() => {
    if (turnoIdAnterior.current !== undefined && turnoIdAnterior.current !== turnoId) {
      setConteo({});
      setUsarConteo(true);
      setContadoManual("");
    }
    turnoIdAnterior.current = turnoId;
  }, [turnoId]);

  // Moneda base configurada; si la consulta falla se mantiene CUP.
  // El conteo se limpia en el mismo momento en que se fija la moneda para no
  // renderizar un frame con las claves de la lista anterior (p. ej. 100 CUP
  // tomado como 100 USD).
  useEffect(() => {
    invoke("obtener_config_moneda")
      .then((v) => {
        if (!v) return;
        setMonedaBaseCaja(monedaBase(v));
        setConteo({});
        setUsarConteo(true);
        setContadoManual("");
      })
      .catch(() => {});
  }, []);

  const denominaciones = denominacionesDe(monedaBaseCaja);

  // Salvaguarda: si la lista de denominaciones cambiara por otra vía, el
  // conteo (y el override manual) anterior ya no aplica y se limpia.
  useEffect(() => {
    setConteo({});
    setUsarConteo(true);
    setContadoManual("");
  }, [denominaciones]);

  // a2 evita el error de coma flotante al sumar denominaciones con centavos.
  const totalDenominaciones = a2(denominaciones.reduce(
    (s, d) => s + d * (parseInt(conteo[d], 10) || 0),
    0
  ));
  const efectivoContado = usarConteo ? totalDenominaciones : (parseFloat(contadoManual) || 0);
  const diferenciaPreview = cajaTurno
    ? efectivoContado - (cajaTurno.esperado_actual || 0)
    : 0;
  const conteoVacio = denominaciones.every((d) => !String(conteo[d] ?? "").trim());
  // Sin ninguna fuente de conteo: ni denominaciones ni override manual.
  const sinConteo = (usarConteo && conteoVacio) || (!usarConteo && !String(contadoManual).trim());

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
        warning(t("Caja cerrada. Sobrante: ${monto}", { monto: fmt2(dif) }));
      } else {
        error(t("Caja cerrada. Faltante: ${monto}", { monto: fmt2(Math.abs(dif)) }));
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

  function verificarCuadre() {
    if (sinConteo) {
      error(t("Ingresa el conteo de billetes"));
      return;
    }
    if (Math.abs(diferenciaPreview) <= 0.005) {
      success(t("Cuadre correcto"));
    } else if (diferenciaPreview < 0) {
      error(t("Falta dinero: ${monto}", { monto: fmt2(Math.abs(diferenciaPreview)) }));
    } else {
      warning(t("Sobra dinero: ${monto}", { monto: fmt2(diferenciaPreview) }));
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

  // Exporta lo que se ve en la tabla (respeta el filtro "Solo vendidas"),
  // con las mismas columnas y en el mismo orden. El payload se arma una sola
  // vez y sirve tanto para PDF como para Excel.
  function construirPayloadExistencias() {
    const subtitle = [
      new Date(`${fecha}T00:00:00`).toLocaleDateString(localeLang(lang), { year: "numeric", month: "long", day: "numeric" }),
      dependiente || null,
      soloVendidas ? t("Solo vendidas") : null,
    ]
      .filter(Boolean)
      .join(" · ");
    return {
      title: t("Existencias del día"),
      subtitle,
      columns: [
        { header: t("Producto"), align: "left", width: 0.28 },
        { header: t("Cantidad Inicial"), align: "right", width: 0.1 },
        { header: t("Entradas"), align: "right", width: 0.08 },
        { header: t("Vendidas"), align: "right", width: 0.08 },
        { header: t("Traslados"), align: "right", width: 0.08 },
        { header: t("Restantes"), align: "right", width: 0.08 },
        { header: t("Unidad"), align: "left", width: 0.07 },
        { header: t("P. Venta"), align: "right", width: 0.09 },
        { header: t("Subtotal"), align: "right", width: 0.14 },
      ],
      rows: filasExistencias.map((e) => [
        e.es_estimado ? `${e.nombre} (${t("Estimado")})` : e.nombre,
        // ASCII `~` en el PDF: el generador usa Helvetica (WinAnsi) y `≈` (U+2248) no existe ahí.
        `${e.es_estimado ? "~ " : ""}${fmt2(e.inicial)}`,
        fmt2(e.entradas || 0),
        fmt2(e.vendidas),
        fmt2(e.traslados || 0),
        fmt2(e.restantes),
        e.unidad_medida || "—",
        `$${fmt2(e.precio_venta || 0)}`,
        `$${fmt2(e.importe || 0)}`,
      ]),
      footer: [t("Total recaudado"), "", "", "", "", "", "", "", `$${fmt2(totalRecaudado)}`],
    };
  }

  async function exportarExistencias(formato) {
    if (filasExistencias.length === 0 || exportandoExistencias) return;
    setExportandoExistencias(formato);
    try {
      const path = await exportarDocumento(formato, construirPayloadExistencias());
      success(t(claveGuardado(formato), { ruta: path }));
    } catch (e) {
      if (e !== "Export cancelled") error(String(e));
    } finally {
      setExportandoExistencias(null);
    }
  }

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
                  <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 items-end">
                    <div>
                      <span className="text-xs text-surface-400 block mb-1">{t("Total por denominaciones")}</span>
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
                  {conteoVacio && usarConteo && (
                    <p className="text-xs text-surface-500">
                      {t("Aún no hay conteo. Cuenta los billetes en «Contabilidad de billetes».")}
                    </p>
                  )}
                  {sinConteo ? (
                    <div className="flex items-center justify-between rounded-xl border border-surface-700 bg-surface-900/40 px-4 py-3">
                      <span className="text-sm text-surface-300">{t("Diferencia (contado − esperado)")}</span>
                      <span className="text-sm text-surface-500">{t("Sin conteo aún")}</span>
                    </div>
                  ) : (
                    <div className={`flex items-center justify-between rounded-xl border px-4 py-3 ${
                      Math.abs(diferenciaPreview) <= 0.005
                        ? "border-success-500/30 bg-success-500/5"
                        : diferenciaPreview > 0
                          ? "border-warning-500/30 bg-warning-500/5"
                          : "border-danger-500/30 bg-danger-500/5"
                    }`}>
                      <span className="text-sm text-surface-300">{t("Diferencia (contado − esperado)")}</span>
                      <span className={`font-mono font-bold text-lg ${
                        Math.abs(diferenciaPreview) <= 0.005
                          ? "text-success-400"
                          : diferenciaPreview > 0
                            ? "text-warning-400"
                            : "text-danger-400"
                      }`}>
                        ${fmt2(diferenciaPreview)}
                      </span>
                    </div>
                  )}
                  <Input
                    label={t("Notas del cierre (opcional)")}
                    value={notasCierre}
                    onChange={(e) => setNotasCierre(e.target.value)}
                  />
                  <Button
                    variant="danger"
                    onClick={cerrarCaja}
                    isLoading={cerrando}
                    icon={Lock}
                    disabled={sinConteo}
                  >
                    {t("Cerrar caja")}
                  </Button>
                </div>
              )}
            </div>
          </div>
        )}
      </SectionCard>

      <CollapsibleSection
        title={`${t("Contabilidad de billetes")} (${monedaBaseCaja})`}
        icon={Calculator}
        defaultOpen={true}
        storageKey={STORAGE_CONTABILIDAD}
      >
        {!cajaTurno ? (
          <p className="text-sm text-surface-500">{t("Abre la caja para cuadrar el efectivo físico.")}</p>
        ) : (
          <div className="space-y-4">
            <div className="rounded-xl border border-surface-700 bg-surface-900/40 px-4 py-3 flex items-center justify-between gap-3 flex-wrap">
              <div>
                <p className="text-sm text-surface-300">{t("Efectivo esperado (VentaBox)")}</p>
                <p className="text-xs text-surface-500">
                  {t("Incluye fondo inicial, ventas en efectivo, abonos, ingresos, retiros y gastos de caja.")}
                </p>
              </div>
              <p className="text-2xl font-bold font-mono text-surface-50">${fmt2(cajaTurno.esperado_actual || 0)}</p>
            </div>

            <ConteoDenominaciones
              denominaciones={denominaciones}
              conteo={conteo}
              onChange={(d, valor) => setConteo((prev) => ({ ...prev, [d]: valor }))}
            />

            <div className="flex items-center justify-between rounded-xl border border-surface-700 bg-surface-900/40 px-4 py-3">
              <span className="text-sm text-surface-300">{t("Total contado")}</span>
              <span className="font-mono font-bold text-lg text-surface-50">${fmt2(totalDenominaciones)}</span>
            </div>

            {!sinConteo && (
              <div className={`rounded-xl border px-4 py-3 ${
                Math.abs(diferenciaPreview) <= 0.005
                  ? "border-success-500/30 bg-success-500/5"
                  : diferenciaPreview > 0
                    ? "border-warning-500/30 bg-warning-500/5"
                    : "border-danger-500/30 bg-danger-500/5"
              }`}>
                <p className={`text-sm font-semibold ${
                  Math.abs(diferenciaPreview) <= 0.005
                    ? "text-success-400"
                    : diferenciaPreview > 0
                      ? "text-warning-400"
                      : "text-danger-400"
                }`}>
                  {Math.abs(diferenciaPreview) <= 0.005
                    ? t("Cuadre correcto")
                    : diferenciaPreview > 0
                      ? t("Sobra dinero: ${monto}", { monto: fmt2(diferenciaPreview) })
                      : t("Falta dinero: ${monto}", { monto: fmt2(Math.abs(diferenciaPreview)) })}
                </p>
              </div>
            )}

            <Button variant="outline" onClick={verificarCuadre}>
              {t("Verificar cuadre")}
            </Button>
          </div>
        )}
      </CollapsibleSection>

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
          <div className="flex items-center gap-2">
            <Button
              size="sm"
              variant="outline"
              icon={FileText}
              onClick={() => exportarExistencias("pdf")}
              disabled={filasExistencias.length === 0 || exportandoExistencias !== null}
            >
              {exportandoExistencias === "pdf" ? t("Generando...") : t("Exportar PDF")}
            </Button>
            <Button
              size="sm"
              variant="outline"
              icon={FileSpreadsheet}
              onClick={() => exportarExistencias("excel")}
              disabled={filasExistencias.length === 0 || exportandoExistencias !== null}
            >
              {exportandoExistencias === "excel" ? t("Generando...") : t("Exportar Excel")}
            </Button>
            <Button
              size="sm"
              variant={soloVendidas ? "primary" : "outline"}
              icon={Filter}
              onClick={() => setSoloVendidas((v) => !v)}
            >
              {t("Solo vendidas")}
            </Button>
          </div>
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
                <Th className="text-right">{t("Entradas")}</Th>
                <Th className="text-right">{t("Vendidas")}</Th>
                <Th className="text-right">{t("Traslados")}</Th>
                <Th className="text-right">{t("Restantes")}</Th>
                <Th className="text-left">{t("Unidad")}</Th>
                <Th className="text-right">{t("P. Venta")}</Th>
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
                    {e.es_estimado ? "≈ " : ""}{fmt2(e.inicial)}
                  </Td>
                  <Td className="text-right font-mono text-surface-200">{fmt2(e.entradas || 0)}</Td>
                  <Td className="text-right font-mono text-surface-200">{fmt2(e.vendidas)}</Td>
                  <Td className="text-right font-mono text-surface-300">{fmt2(e.traslados || 0)}</Td>
                  <Td className="text-right font-mono text-surface-100">{fmt2(e.restantes)}</Td>
                  <Td className="text-surface-400 whitespace-nowrap">{e.unidad_medida || "—"}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(e.precio_venta || 0)}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(e.importe || 0)}</Td>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <Td colSpan={8} className="text-surface-100 font-semibold">{t("Total recaudado")}</Td>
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
        {filasExistencias.length > 0 && (
          <p className="text-xs text-surface-500 mt-3">
            {t("Entradas y traslados se cuentan desde la apertura del turno si la fecha es la del turno; si no, del día completo. No se atribuyen a dependiente.")}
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
