import { useState, useEffect, useCallback, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Wrench, Plus, RefreshCw, Pencil, Trash2, CheckCircle2, Undo2,
  Wallet, ShoppingCart, TrendingUp, AlertTriangle,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2, parseNum, a2 } from "../utils/numbers";
import { mesLocal } from "../utils/date";
import { capitalGeneral } from "../utils/capital";
import {
  Button, Input, SectionCard, Badge, Modal, ConfirmDialog,
  Table, TableHeader, TableBody, TableRow, Th, Td, KpiCard,
} from "../components/ui";

// El mes en curso está incompleto; para estimar la ganancia mensual se
// promedian los últimos meses cerrados (hasta 3) de `obtener_evolucion_mensual`.
const MESES_PROMEDIO = 3;

function money(n) {
  const v = Number(n) || 0;
  return `${v < 0 ? "-" : ""}$${fmt2(Math.abs(v))}`;
}

function MedioModal({ abierto, onCerrar, onGuardado, editando }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [nombre, setNombre] = useState("");
  const [costo, setCosto] = useState("");
  const [cantidad, setCantidad] = useState("1");
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    if (abierto) {
      setNombre(editando?.nombre || "");
      setCosto(editando ? String(editando.costo) : "");
      setCantidad(editando ? String(editando.cantidad) : "1");
    }
  }, [abierto, editando]);

  async function guardar() {
    if (!nombre.trim()) {
      error(t("El nombre es obligatorio"));
      return;
    }
    const costoNum = parseNum(costo);
    if (isNaN(costoNum) || costoNum < 0) {
      error(t("El costo debe ser un número mayor o igual a 0"));
      return;
    }
    const cantidadNum = parseNum(cantidad);
    if (!Number.isInteger(cantidadNum) || cantidadNum < 1) {
      error(t("La cantidad debe ser un entero mayor o igual a 1"));
      return;
    }
    setGuardando(true);
    try {
      if (editando) {
        await invoke("editar_medio", { id: editando.id, nombre: nombre.trim(), costo: a2(costoNum), cantidad: cantidadNum });
        success(t("Medio actualizado"));
      } else {
        await invoke("crear_medio", { nombre: nombre.trim(), costo: a2(costoNum), cantidad: cantidadNum });
        success(t("Medio creado"));
      }
      onGuardado();
      onCerrar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal isOpen={abierto} onClose={onCerrar} title={editando ? t("Editar medio") : t("Nuevo medio")} size="sm">
      <div className="space-y-4">
        <Input
          label={t("Nombre del medio")}
          value={nombre}
          onChange={(e) => setNombre(e.target.value)}
          placeholder={t("Ej: Vitrina, mesa, nevera...")}
        />
        <div className="grid grid-cols-2 gap-4">
          <Input
            label={t("Costo unitario")}
            type="number"
            step="0.01"
            min="0"
            inputMode="decimal"
            value={costo}
            onChange={(e) => setCosto(e.target.value)}
            placeholder="0.00"
          />
          <Input
            label={t("Cantidad")}
            type="number"
            step="1"
            min="1"
            inputMode="numeric"
            value={cantidad}
            onChange={(e) => setCantidad(e.target.value)}
          />
        </div>
        <p className="text-xs text-surface-500">
          {t("Subtotal: ${monto}", { monto: fmt2((parseNum(costo) || 0) * (parseNum(cantidad) || 0)) })}
        </p>
        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
            {editando ? t("Guardar cambios") : t("Crear medio")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function MarcarModal({ medio, onCerrar, onHecho }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [monto, setMonto] = useState("");
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    if (medio) setMonto(String(a2(medio.costo * medio.cantidad)));
  }, [medio]);

  // Si ya existe un gasto vinculado (se desmarcó), el backend solo restaura el
  // flag: no crea otro gasto y `monto` se ignora.
  const yaTieneGasto = medio?.gasto_id != null;

  async function guardar() {
    if (!medio) return;
    const montoNum = parseNum(monto);
    if (!yaTieneGasto && (isNaN(montoNum) || montoNum <= 0)) {
      error(t("El monto debe ser mayor a 0"));
      return;
    }
    setGuardando(true);
    try {
      await invoke("marcar_medio_comprado", {
        id: medio.id,
        monto: yaTieneGasto ? null : montoNum,
      });
      success(t("Medio marcado como comprado"));
      onHecho();
      onCerrar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal isOpen={!!medio} onClose={onCerrar} title={t("Marcar como comprado")} size="sm">
      {medio && (
        <div className="space-y-4">
          <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-4">
            <p className="text-sm font-semibold text-surface-100">{medio.nombre}</p>
            <p className="text-xs text-surface-500 mt-1 font-mono">
              {t("{n} × ${costo} = ${subtotal}", {
                n: medio.cantidad,
                costo: fmt2(medio.costo),
                subtotal: fmt2(medio.costo * medio.cantidad),
              })}
            </p>
          </div>

          {yaTieneGasto ? (
            <div className="space-y-2">
              <p className="text-sm text-surface-300">
                {t("Este medio ya tuvo una compra registrada: se restaurará el estado comprado sin duplicar el gasto.")}
              </p>
              <p className="text-xs text-surface-500">
                {t("Si el gasto vinculado ya no existe, se registrará uno nuevo por costo × cantidad.")}
              </p>
            </div>
          ) : (
            <>
              <Input
                label={t("Monto del gasto")}
                type="number"
                step="0.01"
                min="0.01"
                inputMode="decimal"
                value={monto}
                onChange={(e) => setMonto(e.target.value)}
              />
              <div className="flex gap-3 rounded-xl border border-warning-500/30 bg-warning-500/10 p-3">
                <AlertTriangle size={18} className="text-warning-500 flex-shrink-0 mt-0.5" />
                <p className="text-xs text-surface-300 leading-relaxed">
                  {t("Se registrará un gasto de ${monto} en Gastos del negocio (categoría «Medios básicos»). No se mueve la caja.", {
                    monto: fmt2(parseNum(monto) || 0),
                  })}
                </p>
              </div>
            </>
          )}

          <div className="flex justify-end gap-3">
            <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
            <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
              {t("Marcar comprado")}
            </Button>
          </div>
        </div>
      )}
    </Modal>
  );
}

export default function MediosBasicos() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [medios, setMedios] = useState([]);
  const [total, setTotal] = useState(0);
  const [evolucion, setEvolucion] = useState([]);
  const [evolucionError, setEvolucionError] = useState(null);
  const [loading, setLoading] = useState(true);
  const [modalAbierto, setModalAbierto] = useState(false);
  const [editando, setEditando] = useState(null);
  const [aEliminar, setAEliminar] = useState(null);
  const [eliminando, setEliminando] = useState(false);
  const [aMarcar, setAMarcar] = useState(null);
  const [aDesmarcar, setADesmarcar] = useState(null);
  const [desmarcando, setDesmarcando] = useState(false);
  // Capital general: inventario a costo de negocios (cadena) + almacenes.
  const [capitalNegocios, setCapitalNegocios] = useState([]);
  const [capitalAlmacen, setCapitalAlmacen] = useState(0);
  const [capitalError, setCapitalError] = useState(null);
  // Recuperación de la inversión: cálculo automático (histórico) o manual.
  const [modoRecuperacion, setModoRecuperacion] = useState("auto");
  const [ventasManual, setVentasManual] = useState("");
  const [margenManual, setMargenManual] = useState("");

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const [lista, tot, evo, cadena, dash] = await Promise.all([
        invoke("listar_medios"),
        invoke("total_medios"),
        invoke("obtener_evolucion_mensual", { meses: 12 }).then(
          (r) => ({ ok: true, data: r || [] }),
          (e) => ({ ok: false, data: [], error: String(e?.message || e) }),
        ),
        invoke("obtener_dashboard_cadena").then(
          (r) => ({ ok: true, data: r }),
          (e) => ({ ok: false, data: null, error: String(e?.message || e) }),
        ),
        invoke("obtener_dashboard").then(
          (r) => ({ ok: true, data: r }),
          (e) => ({ ok: false, data: null, error: String(e?.message || e) }),
        ),
      ]);
      setMedios(lista || []);
      setTotal(Number(tot) || 0);
      if (evo.ok) {
        setEvolucion(evo.data);
        setEvolucionError(null);
      } else {
        setEvolucion([]);
        setEvolucionError(evo.error);
      }
      setCapitalNegocios(cadena.ok ? (cadena.data?.negocios || []) : []);
      setCapitalAlmacen(dash.ok ? (Number(dash.data?.valor_inventario_general) || 0) : 0);
      setCapitalError(!cadena.ok ? cadena.error : !dash.ok ? dash.error : null);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  const numPendientes = medios.filter((m) => !m.comprado).length;
  const numComprados = medios.length - numPendientes;
  const pendiente = useMemo(
    () => a2(medios
      .filter((m) => !m.comprado)
      .reduce((acc, m) => acc + (Number(m.costo) || 0) * (Number(m.cantidad) || 0), 0)),
    [medios],
  );

  const ganancia = useMemo(() => {
    const actual = mesLocal();
    const cerrados = (evolucion || []).filter((e) => e.mes !== actual);
    const base = (cerrados.length > 0 ? cerrados : (evolucion || [])).slice(-MESES_PROMEDIO);
    if (base.length === 0) return { promedio: 0, meses: 0 };
    const suma = base.reduce((acc, e) => acc + (Number(e.ganancia_neta) || 0), 0);
    return { promedio: suma / base.length, meses: base.length };
  }, [evolucion]);

  const mesesRecuperacion = total > 0 && ganancia.promedio > 0 ? total / ganancia.promedio : null;

  const capital = useMemo(
    () => capitalGeneral({ negocios: capitalNegocios, valorInventarioGeneral: capitalAlmacen, totalMedios: total }),
    [capitalNegocios, capitalAlmacen, total],
  );

  // Modo manual: ganancia estimada = ventas × (% margen / 100).
  const ventasNum = parseNum(ventasManual);
  const margenNum = parseNum(margenManual);
  const ventasTocadas = ventasManual.trim() !== "";
  const margenTocado = margenManual.trim() !== "";
  const ventasInvalidas = ventasTocadas && (isNaN(ventasNum) || ventasNum < 0);
  const margenInvalido = margenTocado && (isNaN(margenNum) || margenNum < 0 || margenNum > 100);
  const manualIncompleto = !ventasTocadas || !margenTocado || ventasInvalidas || margenInvalido;
  const gananciaManual = manualIncompleto ? 0 : a2(ventasNum * (margenNum / 100));
  const mesesManual = total > 0 && gananciaManual > 0 ? total / gananciaManual : null;

  async function confirmarEliminar() {
    if (!aEliminar) return;
    setEliminando(true);
    try {
      await invoke("eliminar_medio", { id: aEliminar.id });
      success(t("Medio eliminado"));
      setAEliminar(null);
      cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setEliminando(false);
    }
  }

  async function confirmarDesmarcar() {
    if (!aDesmarcar) return;
    setDesmarcando(true);
    try {
      await invoke("desmarcar_medio_comprado", { id: aDesmarcar.id });
      success(t("Medio desmarcado"));
      setADesmarcar(null);
      cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setDesmarcando(false);
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Wrench size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Medios básicos del local")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Insumos, muebles y herramientas para operar, con su costo y estado de compra")}</p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => { setEditando(null); setModalAbierto(true); }}>
            {t("Nuevo medio")}
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4">
        <KpiCard
          icon={Wallet}
          label={t("Total invertido")}
          value={`$${fmt2(total)}`}
          sub={t("{n} medio(s) registrado(s)", { n: medios.length })}
        />
        <KpiCard
          icon={ShoppingCart}
          variant="warning"
          label={t("Pendiente por comprar")}
          value={`$${fmt2(pendiente)}`}
          sub={t("{n} sin comprar", { n: numPendientes })}
        />
        <KpiCard
          icon={CheckCircle2}
          variant="success"
          label={t("Ya comprado")}
          value={`$${fmt2(Math.max(0, total - pendiente))}`}
          sub={t("{n} comprado(s)", { n: numComprados })}
        />
        {capitalError ? (
          <div className="rounded-2xl border border-warning-500/30 bg-warning-500/10 p-5">
            <p className="text-xs font-semibold uppercase tracking-wider text-warning-500 flex items-center gap-2">
              <AlertTriangle size={14} /> {t("Capital general")}
            </p>
            <p className="mt-2 text-sm text-surface-300">{t("No se pudo cargar el inventario: {error}", { error: capitalError })}</p>
            <p className="mt-1 text-xs text-surface-500">{t("Medios Básicos")}: ${fmt2(total)}</p>
          </div>
        ) : (
          <KpiCard
            icon={Wallet}
            label={t("Capital general")}
            value={`$${fmt2(capital)}`}
            sub={t("Inventario a costo + medios básicos")}
          />
        )}
      </div>

      <SectionCard
        title={t("Recuperación de la inversión")}
        icon={TrendingUp}
        action={<Badge variant="secondary" size="sm">{t("Estimado")}</Badge>}
      >
        {loading ? (
          <p className="text-sm text-surface-500">{t("Cargando...")}</p>
        ) : (
          <div className="space-y-4">
            <div className="inline-flex rounded-xl border border-surface-700 bg-surface-900/60 p-1" role="group" aria-label={t("Modo de cálculo")}>
              <button
                type="button"
                aria-pressed={modoRecuperacion === "auto"}
                onClick={() => setModoRecuperacion("auto")}
                className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors ${modoRecuperacion === "auto" ? "bg-primary-600 text-white" : "text-surface-400 hover:text-surface-100"}`}
              >
                {t("Auto")}
              </button>
              <button
                type="button"
                aria-pressed={modoRecuperacion === "manual"}
                onClick={() => setModoRecuperacion("manual")}
                className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors ${modoRecuperacion === "manual" ? "bg-primary-600 text-white" : "text-surface-400 hover:text-surface-100"}`}
              >
                {t("Manual")}
              </button>
            </div>

            {modoRecuperacion === "manual" ? (
              <>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                  <Input
                    label={t("Ventas del mes")}
                    type="number"
                    min="0"
                    step="0.01"
                    inputMode="decimal"
                    value={ventasManual}
                    onChange={(e) => setVentasManual(e.target.value)}
                    placeholder="0.00"
                    error={ventasInvalidas ? t("Las ventas deben ser un número mayor o igual a 0") : undefined}
                  />
                  <Input
                    label={t("% de margen")}
                    type="number"
                    min="0"
                    max="100"
                    step="0.01"
                    inputMode="decimal"
                    value={margenManual}
                    onChange={(e) => setMargenManual(e.target.value)}
                    placeholder="0"
                    error={margenInvalido ? t("El margen debe estar entre 0 y 100") : undefined}
                  />
                </div>
                {total <= 0 ? (
                  <p className="text-sm text-surface-500">{t("Registra medios básicos para calcular la recuperación de la inversión.")}</p>
                ) : manualIncompleto ? (
                  <p className="text-sm text-surface-500">{t("Completa las ventas y el margen para estimar la recuperación.")}</p>
                ) : gananciaManual <= 0 ? (
                  <div className="space-y-2">
                    <p className="text-sm text-warning-500">{t("Con una ganancia estimada de {monto} al mes no se recupera la inversión.", { monto: money(gananciaManual) })}</p>
                    <p className="text-xs text-surface-500">{t("Cálculo manual: ventas × margen. No usa el promedio histórico de ganancia.")}</p>
                  </div>
                ) : (
                  <div className="space-y-3">
                    <div className="flex flex-wrap items-baseline gap-x-8 gap-y-3">
                      <div>
                        <p className="text-xs uppercase tracking-wider text-surface-500">{t("Tiempo estimado")}</p>
                        <p className="text-3xl font-bold font-mono text-success-400 tabular-nums">
                          ≈ {Math.ceil(mesesManual)} <span className="text-base font-semibold">{t("mes(es)")}</span>
                        </p>
                      </div>
                      <div>
                        <p className="text-xs uppercase tracking-wider text-surface-500">{t("Ganancia mensual estimada")}</p>
                        <p className="text-xl font-bold font-mono text-surface-100 tabular-nums">{money(gananciaManual)}</p>
                      </div>
                    </div>
                    <p className="text-sm text-surface-400">
                      {t("Ventas {ventas} × {margen}% = {ganancia} de ganancia estimada al mes.", {
                        ventas: money(ventasNum),
                        margen: fmt2(margenNum),
                        ganancia: money(gananciaManual),
                      })}
                    </p>
                    <p className="text-sm text-surface-400">
                      {t("Inversión de {total} ÷ {ganancia} ≈ {m} mes(es) para recuperarla.", {
                        total: money(total),
                        ganancia: money(gananciaManual),
                        m: fmt2(mesesManual),
                      })}
                    </p>
                    <p className="text-xs text-surface-500">{t("Cálculo manual: ventas × margen. No usa el promedio histórico de ganancia.")}</p>
                  </div>
                )}
              </>
            ) : evolucionError ? (
              <p className="text-sm text-danger-500">{t("No se pudo cargar la ganancia mensual: {error}", { error: evolucionError })}</p>
            ) : total <= 0 ? (
              <p className="text-sm text-surface-500">{t("Registra medios básicos para calcular la recuperación de la inversión.")}</p>
            ) : ganancia.meses === 0 ? (
              <p className="text-sm text-surface-500">{t("Aún no hay ganancia mensual registrada.")}</p>
            ) : ganancia.promedio <= 0 ? (
              <div className="space-y-2">
                <p className="text-sm text-warning-500">{t("Con una ganancia estimada de {monto} al mes no se recupera la inversión.", { monto: money(ganancia.promedio) })}</p>
                <p className="text-xs text-surface-500">{t("Cálculo estimado: inversión total ÷ ganancia mensual promedio. No es una garantía.")}</p>
              </div>
            ) : (
              <div className="space-y-3">
                <div className="flex flex-wrap items-baseline gap-x-8 gap-y-3">
                  <div>
                    <p className="text-xs uppercase tracking-wider text-surface-500">{t("Tiempo estimado")}</p>
                    <p className="text-3xl font-bold font-mono text-success-400 tabular-nums">
                      ≈ {Math.ceil(mesesRecuperacion)} <span className="text-base font-semibold">{t("mes(es)")}</span>
                    </p>
                  </div>
                  <div>
                    <p className="text-xs uppercase tracking-wider text-surface-500">{t("Ganancia mensual estimada")}</p>
                    <p className="text-xl font-bold font-mono text-surface-100 tabular-nums">{money(ganancia.promedio)}</p>
                  </div>
                </div>
                <p className="text-sm text-surface-400">
                  {t("Promedio de {n} mes(es) de ganancia neta: recuperas la inversión de ${total} en ≈ {m} mes(es).", {
                    n: ganancia.meses,
                    total: fmt2(total),
                    m: fmt2(mesesRecuperacion),
                  })}
                </p>
                <p className="text-xs text-surface-500">{t("Cálculo estimado: inversión total ÷ ganancia mensual promedio. No es una garantía.")}</p>
              </div>
            )}
          </div>
        )}
      </SectionCard>

      <SectionCard
        title={t("Medios registrados")}
        icon={Wrench}
        action={<Badge variant="secondary" size="sm">{t("{n} medio(s) registrado(s)", { n: medios.length })}</Badge>}
      >
        {loading ? (
          <p className="text-sm text-surface-500">{t("Cargando...")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Nombre")}</Th>
                <Th className="text-right">{t("Costo")}</Th>
                <Th className="text-right">{t("Cantidad")}</Th>
                <Th className="text-right">{t("Subtotal")}</Th>
                <Th className="text-left">{t("Estado")}</Th>
                <Th className="text-right">{t("Acciones")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {medios.length === 0 ? (
                <TableRow>
                  <Td colSpan={6} className="py-8 text-center text-surface-500">
                    {t("No hay medios básicos registrados. Agrega el primero con «Nuevo medio».")}
                  </Td>
                </TableRow>
              ) : medios.map((m) => (
                <TableRow key={m.id}>
                  <Td className="text-surface-100 font-medium">{m.nombre}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(m.costo)}</Td>
                  <Td className="text-right text-surface-300">{m.cantidad}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(m.costo * m.cantidad)}</Td>
                  <Td>
                    {m.comprado
                      ? <Badge variant="success" size="sm">{t("Comprado")}</Badge>
                      : <Badge variant="warning" size="sm">{t("Pendiente")}</Badge>}
                    {m.comprado && m.fecha_compra && (
                      <span className="block text-[11px] text-surface-500 font-mono mt-1">{m.fecha_compra.slice(0, 10)}</span>
                    )}
                  </Td>
                  <Td className="text-right whitespace-nowrap">
                    {m.comprado ? (
                      <Button
                        variant="ghost"
                        size="sm"
                        icon={Undo2}
                        title={t("Desmarcar comprado")}
                        aria-label={t("Desmarcar comprado")}
                        onClick={() => setADesmarcar(m)}
                      />
                    ) : (
                      <Button
                        variant="ghost"
                        size="sm"
                        icon={CheckCircle2}
                        title={t("Marcar comprado")}
                        aria-label={t("Marcar comprado")}
                        className="text-success-500 hover:bg-success-500/10"
                        onClick={() => setAMarcar(m)}
                      />
                    )}
                    <Button
                      variant="ghost"
                      size="sm"
                      icon={Pencil}
                      title={t("Editar")}
                      aria-label={t("Editar")}
                      onClick={() => { setEditando(m); setModalAbierto(true); }}
                    />
                    <Button
                      variant="ghost"
                      size="sm"
                      icon={Trash2}
                      title={t("Eliminar")}
                      aria-label={t("Eliminar")}
                      className="text-danger-500 hover:bg-danger-500/10"
                      onClick={() => setAEliminar(m)}
                    />
                  </Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </SectionCard>

      <MedioModal
        abierto={modalAbierto}
        onCerrar={() => { setModalAbierto(false); setEditando(null); }}
        onGuardado={() => cargar()}
        editando={editando}
      />

      <MarcarModal
        medio={aMarcar}
        onCerrar={() => setAMarcar(null)}
        onHecho={() => cargar()}
      />

      <ConfirmDialog
        isOpen={!!aEliminar}
        onClose={() => setAEliminar(null)}
        onConfirm={confirmarEliminar}
        title={t("Eliminar medio")}
        message={aEliminar ? t("¿Eliminar «{nombre}»? Si ya se compró, su gasto histórico se conserva en Gastos.", { nombre: aEliminar.nombre }) : ""}
        confirmText={t("Sí, eliminar")}
        variant="danger"
        isLoading={eliminando}
      />

      <ConfirmDialog
        isOpen={!!aDesmarcar}
        onClose={() => setADesmarcar(null)}
        onConfirm={confirmarDesmarcar}
        title={t("Desmarcar comprado")}
        message={aDesmarcar ? t("¿Desmarcar «{nombre}»? El gasto ya registrado NO se borra; solo se revierte el estado.", { nombre: aDesmarcar.nombre }) : ""}
        confirmText={t("Sí, desmarcar")}
        variant="info"
        isLoading={desmarcando}
      />
    </div>
  );
}
