import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Truck, Plus, RefreshCw, Pencil, Trash2, BarChart3, ClipboardList,
  Package, ShoppingCart, Trophy, Medal, Receipt,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2, parseNum, a2 } from "../utils/numbers";
import {
  Button, Input, Select, SectionCard, Badge, Modal, ConfirmDialog,
  Table, TableHeader, TableBody, TableRow, Th, Td, KpiCard,
} from "../components/ui";

function inicioMes() {
  return new Date(new Date().getFullYear(), new Date().getMonth(), 1).toISOString().split("T")[0];
}
function hoy() {
  return new Date().toISOString().split("T")[0];
}

function DistribuidorModal({ abierto, onCerrar, onGuardado, editando }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [nombre, setNombre] = useState("");
  const [contacto, setContacto] = useState("");
  const [telefono, setTelefono] = useState("");
  const [notas, setNotas] = useState("");
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    if (abierto) {
      setNombre(editando?.nombre || "");
      setContacto(editando?.contacto || "");
      setTelefono(editando?.telefono || "");
      setNotas(editando?.notas || "");
    }
  }, [abierto, editando]);

  async function guardar() {
    if (nombre.trim().length < 2) {
      error(t("El nombre debe tener al menos 2 caracteres"));
      return;
    }
    setGuardando(true);
    try {
      const input = {
        nombre: nombre.trim(),
        contacto: contacto.trim() || null,
        telefono: telefono.trim() || null,
        notas: notas.trim() || null,
      };
      let id;
      if (editando) {
        await invoke("editar_distribuidor", { id: editando.id, input });
        success(t("Distribuidor actualizado"));
        id = editando.id;
      } else {
        id = await invoke("crear_distribuidor", { input });
        success(t("Distribuidor creado"));
      }
      onGuardado(id);
      onCerrar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal isOpen={abierto} onClose={onCerrar} title={editando ? t("Editar distribuidor") : t("Nuevo distribuidor")} size="sm">
      <div className="space-y-4">
        <Input label={t("Nombre")} value={nombre} onChange={(e) => setNombre(e.target.value)} placeholder={t("Ej: Distribuidora El Sol")} />
        <div className="grid grid-cols-2 gap-4">
          <Input label={t("Contacto (opcional)")} value={contacto} onChange={(e) => setContacto(e.target.value)} placeholder={t("Ej: Juan Pérez")} />
          <Input label={t("Teléfono (opcional)")} value={telefono} onChange={(e) => setTelefono(e.target.value)} placeholder={t("Ej: 555 123 4567")} />
        </div>
        <Input label={t("Notas (opcional)")} value={notas} onChange={(e) => setNotas(e.target.value)} placeholder={t("Ej: Entrega los martes")} />
        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
            {editando ? t("Guardar cambios") : t("Crear distribuidor")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function filaVacia() {
  return { key: Math.random().toString(36).slice(2), productId: "", cantidad: "", costo: "" };
}

function CompraModal({ abierto, onCerrar, onGuardada, distribuidores, productos, preseleccionado }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [distribuidorId, setDistribuidorId] = useState("");
  const [fecha, setFecha] = useState(hoy());
  const [factura, setFactura] = useState("");
  const [notas, setNotas] = useState("");
  const [filas, setFilas] = useState([filaVacia()]);
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    if (abierto) {
      setDistribuidorId(preseleccionado ? String(preseleccionado) : "");
      setFecha(hoy());
      setFactura("");
      setNotas("");
      setFilas([filaVacia()]);
    }
  }, [abierto, preseleccionado]);

  const total = filas.reduce((acc, f) => {
    const c = parseNum(f.cantidad);
    const p = parseNum(f.costo);
    return acc + (isNaN(c) || isNaN(p) ? 0 : c * p);
  }, 0);

  function setFila(key, campo, valor) {
    setFilas((prev) => prev.map((f) => (f.key === key ? { ...f, [campo]: valor } : f)));
  }

  async function guardar() {
    if (!distribuidorId) {
      error(t("Selecciona un distribuidor"));
      return;
    }
    const items = [];
    for (const f of filas) {
      if (!f.productId && !f.cantidad && !f.costo) continue;
      const cant = a2(parseNum(f.cantidad));
      const costo = a2(parseNum(f.costo));
      if (!f.productId || !(cant > 0) || isNaN(costo) || costo < 0) {
        error(t("Revisa las filas: producto, cantidad mayor a 0 y costo válido"));
        return;
      }
      items.push({ product_id: parseInt(f.productId), cantidad: cant, precio_costo: costo });
    }
    if (items.length === 0) {
      error(t("Agrega al menos un producto a la compra"));
      return;
    }
    setGuardando(true);
    try {
      const res = await invoke("registrar_compra", {
        input: {
          distribuidor_id: parseInt(distribuidorId),
          negocio_id: null,
          fecha,
          factura: factura.trim() || null,
          notas: notas.trim() || null,
          items,
        },
      });
      success(t("Compra registrada. Total: ${monto}", { monto: fmt2(res.total) }));
      onGuardada();
      onCerrar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal isOpen={abierto} onClose={onCerrar} title={t("Registrar compra")} size="lg">
      <div className="space-y-4">
        <div className="grid grid-cols-2 gap-4">
          <Select
            label={t("Distribuidor")}
            value={distribuidorId}
            onChange={(e) => setDistribuidorId(e.target.value)}
            options={(distribuidores || []).filter((d) => d.activo).map((d) => ({ value: String(d.id), label: d.nombre }))}
          />
          <Input label={t("Fecha")} type="date" value={fecha} onChange={(e) => setFecha(e.target.value)} max={hoy()} />
        </div>
        <div className="grid grid-cols-2 gap-4">
          <Input label={t("Factura / folio (opcional)")} value={factura} onChange={(e) => setFactura(e.target.value)} placeholder={t("Ej: F-1024")} />
          <Input label={t("Notas (opcional)")} value={notas} onChange={(e) => setNotas(e.target.value)} placeholder={t("Ej: Pago de contado")} />
        </div>
        <div className="space-y-2">
          <p className="text-xs font-medium text-surface-400">{t("Productos")}</p>
          {filas.map((f) => (
            <div key={f.key} className="grid grid-cols-[1fr_90px_90px_32px] gap-2 items-end">
              <Select
                value={f.productId}
                onChange={(e) => setFila(f.key, "productId", e.target.value)}
                options={(productos || []).map((p) => ({ value: String(p.id), label: `${p.nombre} (${p.unidad_medida || ""})` }))}
                placeholder={t("Seleccionar...")}
              />
              <Input type="number" step="0.01" min="0" value={f.cantidad} onChange={(e) => setFila(f.key, "cantidad", e.target.value)} placeholder={t("Cant.")} />
              <Input type="number" step="0.01" min="0" value={f.costo} onChange={(e) => setFila(f.key, "costo", e.target.value)} placeholder={t("Costo")} />
              <Button variant="ghost" size="sm" onClick={() => setFilas((prev) => (prev.length > 1 ? prev.filter((x) => x.key !== f.key) : [filaVacia()]))} aria-label={t("Quitar fila")}>✕</Button>
            </div>
          ))}
          <Button variant="ghost" size="sm" icon={Plus} onClick={() => setFilas((prev) => [...prev, filaVacia()])}>
            {t("Agregar producto")}
          </Button>
        </div>
        <div className="flex items-center justify-between border-t border-surface-700 pt-3">
          <span className="text-sm text-surface-400">{t("Total estimado")}</span>
          <span className="text-lg font-bold text-surface-50">${fmt2(a2(total))}</span>
        </div>
        <div className="flex justify-end gap-3">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
            {t("Guardar compra")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

export default function Distribuidores() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [distribuidores, setDistribuidores] = useState([]);
  const [distSel, setDistSel] = useState(null);
  const [catalogo, setCatalogo] = useState([]);
  const [ranking, setRanking] = useState([]);
  const [historial, setHistorial] = useState([]);
  const [productos, setProductos] = useState([]);
  const [tab, setTab] = useState("catalogo");
  const [desde, setDesde] = useState(inicioMes());
  const [hasta, setHasta] = useState(hoy());
  const [loading, setLoading] = useState(true);
  const [modalAbierto, setModalAbierto] = useState(false);
  const [editando, setEditando] = useState(null);
  const [aEliminar, setAEliminar] = useState(null);
  const [eliminando, setEliminando] = useState(false);
  const [showCompra, setShowCompra] = useState(false);

  const cargarDistribuidores = useCallback(async (seleccionarId = null) => {
    const lista = await invoke("listar_distribuidores", { soloActivos: false });
    setDistribuidores(lista || []);
    if ((lista || []).length > 0) {
      const id = seleccionarId || distSel;
      setDistSel((lista || []).some((d) => d.id === id) ? id : lista[0].id);
    } else {
      setDistSel(null);
    }
  }, [distSel]); // eslint-disable-line react-hooks/exhaustive-deps

  const cargarDatos = useCallback(async (id = distSel, d = desde, h = hasta) => {
    setLoading(true);
    try {
      const [cat, rank, hist, prods] = await Promise.all([
        id ? invoke("catalogo_distribuidor", { distribuidorId: id }) : Promise.resolve([]),
        invoke("ranking_distribuidores", { desde: d, hasta: h, negocioId: null }),
        invoke("historial_compras", { distribuidorId: id, desde: d, hasta: h, negocioId: null, page: 1, pageSize: 200 }),
        productos.length > 0 ? Promise.resolve(productos) : invoke("listar_productos"),
      ]);
      setCatalogo(cat || []);
      setRanking(rank || []);
      setHistorial(hist || []);
      setProductos(prods || []);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, [distSel, desde, hasta, error]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    cargarDistribuidores().then(() => {}).catch((e) => error(String(e?.message || e)));
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (distSel !== null || distribuidores.length === 0) cargarDatos();
  }, [distSel, desde, hasta]); // eslint-disable-line react-hooks/exhaustive-deps

  const distribuidor = distribuidores.find((d) => d.id === distSel) || null;
  const topMonto = ranking.length > 0 ? ranking[0] : null;
  const topFrecuencia = ranking.length > 0 ? [...ranking].sort((a, b) => b.num_compras - a.num_compras)[0] : null;

  function preset(rango) {
    const h = hoy();
    if (rango === "mes") { setDesde(inicioMes()); setHasta(h); }
    else if (rango === "anio") { setDesde(`${h.slice(0, 4)}-01-01`); setHasta(h); }
  }

  async function confirmarEliminar() {
    if (!aEliminar) return;
    setEliminando(true);
    try {
      await invoke("eliminar_distribuidor", { id: aEliminar.id });
      success(t("Distribuidor eliminado"));
      setAEliminar(null);
      setDistSel(null);
      await cargarDistribuidores();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setEliminando(false);
    }
  }

  const tabs = [
    { key: "catalogo", label: "Catálogo", icon: Package },
    { key: "analisis", label: "Análisis", icon: BarChart3 },
    { key: "historial", label: "Historial", icon: ClipboardList },
  ];

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Truck size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Distribuidores")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Precios de costo por distribuidor y análisis de compras")}</p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Button variant="outline" icon={RefreshCw} onClick={() => { cargarDistribuidores(); cargarDatos(); }} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="secondary" icon={Receipt} onClick={() => setShowCompra(true)} disabled={loading || distribuidores.filter((d) => d.activo).length === 0}>
            {t("Registrar compra")}
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => { setEditando(null); setModalAbierto(true); }}>
            {t("Nuevo distribuidor")}
          </Button>
        </div>
      </div>

      <div className="flex items-center gap-2 flex-wrap">
        {distribuidores.map((d) => (
          <button
            key={d.id}
            type="button"
            onClick={() => setDistSel(d.id)}
            className={`px-3 py-1.5 rounded-xl text-sm font-medium border transition-colors ${
              d.id === distSel
                ? "border-primary-500 bg-primary-500/10 text-primary-400"
                : "border-surface-700 text-surface-400 hover:border-surface-500 hover:text-surface-200"
            } ${d.activo ? "" : "opacity-50"}`}
          >
            {d.nombre}
          </button>
        ))}
        {distribuidores.length === 0 && !loading && (
          <p className="text-sm text-surface-500">{t("No hay distribuidores. Crea el primero.")}</p>
        )}
        {distribuidor && (
          <div className="flex gap-1 ml-auto">
            <Button variant="ghost" size="sm" icon={Pencil} onClick={() => { setEditando(distribuidor); setModalAbierto(true); }}>
              {t("Editar")}
            </Button>
            {distribuidor.activo && (
              <Button variant="ghost" size="sm" icon={Trash2} onClick={() => setAEliminar(distribuidor)} className="text-danger-500 hover:bg-danger-500/10">
                {t("Eliminar")}
              </Button>
            )}
          </div>
        )}
      </div>

      <div className="flex gap-2 flex-wrap items-center">
        <div className="flex gap-1 p-1 rounded-xl bg-surface-900/60 border border-surface-700">
          {tabs.map((tb) => (
            <button
              key={tb.key}
              type="button"
              onClick={() => setTab(tb.key)}
              className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-colors ${
                tab === tb.key ? "bg-primary-500/15 text-primary-400" : "text-surface-500 hover:text-surface-200"
              }`}
            >
              <tb.icon size={14} />
              {t(tb.label)}
            </button>
          ))}
        </div>
        {(tab === "analisis" || tab === "historial") && (
          <div className="flex items-center gap-2 ml-auto flex-wrap">
            <Button variant="ghost" size="sm" onClick={() => preset("mes")}>{t("Este mes")}</Button>
            <Button variant="ghost" size="sm" onClick={() => preset("anio")}>{t("Este año")}</Button>
            <Input type="date" value={desde} onChange={(e) => setDesde(e.target.value)} max={hasta} className="w-40" />
            <Input type="date" value={hasta} onChange={(e) => setHasta(e.target.value)} min={desde} max={hoy()} className="w-40" />
          </div>
        )}
      </div>

      {tab === "catalogo" && (
        <SectionCard
          title={distribuidor ? t("Catálogo de {nombre}", { nombre: distribuidor.nombre }) : t("Catálogo")}
          icon={Package}
          action={distribuidor && <Badge variant="secondary" size="sm">{t("{n} productos", { n: catalogo.length })}</Badge>}
        >
          {!distribuidor ? (
            <p className="text-sm text-surface-500">{t("Selecciona un distribuidor.")}</p>
          ) : catalogo.length === 0 ? (
            <p className="text-sm text-surface-500">{t("Sin productos registrados. El catálogo se llena solo al registrar entradas o compras con este distribuidor.")}</p>
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <Th className="text-left">{t("Producto")}</Th>
                  <Th className="text-left">{t("Categoría")}</Th>
                  <Th className="text-left">{t("Unidad")}</Th>
                  <Th className="text-right">{t("Precio costo")}</Th>
                  <Th className="text-right">{t("Actualizado")}</Th>
                </TableRow>
              </TableHeader>
              <TableBody>
                {catalogo.map((p) => (
                  <TableRow key={p.product_id}>
                    <Td className="text-surface-100 font-medium">{p.nombre}</Td>
                    <Td className="text-surface-400">{p.categoria || "—"}</Td>
                    <Td className="text-surface-400">{p.unidad_medida}</Td>
                    <Td className="text-right font-mono text-surface-100">${fmt2(p.precio_costo)}</Td>
                    <Td className="text-right text-surface-500 font-mono text-xs">{(p.updated_at || "").slice(0, 10)}</Td>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </SectionCard>
      )}

      {tab === "analisis" && (
        <div className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <KpiCard icon={Trophy} label={t("Más comprado (monto)")} value={topMonto ? topMonto.nombre : "—"} sub={topMonto ? `$${fmt2(topMonto.total)} · ${topMonto.num_compras} compra(s)` : t("Sin compras en el periodo")} />
            <KpiCard icon={Medal} label={t("Más frecuente (compras)")} value={topFrecuencia ? topFrecuencia.nombre : "—"} sub={topFrecuencia ? `${topFrecuencia.num_compras} compra(s) · $${fmt2(topFrecuencia.total)}` : t("Sin compras en el periodo")} />
            <KpiCard icon={ShoppingCart} label={t("Total comprado")} value={`$${fmt2(ranking.reduce((a, r) => a + r.total, 0))}`} sub={t("{n} distribuidor(es) con compras", { n: ranking.length })} />
          </div>
          <SectionCard title={t("Ranking de distribuidores")} icon={BarChart3}>
            {ranking.length === 0 ? (
              <p className="text-sm text-surface-500">{t("Sin compras en el periodo seleccionado.")}</p>
            ) : (
              <Table>
                <TableHeader>
                  <TableRow>
                    <Th className="text-left">#</Th>
                    <Th className="text-left">{t("Distribuidor")}</Th>
                    <Th className="text-right">{t("Compras")}</Th>
                    <Th className="text-right">{t("Total")}</Th>
                    <Th className="text-right">{t("Ticket prom.")}</Th>
                    <Th className="text-right">{t("Última compra")}</Th>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {ranking.map((r, i) => (
                    <TableRow key={r.distribuidor_id} className={i === 0 ? "bg-primary-500/5" : ""}>
                      <Td className="text-surface-400 font-bold">{i + 1}</Td>
                      <Td className="text-surface-100 font-medium">
                        {i === 0 && <Trophy size={14} className="inline mr-1 text-warning-400" />}
                        {r.nombre}
                      </Td>
                      <Td className="text-right text-surface-200">{r.num_compras}</Td>
                      <Td className="text-right font-mono text-surface-100">${fmt2(r.total)}</Td>
                      <Td className="text-right font-mono text-surface-400">${fmt2(r.ticket_promedio)}</Td>
                      <Td className="text-right text-surface-500 font-mono text-xs">{(r.ultima_compra || "").slice(0, 10)}</Td>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
          </SectionCard>
        </div>
      )}

      {tab === "historial" && (
        <SectionCard title={t("Historial de compras")} icon={ClipboardList}>
          {historial.length === 0 ? (
            <p className="text-sm text-surface-500">{t("Sin compras registradas con estos filtros.")}</p>
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <Th className="text-left">{t("Fecha")}</Th>
                  <Th className="text-left">{t("Distribuidor")}</Th>
                  <Th className="text-left">{t("Factura")}</Th>
                  <Th className="text-right">{t("Productos")}</Th>
                  <Th className="text-right">{t("Total")}</Th>
                </TableRow>
              </TableHeader>
              <TableBody>
                {historial.map((c) => (
                  <TableRow key={c.id}>
                    <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{c.fecha}</Td>
                    <Td className="text-surface-200">{c.distribuidor_nombre}{c.negocio_nombre ? ` · ${c.negocio_nombre}` : ""}</Td>
                    <Td className="text-surface-400">{c.factura || "—"}</Td>
                    <Td className="text-right text-surface-400">{c.num_items}</Td>
                    <Td className="text-right font-mono text-surface-100">${fmt2(c.total)}</Td>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </SectionCard>
      )}

      <DistribuidorModal
        abierto={modalAbierto}
        onCerrar={() => { setModalAbierto(false); setEditando(null); }}
        onGuardado={(id) => { setDistSel(null); cargarDistribuidores(id); }}
        editando={editando}
      />

      <CompraModal
        abierto={showCompra}
        onCerrar={() => setShowCompra(false)}
        onGuardada={() => cargarDatos()}
        distribuidores={distribuidores}
        productos={productos}
        preseleccionado={distSel}
      />

      <ConfirmDialog
        isOpen={!!aEliminar}
        onClose={() => setAEliminar(null)}
        onConfirm={confirmarEliminar}
        title={t("Eliminar distribuidor")}
        message={aEliminar ? t("¿Dar de baja a \"{nombre}\"? Se conserva su catálogo e historial de compras.", { nombre: aEliminar.nombre }) : ""}
        confirmText={t("Sí, dar de baja")}
        variant="danger"
        isLoading={eliminando}
      />
    </div>
  );
}
