import { useState, useEffect, useCallback } from "react";
import { useNavigate } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { Plus, Store, Wallet, Package, AlertTriangle, Trash2, Edit2 } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { Button, SectionCard, Modal, Badge, CollapsibleSection } from "../components/ui";
import WifiPuntos from "./components/WifiPuntos";

function NegocioCard({ negocio, onClick, onEdit, onDelete }) {
  const { t } = useLang();
  const esPrincipal = negocio.negocio_id === 0;
  return (
    <div
      onClick={onClick}
      className={`rounded-2xl border bg-surface-800/50 p-6 flex flex-col hover:border-primary-500/30 transition-colors cursor-pointer min-w-0 overflow-hidden ${esPrincipal ? "border-primary-500/40" : "border-surface-700"}`}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-center gap-3 min-w-0 flex-1">
          <div className="w-10 h-10 rounded-xl bg-primary-500/10 flex items-center justify-center shrink-0">
            <Store size={20} strokeWidth={1.5} className="text-primary-500" />
          </div>
          <div className="min-w-0 flex-1">
            <h3 className="font-semibold text-surface-50 truncate">{esPrincipal ? (negocio.nombre || t("Tienda principal")) : negocio.nombre}</h3>
            <p className="text-xs text-surface-500 mt-0.5 break-words leading-snug">{t("Ventas hoy: {ventas} | Ganancia neta mes: {ganancia}", { ventas: fmt2(negocio.ventas_hoy), ganancia: fmt2(negocio.ganancia_neta_mes) })}</p>
          </div>
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {esPrincipal
            ? <Badge variant="info" size="xs">{t("Principal")}</Badge>
            : <Badge variant="success" size="xs">{t("Activo")}</Badge>}
        </div>
      </div>
      <div className="mt-5 grid grid-cols-2 gap-4 text-center">
        <div className="bg-surface-900/50 rounded-xl p-4 min-w-0 overflow-hidden">
          <p className="text-xs text-surface-500">{t("Ventas hoy")}</p>
          <p className="text-lg xl:text-xl font-bold text-success-500 font-mono mt-1 break-all leading-tight tabular-nums" title={`$${fmt2(negocio.ventas_hoy)}`}>${fmt2(negocio.ventas_hoy)}</p>
        </div>
        <div className="bg-surface-900/50 rounded-xl p-4 min-w-0 overflow-hidden">
          <p className="text-xs text-surface-500">{t("Ganancia hoy")}</p>
          <p className="text-lg xl:text-xl font-bold text-primary-500 font-mono mt-1 break-all leading-tight tabular-nums" title={`$${fmt2(negocio.ganancia_hoy)}`}>${fmt2(negocio.ganancia_hoy)}</p>
        </div>
        <div className="bg-surface-900/50 rounded-xl p-4 min-w-0 overflow-hidden">
          <p className="text-xs text-surface-500">{t("Gastos mes")}</p>
          <p className="text-lg xl:text-xl font-bold text-warning-500 font-mono mt-1 break-all leading-tight tabular-nums" title={`$${fmt2(negocio.gastos_mes)}`}>${fmt2(negocio.gastos_mes)}</p>
        </div>
        <div className="bg-surface-900/50 rounded-xl p-4 min-w-0 overflow-hidden">
          <p className="text-xs text-surface-500">{t("Ganancia neta mes")}</p>
          <p className={`text-lg xl:text-xl font-bold font-mono mt-1 break-all leading-tight tabular-nums ${negocio.ganancia_neta_mes >= 0 ? "text-success-500" : "text-danger-500"}`} title={`$${fmt2(negocio.ganancia_neta_mes)}`}>
            ${fmt2(negocio.ganancia_neta_mes)}
          </p>
        </div>
      </div>
      <div className="mt-4 flex items-center justify-between gap-3 pt-4 border-t border-surface-700">
        <div className="flex items-center gap-4 text-xs text-surface-500 min-w-0 flex-1">
          <span className="flex items-center gap-1 min-w-0 truncate" title={fmt2(negocio.valor_inventario)}>
            <Package size={12} className="shrink-0" /> <span className="truncate">{t("Inventario: {valor}", { valor: fmt2(negocio.valor_inventario) })}</span>
          </span>
          {negocio.productos_bajo_stock > 0 && (
            <span className="flex items-center gap-1 text-danger-500 shrink-0">
              <AlertTriangle size={12} /> {t("{n} bajo stock", { n: negocio.productos_bajo_stock })}
            </span>
          )}
        </div>
        <div className="flex items-center gap-1 shrink-0">
          {!esPrincipal && (
            <>
              <Button variant="ghost" size="sm" icon={Edit2} onClick={(e) => { e.stopPropagation(); onEdit(); }} aria-label={t("Editar negocio")} />
              <Button variant="ghost" size="sm" icon={Trash2} onClick={(e) => { e.stopPropagation(); onDelete(); }} aria-label={t("Eliminar negocio")} className="text-danger-500 hover:text-danger-400" />
            </>
          )}
        </div>
      </div>
      <div className="mt-4">
        <Button variant="outline" size="sm" icon={Wallet} className="w-full justify-center" onClick={(e) => { e.stopPropagation(); onClick(); }}>
          {t("Operar negocio")}
        </Button>
      </div>
    </div>
  );
}

export default function Negocios() {
  const { success, error } = useToast();
  const { t } = useLang();
  const navigate = useNavigate();
  const [data, setData] = useState(null);
  const [loading, setLoading] = useState(true);
  const [showCrear, setShowCrear] = useState(false);
  const [editingNegocio, setEditingNegocio] = useState(null);
  const [nuevoNombre, setNuevoNombre] = useState("");
  const [nuevaDescripcion, setNuevaDescripcion] = useState("");

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      const [res, lista] = await Promise.all([
        invoke("obtener_dashboard_cadena"),
        invoke("listar_negocios"),
      ]);
      const desc = new Map((lista || []).map((n) => [n.id, n.descripcion || ""]));
      setData({
        ...res,
        negocios: (res.negocios || []).map((n) => ({ ...n, descripcion: desc.get(n.negocio_id) || "" })),
      });
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  const handleCrear = async () => {
    if (!nuevoNombre.trim()) return;
    try {
      await invoke("crear_negocio", { input: { nombre: nuevoNombre.trim(), descripcion: nuevaDescripcion.trim() || undefined } });
      success(t("Negocio creado correctamente"));
      setShowCrear(false);
      setNuevoNombre("");
      setNuevaDescripcion("");
      cargar();
    } catch (e) {
      error(String(e));
    }
  };

  const handleEditar = async () => {
    if (!editingNegocio || !nuevoNombre.trim()) return;
    const id = editingNegocio.negocio_id ?? editingNegocio.id;
    try {
      await invoke("editar_negocio", { id, input: { nombre: nuevoNombre.trim(), descripcion: nuevaDescripcion.trim() || undefined } });
      success(t("Negocio actualizado correctamente"));
      setEditingNegocio(null);
      setNuevoNombre("");
      setNuevaDescripcion("");
      cargar();
    } catch (e) {
      error(String(e));
    }
  };

  const handleEliminar = async (id) => {
    if (!confirm(t("¿Eliminar este negocio? Se perderán su inventario, ventas y gastos."))) return;
    try {
      await invoke("eliminar_negocio", { id });
      success(t("Negocio eliminado"));
      cargar();
    } catch (e) {
      error(String(e));
    }
  };

  const abrirEditar = (negocio) => {
    setEditingNegocio(negocio);
    setNuevoNombre(negocio.nombre);
    setNuevaDescripcion(negocio.descripcion);
    setShowCrear(true);
  };

  const cerrarModal = () => {
    setShowCrear(false);
    setEditingNegocio(null);
    setNuevoNombre("");
    setNuevaDescripcion("");
  };

  if (loading) {
    return (
      <div className="space-y-6 animate-pulse">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
          {[1,2,3].map(i => <div key={i} className="h-72 bg-surface-800/50 rounded-2xl border border-surface-700" />)}
        </div>
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Store size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Mis Negocios")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Opera cada negocio por separado: inventario, ventas, gastos y más")}</p>
        </div>
        <Button onClick={() => { setEditingNegocio(null); setNuevoNombre(""); setNuevaDescripcion(""); setShowCrear(true); }} icon={Plus}>
          {t("Nuevo Negocio")}
        </Button>
      </div>

      {/* Negocio principal separado del resto */}
      {data?.negocios?.some((n) => n.negocio_id === 0) && (
        <CollapsibleSection
          title={t("Negocio principal")}
          icon={Store}
          defaultOpen={true}
          badge={<Badge variant="info" size="sm">{t("Principal")}</Badge>}
        >
          <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
            {data.negocios.filter((n) => n.negocio_id === 0).map((negocio) => (
              <NegocioCard
                key={negocio.negocio_id}
                negocio={negocio}
                onClick={() => navigate("/ventas")}
                onEdit={() => abrirEditar(negocio)}
                onDelete={() => handleEliminar(negocio.negocio_id)}
              />
            ))}
          </div>
        </CollapsibleSection>
      )}

      <SectionCard title={t("Mis Negocios")} icon={Store}>
        {!data?.negocios?.filter((n) => n.negocio_id !== 0)?.length ? (
          <div className="text-center py-16 text-surface-500">
            <Store className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p className="text-lg font-medium">{t("Sin negocios registrados")}</p>
            <p className="text-sm mt-1">{t("Crea tu primer negocio para empezar")}</p>
            <Button className="mt-4" icon={Plus} onClick={() => { setEditingNegocio(null); setNuevoNombre(""); setNuevaDescripcion(""); setShowCrear(true); }}>
              {t("Crear negocio")}
            </Button>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 gap-6">
            {data.negocios.filter((n) => n.negocio_id !== 0).map((negocio) => (
              <NegocioCard
                key={negocio.negocio_id}
                negocio={negocio}
                onClick={() => (negocio.negocio_id === 0 ? navigate("/ventas") : navigate(`/cadena/${negocio.negocio_id}`))}
                onEdit={() => abrirEditar(negocio)}
                onDelete={() => handleEliminar(negocio.negocio_id)}
              />
            ))}
          </div>
        )}
      </SectionCard>

      <WifiPuntos />

      <Modal
        isOpen={showCrear}
        onClose={cerrarModal}
        title={editingNegocio ? t("Editar Negocio") : t("Nuevo Negocio")}
        size="md"
      >
        <div className="space-y-4">
          <input
            type="text"
            value={nuevoNombre}
            onChange={(e) => setNuevoNombre(e.target.value)}
            placeholder={t("Nombre del negocio")}
            className="w-full rounded-xl border border-surface-600 bg-surface-900/50 px-4 py-2.5 text-sm text-surface-50 placeholder:text-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20"
            autoFocus
          />
          <textarea
            value={nuevaDescripcion}
            onChange={(e) => setNuevaDescripcion(e.target.value)}
            placeholder={t("Descripción (opcional)")}
            rows={3}
            className="w-full rounded-xl border border-surface-600 bg-surface-900/50 px-4 py-2.5 text-sm text-surface-50 placeholder:text-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20 resize-y"
          />
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={cerrarModal}>{t("Cancelar")}</Button>
          <Button onClick={editingNegocio ? handleEditar : handleCrear} disabled={!nuevoNombre.trim()}>
            {editingNegocio ? t("Guardar Cambios") : t("Crear Negocio")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
