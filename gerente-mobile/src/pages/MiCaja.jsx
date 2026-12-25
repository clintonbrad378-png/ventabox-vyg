import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Banknote, Calculator, Clock, Lock, Package, RefreshCw, ShoppingCart, Unlock, Wallet,
} from "lucide-react";
import {
  Badge, Button, CollapsibleSection, ConfirmDialog, Input, PageHeader, SectionCard, Select,
  Table, TableBody, TableHeader, TableRow, Td, Th,
} from "../components/ui";
import { useToast } from "../hooks/useToast";
import { useLang } from "../i18n";
import { useEspejoOps } from "../hooks/useEspejoOps";
import { encolarOp } from "../utils/ops";
import { fmt2, parseNum } from "../utils/numbers";
import { fechaLocal } from "../utils/date";
import ConteoDenominaciones from "./components/ConteoDenominaciones";
import WifiCajaCard from "./components/WifiCajaCard";

// Denominaciones del peso cubano para el arqueo (igual que la app grande).
const DENOMINACIONES = [1000, 500, 200, 100, 50, 20, 10, 5, 3, 1];

function Stat({ label, value, tone = "text-surface-100" }) {
  return (
    <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-3">
      <p className="text-[11px] leading-tight text-surface-400">{label}</p>
      <p className={`mt-1 font-mono text-sm font-semibold tabular-nums ${tone}`}>{value}</p>
    </div>
  );
}

// Etiqueta del tipo de movimiento de caja.
function etiquetaMovimiento(tipo, t) {
  if (tipo === "ingreso") return t("Ingreso");
  if (tipo === "retiro") return t("Retiro");
  return t("Gasto de caja");
}

// Etiqueta del modo de pago de una venta de la PC.
function etiquetaModoPago(modo, t) {
  switch (modo) {
    case "efectivo":
      return t("Efectivo");
    case "transferencia":
      return t("Transferencia");
    case "credito":
      return t("Fiado");
    case "mixto":
      return t("Mixto");
    default:
      return modo || t("Efectivo");
  }
}

// Mi Caja móvil (Fase 3): la caja que manda es la de la PC. El teléfono muestra
// el espejo del turno (`/api/estado`), encola movimientos (`sync_ops`) y opera
// apertura/cierre en vivo contra la computadora.
export default function MiCaja() {
  const { t } = useLang();
  const { success, error, warning } = useToast();
  const sync = useEspejoOps();
  const hoy = fechaLocal();

  const [resumen, setResumen] = useState(null);
  const [existencias, setExistencias] = useState([]);
  const [cargandoResumen, setCargandoResumen] = useState(true);
  const [cargandoExistencias, setCargandoExistencias] = useState(true);

  const [fondoInicial, setFondoInicial] = useState("");

  const [movTipo, setMovTipo] = useState("ingreso");
  const [movMonto, setMovMonto] = useState("");
  const [movDescripcion, setMovDescripcion] = useState("");
  const [registrando, setRegistrando] = useState(false);

  const [conteo, setConteo] = useState({});
  const [usarConteo, setUsarConteo] = useState(true);
  const [contadoManual, setContadoManual] = useState("");
  const [notasCierre, setNotasCierre] = useState("");
  const [confirmarCierre, setConfirmarCierre] = useState(false);
  const [cerrando, setCerrando] = useState(false);
  const [verificando, setVerificando] = useState(false);
  // Guardas síncronas contra doble toque: el estado de React se aplica después
  // del handler y dos toques rápidos podrían abrir/cerrar/enviar dos veces.
  const abriendoRef = useRef(false);
  const cerrandoRef = useRef(false);
  const registrandoRef = useRef(false);

  const cargarResumen = useCallback(async () => {
    setCargandoResumen(true);
    try {
      setResumen(await invoke("resumen_caja", { fecha: hoy, dependiente: null }));
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargandoResumen(false);
    }
  }, [error, hoy]);

  const cargarExistencias = useCallback(async () => {
    setCargandoExistencias(true);
    try {
      const res = await invoke("existencias_dia", { fecha: hoy, dependiente: null });
      setExistencias(Array.isArray(res) ? res : []);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargandoExistencias(false);
    }
  }, [error, hoy]);

  useEffect(() => {
    cargarResumen();
    cargarExistencias();
  }, [cargarResumen, cargarExistencias]);

  // ── Espejo de la caja de la PC ─────────────────────────────────────
  const cajaPc = sync.datos.caja && typeof sync.datos.caja === "object" ? sync.datos.caja : null;
  const sesionPc = cajaPc?.sesion || null;
  const sesionesPc = Array.isArray(cajaPc?.sesiones) ? cajaPc.sesiones : [];
  const ventasHoy = Array.isArray(sync.datos.ventas_hoy) ? sync.datos.ventas_hoy : null;
  const esperadoPc = Number(sesionPc?.esperado_actual) || 0;
  const movimientosPc = Array.isArray(sesionPc?.movimientos) ? sesionPc.movimientos : [];
  const opsCaja = sync.ops.filter((o) => o.tipo === "caja_movimiento").length;

  const totalDenominaciones = useMemo(
    () => DENOMINACIONES.reduce((s, d) => s + d * (parseInt(conteo[d], 10) || 0), 0),
    [conteo]
  );
  const efectivoContado = usarConteo ? totalDenominaciones : parseNum(contadoManual);
  const diferencia = efectivoContado - esperadoPc;
  const conteoVacio = DENOMINACIONES.every((d) => !String(conteo[d] ?? "").trim());
  const sinConteo = (usarConteo && conteoVacio) || (!usarConteo && !String(contadoManual).trim());

  const k = resumen?.kpis || null;
  const totalRecaudadoExistencias = existencias.reduce((s, e) => s + (Number(e.importe) || 0), 0);

  async function abrirTurnoPc() {
    if (abriendoRef.current) return;
    const fondo = parseNum(fondoInicial) || 0;
    if (fondo < 0) {
      error(t("El fondo inicial no puede ser negativo"));
      return;
    }
    abriendoRef.current = true;
    try {
      const r = await sync.operarCaja("caja_apertura", { fondo_inicial: fondo, usuario: null });
      if (r) setFondoInicial("");
    } finally {
      abriendoRef.current = false;
    }
  }

  async function verificarCuadre() {
    if (sinConteo) {
      error(t("Ingresa el conteo de billetes"));
      return;
    }
    if (!usarConteo) {
      const manual = parseNum(contadoManual);
      if (!Number.isFinite(manual)) {
        error(t("El efectivo contado no es un número válido"));
        return;
      }
      if (manual < 0) {
        error(t("El efectivo contado no puede ser negativo"));
        return;
      }
    }
    setVerificando(true);
    try {
      // El esperado del espejo puede estar viejo: se baja el estado antes de
      // comparar y, si falla, no se muestra un cuadre con cifras viejas.
      const foto = await sync.sincronizarEstado(null, { silencioso: true });
      if (!foto) return;
      const sesionFresca = foto.espejo.datos.caja?.sesion;
      if (!sesionFresca) {
        error(t("No hay turno abierto en la PC."));
        return;
      }
      const esperado = Number(sesionFresca.esperado_actual) || 0;
      const dif = efectivoContado - esperado;
      if (Math.abs(dif) <= 0.005) {
        success(t("Cuadre correcto"));
      } else if (dif < 0) {
        error(t("Falta dinero: {monto}", { monto: fmt2(Math.abs(dif)) }));
      } else {
        warning(t("Sobra dinero: {monto}", { monto: fmt2(dif) }));
      }
    } finally {
      setVerificando(false);
    }
  }

  // Abre el diálogo de cierre con el esperado recién bajado de la PC: la
  // diferencia que se confirma no depende de una sincronización vieja.
  async function pedirCierre() {
    if (sinConteo) {
      error(t("Ingresa el conteo de billetes"));
      return;
    }
    if (!usarConteo) {
      const manual = parseNum(contadoManual);
      if (!Number.isFinite(manual)) {
        error(t("El efectivo contado no es un número válido"));
        return;
      }
      if (manual < 0) {
        error(t("El efectivo contado no puede ser negativo"));
        return;
      }
    }
    if (cerrandoRef.current) return;
    cerrandoRef.current = true;
    setCerrando(true);
    try {
      const foto = await sync.sincronizarEstado(null, { silencioso: true });
      if (!foto) return;
      if (!foto.espejo.datos.caja?.sesion) {
        error(t("No hay turno abierto en la PC."));
        return;
      }
      setConfirmarCierre(true);
    } finally {
      cerrandoRef.current = false;
      setCerrando(false);
    }
  }

  async function cerrarTurnoPc() {
    if (cerrandoRef.current) return;
    if (sinConteo) {
      error(t("Ingresa el conteo de billetes"));
      return;
    }
    if (!usarConteo) {
      const manual = parseNum(contadoManual);
      if (!Number.isFinite(manual)) {
        error(t("El efectivo contado no es un número válido"));
        return;
      }
      if (manual < 0) {
        error(t("El efectivo contado no puede ser negativo"));
        return;
      }
    }
    cerrandoRef.current = true;
    setCerrando(true);
    try {
      // Última foto antes de cerrar: si no se puede, no se opera a ciegas.
      const foto = await sync.sincronizarEstado(null, { silencioso: true });
      if (!foto) return;
      if (!foto.espejo.datos.caja?.sesion) {
        error(t("No hay turno abierto en la PC."));
        setConfirmarCierre(false);
        return;
      }
      const r = await sync.operarCaja("caja_cierre", {
        efectivo_contado: efectivoContado,
        notas: notasCierre.trim() || null,
      });
      if (r) {
        setConteo({});
        setUsarConteo(true);
        setContadoManual("");
        setNotasCierre("");
        setConfirmarCierre(false);
      }
    } finally {
      cerrandoRef.current = false;
      setCerrando(false);
    }
  }

  async function registrarMovimiento() {
    if (registrandoRef.current) return;
    const monto = parseNum(movMonto) || 0;
    if (!(monto > 0)) {
      error(t("El monto debe ser mayor a 0"));
      return;
    }
    registrandoRef.current = true;
    setRegistrando(true);
    try {
      await encolarOp("caja_movimiento", {
        tipo: movTipo,
        monto,
        descripcion: movDescripcion.trim() || null,
      });
      success(t("Movimiento en cola para la PC"));
      setMovMonto("");
      setMovDescripcion("");
      await sync.refrescar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      registrandoRef.current = false;
      setRegistrando(false);
    }
  }

  function refrescarTodo() {
    cargarResumen();
    cargarExistencias();
    sync.refrescar();
  }

  return (
    <div className="p-4 space-y-4">
      <PageHeader
        icon={Wallet}
        title={t("Mi Caja")}
        subtitle={t("Turno, movimientos y arqueo del día")}
        actions={
          <Button
            variant="outline"
            size="sm"
            icon={RefreshCw}
            onClick={refrescarTodo}
            disabled={cargandoResumen || cargandoExistencias}
          >
            {t("Actualizar")}
          </Button>
        }
      />

      {/* ── Turno de la PC (espejo) ──────────────────────────────────── */}
      <SectionCard
        title={t("Turno en la PC")}
        icon={Banknote}
        contentClassName="space-y-4"
        action={
          <div className="flex items-center gap-1.5">
            <Badge variant={sesionPc ? "success" : "secondary"} size="sm">
              {sesionPc ? t("Caja abierta") : t("Caja cerrada")}
            </Badge>
            <button
              type="button"
              onClick={() => sync.sincronizarEstado()}
              disabled={sync.sincronizando}
              aria-label={t("Actualizar desde la PC")}
              className="rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700 disabled:opacity-50"
            >
              <RefreshCw size={16} className={sync.sincronizando ? "animate-spin" : ""} />
            </button>
          </div>
        }
      >
        {!sync.hayDestino && (
          <p className="rounded-xl border border-warning-500/30 bg-warning-500/5 px-3 py-2 text-xs text-warning-400">
            {t("Configura el WiFi en Ajustes para operar la caja de la PC.")}
          </p>
        )}

        {!sync.cargado ? (
          <p className="text-sm text-surface-500">…</p>
        ) : !sesionPc ? (
          <div className="space-y-3">
            <p className="text-sm text-surface-500">{t("No hay turno abierto en la PC.")}</p>
            {!sync.actualizado.caja && (
              <p className="text-xs text-surface-500">
                {t("Aún no hay datos de la PC: actualiza con el botón de refresco.")}
              </p>
            )}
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
            <Button
              variant="primary"
              icon={Unlock}
              onClick={abrirTurnoPc}
              isLoading={sync.operandoCaja}
              disabled={!sync.hayDestino}
              fullWidth
            >
              {t("Abrir turno en la PC")}
            </Button>
            <p className="text-xs text-surface-500">
              {t("El fondo inicial es el efectivo de cambio con el que abre la caja en la computadora.")}
            </p>
          </div>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-surface-400">
              <span>
                {t("Abierta:")} <span className="font-mono text-surface-200">{sesionPc.abierta_at}</span>
              </span>
              {sesionPc.usuario && (
                <span>
                  {t("Usuario:")} <span className="text-surface-200">{sesionPc.usuario}</span>
                </span>
              )}
            </div>

            <div className="grid grid-cols-2 gap-2">
              <Stat label={t("Fondo inicial")} value={`$${fmt2(sesionPc.fondo_inicial)}`} />
              <Stat label={t("Ventas en efectivo")} value={`$${fmt2(sesionPc.ventas_efectivo)}`} tone="text-success-400" />
              <Stat label={t("Abonos en efectivo")} value={`$${fmt2(sesionPc.cobros_credito_efectivo)}`} tone="text-warning-400" />
              <Stat label={t("Ingresos")} value={`$${fmt2(sesionPc.ingresos)}`} />
              <Stat label={t("Retiros")} value={`$${fmt2(sesionPc.retiros)}`} />
              <Stat label={t("Gastos de caja")} value={`$${fmt2(sesionPc.gastos)}`} tone="text-danger-400" />
            </div>

            <div className="flex items-center justify-between gap-3 rounded-2xl border border-success-500/30 bg-success-500/5 p-4">
              <div className="min-w-0">
                <p className="text-sm text-surface-300">{t("Efectivo esperado en caja")}</p>
                <p className="text-[11px] text-surface-500">
                  {t("Fondo + ventas en efectivo + abonos en efectivo + ingresos − retiros − gastos")}
                </p>
              </div>
              <p className="shrink-0 font-mono text-2xl font-bold text-success-400 tabular-nums">
                ${fmt2(esperadoPc)}
              </p>
            </div>

            <div className="space-y-2">
              <p className="text-xs font-semibold text-surface-200">{t("Movimientos del turno")}</p>
              {movimientosPc.length === 0 ? (
                <p className="text-sm text-surface-500">{t("Sin movimientos en este turno.")}</p>
              ) : (
                <Table>
                  <TableHeader>
                    <TableRow>
                      <Th className="text-left">{t("Hora")}</Th>
                      <Th className="text-left">{t("Tipo")}</Th>
                      <Th className="text-right">{t("Monto")}</Th>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {movimientosPc.map((m) => (
                      <TableRow key={m.id}>
                        <Td className="whitespace-nowrap font-mono text-xs text-surface-400">
                          {(m.created_at || "").slice(11, 16)}
                        </Td>
                        <Td className="text-surface-300">
                          <span className="block">{etiquetaMovimiento(m.tipo, t)}</span>
                          {m.descripcion && (
                            <span className="block text-[11px] text-surface-500">{m.descripcion}</span>
                          )}
                        </Td>
                        <Td
                          className={`text-right font-mono tabular-nums ${
                            m.tipo === "ingreso" ? "text-success-400" : "text-danger-400"
                          }`}
                        >
                          {m.tipo === "ingreso" ? "+" : "−"}${fmt2(m.monto)}
                        </Td>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              )}
            </div>
          </>
        )}
      </SectionCard>

      {/* ── Movimiento de caja (se encola para la PC) ───────────────── */}
      <SectionCard
        title={t("Registrar movimiento")}
        icon={Calculator}
        contentClassName="space-y-3"
      >
        <p className="text-xs text-surface-500">
          {t("El movimiento se encola y la PC lo aplica al enviar las operaciones.")}
        </p>
        <div className="grid grid-cols-2 gap-2">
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
          <div className="col-span-2">
            <Input
              value={movDescripcion}
              onChange={(e) => setMovDescripcion(e.target.value)}
              placeholder={t("Descripción (opcional)")}
            />
          </div>
          <Button
            variant="outline"
            onClick={registrarMovimiento}
            isLoading={registrando}
            disabled={!sesionPc}
            className="col-span-2"
            fullWidth
          >
            {t("Encolar movimiento")}
          </Button>
        </div>
        {!sesionPc && sync.cargado && (
          <p className="text-[11px] text-warning-400">
            {t("El turno de la PC debe estar abierto para que el movimiento se aplique.")}
          </p>
        )}
        {opsCaja > 0 && (
          <p className="text-[11px] text-warning-400">
            {t("{n} movimiento(s) de caja en cola. Envíalos desde Ajustes → Estado de la PC y operaciones.", { n: opsCaja })}
          </p>
        )}
      </SectionCard>

      {/* ── Arqueo y cierre del turno de la PC ───────────────────────── */}
      {sesionPc && (
        <CollapsibleSection
          title={t("Arqueo y cierre de la PC")}
          icon={Calculator}
          defaultOpen={false}
          contentClassName="p-4"
          onToggle={(abierto) => { if (abierto) sync.sincronizarEstado(); }}
        >
          <div className="space-y-3">
            <div className="flex items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
              <span className="text-xs text-surface-400">{t("Efectivo esperado (VentaBox)")}</span>
              <span className="font-mono font-bold text-surface-50">${fmt2(esperadoPc)}</span>
            </div>

            <ConteoDenominaciones
              denominaciones={DENOMINACIONES}
              conteo={conteo}
              onChange={(d, valor) => setConteo((prev) => ({ ...prev, [d]: valor }))}
            />

            <Input
              label={t("Efectivo contado")}
              type="number"
              inputMode="decimal"
              step="0.01"
              min="0"
              value={usarConteo ? totalDenominaciones.toFixed(2) : contadoManual}
              onChange={(e) => {
                setUsarConteo(false);
                setContadoManual(e.target.value);
              }}
            />
            {!usarConteo && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  setUsarConteo(true);
                  setContadoManual("");
                }}
              >
                {t("Usar total por denominaciones")}
              </Button>
            )}

            <div className="flex items-center justify-between rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
              <span className="text-xs text-surface-400">
                {usarConteo ? t("Total contado (denominaciones)") : t("Total contado (manual)")}
              </span>
              <span className="font-mono font-bold text-surface-50 tabular-nums">${fmt2(efectivoContado)}</span>
            </div>

            {sinConteo ? (
              <div className="flex items-center justify-between rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
                <span className="text-xs text-surface-400">{t("Diferencia (contado − esperado)")}</span>
                <span className="text-xs text-surface-500">{t("Sin conteo aún")}</span>
              </div>
            ) : (
              <div
                className={`rounded-xl border px-3 py-2 ${
                  Math.abs(diferencia) <= 0.005
                    ? "border-success-500/30 bg-success-500/5"
                    : diferencia > 0
                      ? "border-warning-500/30 bg-warning-500/5"
                      : "border-danger-500/30 bg-danger-500/5"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs text-surface-300">{t("Diferencia (contado − esperado)")}</span>
                  <span
                    className={`font-mono text-lg font-bold tabular-nums ${
                      Math.abs(diferencia) <= 0.005
                        ? "text-success-400"
                        : diferencia > 0
                          ? "text-warning-400"
                          : "text-danger-400"
                    }`}
                  >
                    ${fmt2(diferencia)}
                  </span>
                </div>
                <p
                  className={`mt-1 text-[11px] font-medium ${
                    Math.abs(diferencia) <= 0.005
                      ? "text-success-400"
                      : diferencia > 0
                        ? "text-warning-400"
                        : "text-danger-400"
                  }`}
                >
                  {Math.abs(diferencia) <= 0.005
                    ? t("Cuadre correcto")
                    : diferencia > 0
                      ? t("Sobra dinero: {monto}", { monto: fmt2(diferencia) })
                      : t("Falta dinero: {monto}", { monto: fmt2(Math.abs(diferencia)) })}
                </p>
              </div>
            )}

            {conteoVacio && usarConteo && (
              <p className="text-[11px] text-surface-500">
                {t("Aún no hay conteo. Cuenta los billetes por denominación.")}
              </p>
            )}

            <Input
              label={t("Notas del cierre (opcional)")}
              value={notasCierre}
              onChange={(e) => setNotasCierre(e.target.value)}
            />

            <div className="grid grid-cols-2 gap-2">
              <Button variant="outline" onClick={verificarCuadre} isLoading={verificando}>
                {t("Verificar cuadre")}
              </Button>
              <Button
                variant="danger"
                icon={Lock}
                onClick={pedirCierre}
                isLoading={cerrando}
                disabled={sinConteo || !sync.hayDestino}
              >
                {t("Cerrar turno en la PC")}
              </Button>
            </div>
          </div>
        </CollapsibleSection>
      )}

      {/* ── Historial de cierres (sesiones de la PC) ────────────────── */}
      <CollapsibleSection
        title={t("Historial de cierres de caja")}
        icon={Clock}
        defaultOpen={false}
        contentClassName="p-4"
        badge={sesionesPc.length > 0 ? <Badge variant="secondary" size="sm">{sesionesPc.length}</Badge> : null}
      >
        {sesionesPc.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Aún no hay cierres de caja")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Cierre")}</Th>
                <Th className="text-right">{t("Esperado")}</Th>
                <Th className="text-right">{t("Contado")}</Th>
                <Th className="text-right">{t("Diferencia")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {sesionesPc.map((s) => {
                const dif = Number(s.diferencia) || 0;
                return (
                  <TableRow key={s.id}>
                    <Td className="whitespace-nowrap font-mono text-xs text-surface-400">
                      <span className="block">{(s.cerrada_at || s.abierta_at || "").slice(5, 16)}</span>
                      {s.estado === "abierta" && (
                        <Badge variant="success" size="sm" className="mt-1">{t("Abierta")}</Badge>
                      )}
                    </Td>
                    <Td className="text-right font-mono text-xs text-surface-300">
                      {s.efectivo_esperado == null ? "—" : `$${fmt2(s.efectivo_esperado)}`}
                    </Td>
                    <Td className="text-right font-mono text-xs text-surface-100">
                      {s.efectivo_contado == null ? "—" : `$${fmt2(s.efectivo_contado)}`}
                    </Td>
                    <Td
                      className={`text-right font-mono text-xs font-semibold ${
                        s.diferencia == null
                          ? "text-surface-500"
                          : Math.abs(dif) <= 0.005
                            ? "text-success-400"
                            : dif > 0
                              ? "text-primary-400"
                              : "text-danger-400"
                      }`}
                    >
                      {s.diferencia == null ? "—" : `$${fmt2(dif)}`}
                    </Td>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>

      {/* ── Ventas del día (de la PC) ───────────────────────────────── */}
      <CollapsibleSection
        title={t("Ventas del día")}
        icon={ShoppingCart}
        defaultOpen={false}
        contentClassName="p-4"
        badge={<Badge variant="secondary" size="sm">{ventasHoy?.length ?? 0}</Badge>}
      >
        {ventasHoy === null ? (
          <p className="text-sm text-surface-500">
            {t("Aún no hay datos de la PC: actualiza con el botón de refresco.")}
          </p>
        ) : ventasHoy.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin ventas registradas hoy en la PC.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Venta")}</Th>
                <Th className="text-right">{t("Total")}</Th>
                <Th className="text-left">{t("Pago")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {ventasHoy.map((v) => (
                <TableRow key={v.id}>
                  <Td className="text-surface-300">
                    <span className="block font-mono text-xs">#{v.id}</span>
                    <span className="block text-[11px] text-surface-500">
                      {(v.created_at || "").slice(11, 16)}
                      {v.dependiente ? ` · ${v.dependiente}` : ""}
                    </span>
                  </Td>
                  <Td className="text-right font-mono text-xs font-semibold text-surface-100 tabular-nums">
                    ${fmt2(v.total)}
                  </Td>
                  <Td className="text-surface-400">
                    <span className="block text-xs">{etiquetaModoPago(v.modo_pago, t)}</span>
                    <span className="block text-[11px] text-surface-500">{v.estado}</span>
                  </Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>

      {/* ── Dinero de hoy (resumen_caja local) ──────────────────────── */}
      <SectionCard title={t("Dinero de hoy")} icon={Banknote}>
        <div className="grid grid-cols-2 gap-3">
          <div className="rounded-2xl border border-surface-700 bg-surface-900/40 p-3">
            <p className="text-xs text-surface-400">{t("Total recaudado")}</p>
            <p className="mt-1 font-mono text-xl font-bold text-surface-50 tabular-nums">
              {cargandoResumen ? "…" : `$${fmt2(k?.total_recaudado || 0)}`}
            </p>
            <p className="mt-1 text-[11px] text-surface-500">
              {t("{n} venta(s)", { n: k?.num_ventas || 0 })}
            </p>
          </div>
          <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-3">
            <p className="text-xs text-surface-400">{t("Efectivo en caja")}</p>
            <p className="mt-1 font-mono text-xl font-bold text-success-400 tabular-nums">
              {cargandoResumen ? "…" : `$${fmt2(k?.total_efectivo || 0)}`}
            </p>
          </div>
          <div className="rounded-2xl border border-primary-500/30 bg-primary-500/5 p-3">
            <p className="text-xs text-surface-400">{t("Transferencias")}</p>
            <p className="mt-1 font-mono text-xl font-bold text-primary-400 tabular-nums">
              {cargandoResumen ? "…" : `$${fmt2(k?.total_transferencia || 0)}`}
            </p>
          </div>
          <div
            className={`rounded-2xl border p-3 ${
              (k?.num_pendientes || 0) > 0
                ? "border-warning-500/30 bg-warning-500/5"
                : "border-surface-700 bg-surface-900/40"
            }`}
          >
            <p className="text-xs text-surface-400">{t("Falta por cobrar (fiado)")}</p>
            <p className="mt-1 font-mono text-xl font-bold text-warning-400 tabular-nums">
              {cargandoResumen ? "…" : `$${fmt2(k?.pendiente_total || 0)}`}
            </p>
            <p className="mt-1 text-[11px] text-surface-500">
              {t("{n} por cobrar", { n: k?.num_pendientes || 0 })}
            </p>
          </div>
        </div>
      </SectionCard>

      {/* ── Existencias del día ─────────────────────────────────────── */}
      <CollapsibleSection
        title={t("Existencias del día")}
        icon={Package}
        defaultOpen={false}
        contentClassName="p-4"
        badge={<Badge variant="secondary" size="sm">{existencias.length}</Badge>}
      >
        {cargandoExistencias ? (
          <p className="text-sm text-surface-500">…</p>
        ) : existencias.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin existencias para mostrar.")}</p>
        ) : (
          <>
            <div className="divide-y divide-surface-700/50">
              {existencias.map((e) => (
                <div key={e.product_id} className="flex items-start justify-between gap-3 py-2.5">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium text-surface-100">
                      {e.nombre}
                      {e.es_estimado && (
                        <Badge variant="warning" size="sm" className="ml-2">
                          {t("Estimado")}
                        </Badge>
                      )}
                    </p>
                    <p className="mt-0.5 font-mono text-[11px] text-surface-500">
                      {t("Inicial")} {fmt2(e.inicial)} · {t("Vendidas")} {fmt2(e.vendidas)} ·{" "}
                      {t("Restantes")} {fmt2(e.restantes)} {e.unidad_medida}
                    </p>
                  </div>
                  <p className="shrink-0 font-mono text-sm font-semibold text-surface-100 tabular-nums">
                    ${fmt2(e.importe)}
                  </p>
                </div>
              ))}
            </div>
            <div className="mt-3 flex items-center justify-between rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2">
              <span className="text-xs text-surface-400">{t("Total recaudado")}</span>
              <span className="font-mono font-bold text-surface-50 tabular-nums">
                ${fmt2(totalRecaudadoExistencias)}
              </span>
            </div>
          </>
        )}
      </CollapsibleSection>

      {/* ── Sincronización WiFi (solo cliente: el teléfono envía) ─────── */}
      <WifiCajaCard />

      <ConfirmDialog
        isOpen={confirmarCierre}
        onClose={() => { if (!cerrando) setConfirmarCierre(false); }}
        onConfirm={cerrarTurnoPc}
        title={t("Cerrar turno en la PC")}
        message={t(
          "Se cerrará el turno en la PC con {contado} contado (esperado {esperado}). Diferencia: {diferencia}. ¿Confirmas?",
          {
            contado: `$${fmt2(efectivoContado)}`,
            esperado: `$${fmt2(esperadoPc)}`,
            diferencia: `$${fmt2(diferencia)}`,
          }
        )}
        confirmText={t("Cerrar turno en la PC")}
        variant="danger"
        isLoading={cerrando}
      />
    </div>
  );
}
