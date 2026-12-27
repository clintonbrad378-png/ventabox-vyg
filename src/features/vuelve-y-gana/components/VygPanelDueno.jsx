import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Award,
  Banknote,
  CheckCircle2,
  Clock,
  CreditCard,
  Gift,
  LogOut,
  Package,
  RefreshCw,
  Repeat,
  Search,
  Settings,
  ShieldCheck,
  Star,
  TrendingDown,
  Users,
} from "lucide-react";
import { useLang } from "../../../i18n";
import { useToast } from "../../../hooks/useToast";
import {
  Badge,
  Button,
  EmptyState,
  Input,
  KpiCard,
  SectionCard,
  Table,
  TableBody,
  TableHeader,
  TableRow,
  Td,
  Th,
  Textarea,
} from "../../../components/ui";
import { useVygConfig } from "../VygConfigContext";
import {
  etiquetaDiasRestantes,
  formatearCup,
  formatearFechaVyg,
  formatearPorcentaje,
  formatearPuntos,
} from "../utils";
import VygConfigModulo from "./VygConfigModulo";

export default function VygPanelDueno({
  sesionDueno,
  onCerrarSesion,
  onPorVencerActualizado,
  onSesionInvalida,
}) {
  const { t } = useLang();
  const { success, error } = useToast();
  const { config: configCtx } = useVygConfig();

  const [panel, setPanel] = useState(null);
  const [avisos, setAvisos] = useState([]);
  const [premios, setPremios] = useState([]);
  const [cargandoPanel, setCargandoPanel] = useState(true);
  const [errorPanel, setErrorPanel] = useState("");

  const [productos, setProductos] = useState([]);
  const [sinPuntos, setSinPuntos] = useState([]);
  const [cargandoProductos, setCargandoProductos] = useState(true);
  const [errorProductos, setErrorProductos] = useState("");
  const [busquedaProducto, setBusquedaProducto] = useState("");

  const [resoluciones, setResoluciones] = useState({});
  const [resolviendoId, setResolviendoId] = useState(null);
  const [premioCambiandoId, setPremioCambiandoId] = useState(null);
  const [productoCambiandoId, setProductoCambiandoId] = useState(null);

  const manejarError = useCallback(
    (e) => {
      const msg = String(e?.message || e);
      if (onSesionInvalida && msg.toLowerCase().includes("sesión del dueño")) {
        onSesionInvalida();
      }
      return msg;
    },
    [onSesionInvalida]
  );

  const cargarPanel = useCallback(async () => {
    setCargandoPanel(true);
    setErrorPanel("");
    try {
      const [p, av, pr] = await Promise.all([
        invoke("vyg_obtener_panel"),
        invoke("vyg_listar_avisos_pendientes").catch(() => null),
        invoke("vyg_listar_premios").catch(() => null),
      ]);
      setPanel(p);
      setAvisos(Array.isArray(av) ? av : (p?.avisos_pendientes || []));
      setPremios(Array.isArray(pr) ? pr : (p?.premios || []));
      if (onPorVencerActualizado) {
        onPorVencerActualizado(Array.isArray(p?.clientes_por_vencer) ? p.clientes_por_vencer : []);
      }
    } catch (e) {
      setErrorPanel(manejarError(e));
    } finally {
      setCargandoPanel(false);
    }
  }, [manejarError, onPorVencerActualizado]);

  const cargarProductos = useCallback(async () => {
    setCargandoProductos(true);
    setErrorProductos("");
    try {
      const [prods, ids] = await Promise.all([
        invoke("listar_productos"),
        invoke("vyg_listar_productos_sin_puntos"),
      ]);
      setProductos(Array.isArray(prods) ? prods : []);
      setSinPuntos(Array.isArray(ids) ? ids : []);
    } catch (e) {
      setErrorProductos(manejarError(e));
    } finally {
      setCargandoProductos(false);
    }
  }, [manejarError]);

  useEffect(() => {
    cargarPanel();
    cargarProductos();
  }, [cargarPanel, cargarProductos]);

  const actualizarTodo = () => {
    cargarPanel();
    cargarProductos();
  };

  const marcados = useMemo(() => new Set(sinPuntos.map(Number)), [sinPuntos]);

  const productosFiltrados = useMemo(() => {
    const q = busquedaProducto.trim().toLowerCase();
    if (!q) return productos;
    return productos.filter((p) => {
      const nombre = String(p?.nombre || "").toLowerCase();
      const categoria = String(p?.categoria || "").toLowerCase();
      return nombre.includes(q) || categoria.includes(q);
    });
  }, [productos, busquedaProducto]);

  async function resolverAviso(aviso) {
    const texto = (resoluciones[aviso.id] || "").trim();
    if (!texto) {
      error(t("La resolución es obligatoria"));
      return;
    }
    setResolviendoId(aviso.id);
    try {
      await invoke("vyg_resolver_aviso", { avisoId: aviso.id, resolucion: texto });
      success(t("Aviso resuelto"));
      setResoluciones((prev) => {
        const next = { ...prev };
        delete next[aviso.id];
        return next;
      });
      await cargarPanel();
    } catch (e) {
      error(manejarError(e));
    } finally {
      setResolviendoId(null);
    }
  }

  async function cambiarPremio(premio) {
    if (premioCambiandoId !== null) return;
    const nuevoActivo = !premio.activo;
    setPremioCambiandoId(premio.id);
    try {
      const actualizado = await invoke("vyg_activar_premio", {
        premioId: premio.id,
        activo: nuevoActivo,
      });
      const actual = actualizado || { ...premio, activo: nuevoActivo };
      success(
        nuevoActivo
          ? t("Premio activado: {nombre}", { nombre: actual.nombre || premio.nombre })
          : t("Premio desactivado: {nombre}", { nombre: actual.nombre || premio.nombre })
      );
      setPremios((prev) => prev.map((p) => (p.id === premio.id ? { ...p, ...actual } : p)));
      setPanel((prev) =>
        prev
          ? {
              ...prev,
              premios: (prev.premios || []).map((p) =>
                p.id === premio.id ? { ...p, ...actual } : p
              ),
            }
          : prev
      );
    } catch (e) {
      error(manejarError(e));
    } finally {
      setPremioCambiandoId(null);
    }
  }

  async function cambiarProductoSinPuntos(producto) {
    if (productoCambiandoId !== null) return;
    const estaMarcado = marcados.has(Number(producto.id));
    setProductoCambiandoId(producto.id);
    try {
      if (estaMarcado) {
        await invoke("vyg_quitar_producto_sin_puntos", { productoId: producto.id });
        success(t("Producto quitado de sin puntos: {nombre}", { nombre: producto.nombre }));
        setSinPuntos((prev) => prev.filter((id) => Number(id) !== Number(producto.id)));
      } else {
        await invoke("vyg_marcar_producto_sin_puntos", { productoId: producto.id });
        success(t("Producto marcado sin puntos: {nombre}", { nombre: producto.nombre }));
        setSinPuntos((prev) =>
          prev.some((id) => Number(id) === Number(producto.id))
            ? prev
            : [...prev, producto.id]
        );
      }
    } catch (e) {
      error(manejarError(e));
    } finally {
      setProductoCambiandoId(null);
    }
  }

  const configActual = configCtx || panel?.config || null;
  const porVencerPanel = panel?.clientes_por_vencer || [];
  const totalAvisos = avisos.length;
  const cargandoAlgo = cargandoPanel || cargandoProductos;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2 text-sm text-surface-400">
          <ShieldCheck size={18} className="text-primary-500 shrink-0" />
          <span>{t("Sesión de dueño: {nombre}", { nombre: sesionDueno?.nombre || "" })}</span>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="outline"
            icon={RefreshCw}
            onClick={actualizarTodo}
            isLoading={cargandoAlgo}
            disabled={cargandoAlgo}
          >
            {t("Actualizar")}
          </Button>
          <Button variant="secondary" icon={LogOut} onClick={onCerrarSesion}>
            {t("Cerrar sesión de dueño")}
          </Button>
        </div>
      </div>

      {errorPanel && panel && (
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-danger-500/30 bg-danger-500/10 px-4 py-3 text-sm text-danger-400">
          <span>{errorPanel}</span>
          <Button size="sm" variant="outline" onClick={cargarPanel} disabled={cargandoPanel}>
            {t("Reintentar")}
          </Button>
        </div>
      )}

      {cargandoPanel && !panel ? (
        <p className="text-center text-sm text-surface-500 py-12">{t("Cargando...")}</p>
      ) : errorPanel && !panel ? (
        <SectionCard title={t("Panel del dueño")} icon={Settings}>
          <div className="text-center space-y-4 py-6">
            <p className="text-sm text-danger-400">{errorPanel}</p>
            <Button variant="outline" icon={RefreshCw} onClick={cargarPanel} isLoading={cargandoPanel}>
              {t("Reintentar")}
            </Button>
          </div>
        </SectionCard>
      ) : panel ? (
        <>
          <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
            <KpiCard
              icon={Users}
              label={t("Clientes inscritos")}
              value={Number(panel.clientes_inscritos) || 0}
              format="number"
              variant="info"
              sub={t("Meta: {n} clientes", { n: Number(panel.meta_clientes) || 20 })}
            />
            <KpiCard
              icon={Repeat}
              label={t("Clientes que volvieron")}
              value={Number(panel.clientes_que_volvieron) || 0}
              format="number"
              variant="success"
            />
            <KpiCard
              icon={Star}
              label={t("Puntos sin canjear")}
              value={formatearPuntos(panel.puntos_sin_canjear)}
              variant="info"
            />
            <KpiCard
              icon={Gift}
              label={t("Máximo a deber")}
              value={Number(panel.maximo_a_deber) || 0}
              format="currency"
              variant="warning"
              sub={t("1 CUP por punto")}
            />
            <KpiCard
              icon={Banknote}
              label={t("Efectivo")}
              value={Number(panel.efectivo) || 0}
              format="currency"
              variant="success"
            />
            <KpiCard
              icon={CreditCard}
              label={t("Transferencia")}
              value={Number(panel.transferencia) || 0}
              format="currency"
              variant="info"
            />
            <KpiCard
              icon={TrendingDown}
              label={t("Pérdida estimada")}
              value={Number(panel.perdida_estimada) || 0}
              format="currency"
              variant="danger"
              sub={t("Al {pct}% de la transferencia", {
                pct: formatearPorcentaje(panel.porcentaje_perdida),
              })}
            />
            <KpiCard
              icon={AlertTriangle}
              label={t("Avisos pendientes")}
              value={totalAvisos}
              format="number"
              variant={totalAvisos > 0 ? "danger" : "neutral"}
              sub={totalAvisos > 0 ? t("Requieren revisión del dueño") : t("Todo al día")}
            />
          </div>

          <SectionCard
            title={t("Avisos pendientes")}
            icon={AlertTriangle}
            action={
              <Badge variant={totalAvisos > 0 ? "danger" : "secondary"}>{totalAvisos}</Badge>
            }
          >
            {avisos.length === 0 ? (
              <EmptyState
                icon={CheckCircle2}
                title={t("Sin avisos pendientes")}
                message={t("No hay anulaciones con puntos canjeados por revisar.")}
              />
            ) : (
              <div className="space-y-4">
                {avisos.map((a) => {
                  const resolucion = resoluciones[a.id] || "";
                  const resolviendo = resolviendoId === a.id;
                  return (
                    <div
                      key={a.id}
                      className="rounded-2xl border border-danger-500/30 bg-danger-500/5 p-4 space-y-3"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <span className="text-sm font-semibold text-surface-100">
                          {t("Aviso #{id}", { id: a.id })}
                        </span>
                        <Badge variant="danger">{t("Pendiente de revisión")}</Badge>
                      </div>

                      <p className="text-sm text-surface-300 whitespace-pre-wrap">
                        {a.descripcion}
                      </p>

                      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3 text-xs">
                        <div>
                          <p className="text-surface-500">{t("Venta anulada")}</p>
                          <p className="text-surface-200 font-medium mt-0.5">
                            {a.venta_id !== null && a.venta_id !== undefined ? `#${a.venta_id}` : "—"}
                          </p>
                        </div>
                        <div>
                          <p className="text-surface-500">{t("Puntos revertidos")}</p>
                          <p className="text-surface-200 font-medium mt-0.5 font-mono">
                            {formatearPuntos(a.puntos_revertidos)}
                          </p>
                        </div>
                        <div>
                          <p className="text-surface-500">{t("Premio canjeado")}</p>
                          <p className="text-surface-200 font-medium mt-0.5 break-words">
                            {a.premio_canjeado || "—"}
                          </p>
                        </div>
                        <div>
                          <p className="text-surface-500">{t("Saldo actual")}</p>
                          <p className="text-surface-200 font-medium mt-0.5 font-mono">
                            {formatearPuntos(a.saldo_actual)}
                          </p>
                        </div>
                        <div>
                          <p className="text-surface-500">{t("Usuario")}</p>
                          <p className="text-surface-200 font-medium mt-0.5 break-words">
                            {a.usuario || "—"}
                          </p>
                        </div>
                        <div>
                          <p className="text-surface-500">{t("Fecha")}</p>
                          <p className="text-surface-200 font-medium mt-0.5">
                            {formatearFechaVyg(a.created_at)}
                          </p>
                        </div>
                      </div>

                      <Textarea
                        label={t("Resolución")}
                        rows={2}
                        value={resolucion}
                        onChange={(e) =>
                          setResoluciones((prev) => ({ ...prev, [a.id]: e.target.value }))
                        }
                        placeholder={t("Escribe la resolución...")}
                        disabled={resolviendo}
                      />

                      <div className="flex justify-end">
                        <Button
                          size="sm"
                          icon={CheckCircle2}
                          onClick={() => resolverAviso(a)}
                          isLoading={resolviendo}
                          disabled={resolviendo || !resolucion.trim()}
                        >
                          {t("Resolver aviso")}
                        </Button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </SectionCard>

          <SectionCard title={t("Por vencer")} icon={Clock}>
            {porVencerPanel.length === 0 ? (
              <EmptyState
                icon={Clock}
                title={t("Nadie está por vencer")}
                message={t("No hay clientes por vencer en los próximos 3 días.")}
              />
            ) : (
              <div className="space-y-2">
                {porVencerPanel.map((c) => {
                  const dias = Number(c.dias_restantes);
                  return (
                    <div
                      key={c.id}
                      className="flex flex-col sm:flex-row sm:items-center justify-between gap-2 rounded-xl border border-surface-700 bg-surface-800/40 px-4 py-3"
                    >
                      <div className="min-w-0">
                        <p className="text-sm font-medium text-surface-100 truncate">{c.nombre}</p>
                        <p className="text-xs text-surface-500 font-mono">{c.telefono}</p>
                      </div>
                      <div className="flex flex-wrap items-center gap-3">
                        <span className="text-xs text-surface-400 font-mono">
                          {formatearPuntos(c.saldo_puntos)} {t("puntos")}
                        </span>
                        <span className="text-xs text-surface-400">
                          {formatearFechaVyg(c.vencen_en)}
                        </span>
                        <Badge variant={dias <= 0 ? "danger" : "warning"} size="sm">
                          {etiquetaDiasRestantes(dias, t)}
                        </Badge>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </SectionCard>

          <SectionCard title={t("Premios")} icon={Award}>
            <div className="space-y-4">
              <p className="text-xs text-surface-500">
                {t("Al inicio solo el premio de 100 puntos está activo. Puedes activar o desactivar cada premio.")}
              </p>
              {premios.length === 0 ? (
                <EmptyState icon={Award} title={t("No hay premios registrados")} />
              ) : (
                <div className="space-y-2">
                  {premios.map((p) => {
                    const cambiando = premioCambiandoId === p.id;
                    return (
                      <div
                        key={p.id}
                        className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-800/40 px-4 py-3"
                      >
                        <div className="min-w-0">
                          <p className="text-sm font-semibold text-surface-100 truncate flex items-center gap-2 flex-wrap">
                            <span className="truncate">{p.nombre}</span>
                            <Badge variant={p.activo ? "success" : "secondary"} size="sm">
                              {p.activo ? t("Activo") : t("Inactivo")}
                            </Badge>
                          </p>
                          <p className="text-xs text-surface-500 mt-1">
                            {formatearPuntos(p.puntos)} {t("puntos")} ·{" "}
                            {t("Costo máximo: {monto}", { monto: formatearCup(p.costo_maximo) })}
                          </p>
                        </div>
                        <Button
                          size="sm"
                          variant={p.activo ? "outline" : "success"}
                          onClick={() => cambiarPremio(p)}
                          isLoading={cambiando}
                          disabled={premioCambiandoId !== null || cambiando}
                          className="shrink-0"
                        >
                          {p.activo ? t("Desactivar") : t("Activar")}
                        </Button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          </SectionCard>

          <VygConfigModulo
            config={configActual}
            onConfigurada={(cambios) => {
              // Si se desactiva, la página cambia a la vista de módulo inactivo;
              // no hace falta recargar el panel. En cambios de nombre/porcentaje sí.
              if (!cambios || cambios.activo === undefined) cargarPanel();
            }}
          />

          <SectionCard title={t("Productos sin puntos")} icon={Package}>
            <div className="space-y-4">
              <p className="text-sm text-surface-400">
                {t("Estos productos no suman puntos y se avisa desde el principio en la venta.")}
              </p>

              <div className="flex flex-col sm:flex-row sm:items-center gap-3">
                <div className="flex-1">
                  <Input
                    value={busquedaProducto}
                    onChange={(e) => setBusquedaProducto(e.target.value)}
                    placeholder={t("Buscar producto...")}
                    aria-label={t("Buscar producto...")}
                  />
                </div>
                <p className="text-xs text-surface-500 shrink-0">
                  {t("{n} producto(s) sin puntos", { n: sinPuntos.length })}
                </p>
              </div>

              {errorProductos && (
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-danger-500/30 bg-danger-500/10 px-4 py-3 text-sm text-danger-400">
                  <span>{errorProductos}</span>
                  <Button size="sm" variant="outline" onClick={cargarProductos} disabled={cargandoProductos}>
                    {t("Reintentar")}
                  </Button>
                </div>
              )}

              {cargandoProductos && productos.length === 0 ? (
                <p className="text-center text-sm text-surface-500 py-8">{t("Cargando...")}</p>
              ) : productos.length === 0 ? (
                <EmptyState
                  icon={Package}
                  title={t("No hay productos registrados")}
                />
              ) : productosFiltrados.length === 0 ? (
                <EmptyState
                  icon={Search}
                  title={t("Sin resultados")}
                  message={t("No hay resultados para tu búsqueda")}
                />
              ) : (
                <div className="max-h-96 overflow-y-auto">
                  <Table>
                    <TableHeader>
                      <TableRow>
                        <Th>{t("Producto")}</Th>
                        <Th align="right">{t("Precio")}</Th>
                        <Th>{t("Estado")}</Th>
                        <Th align="right">{t("Acción")}</Th>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {productosFiltrados.map((p) => {
                        const marcado = marcados.has(Number(p.id));
                        const cambiando = productoCambiandoId === p.id;
                        return (
                          <TableRow key={p.id}>
                            <Td>
                              <span className="font-medium text-surface-100">{p.nombre}</span>
                              {p.categoria ? (
                                <span className="block text-xs text-surface-500">{p.categoria}</span>
                              ) : null}
                            </Td>
                            <Td align="right">
                              <span className="font-mono text-surface-300">
                                {formatearCup(p.precio_unitario)}
                              </span>
                            </Td>
                            <Td>
                              {marcado ? (
                                <Badge variant="warning" size="sm">{t("Sin puntos")}</Badge>
                              ) : (
                                <span className="text-xs text-surface-500">—</span>
                              )}
                            </Td>
                            <Td align="right">
                              <Button
                                size="sm"
                                variant={marcado ? "outline" : "secondary"}
                                onClick={() => cambiarProductoSinPuntos(p)}
                                isLoading={cambiando}
                                disabled={productoCambiandoId !== null || cambiando}
                              >
                                {marcado ? t("Quitar de sin puntos") : t("Marcar sin puntos")}
                              </Button>
                            </Td>
                          </TableRow>
                        );
                      })}
                    </TableBody>
                  </Table>
                </div>
              )}
            </div>
          </SectionCard>
        </>
      ) : null}
    </div>
  );
}
