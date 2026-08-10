import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Warehouse, Plus, Trash2, RefreshCw } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { Button, Input, Modal, Badge } from "../components/ui";

export default function Almacenes() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [almacenes, setAlmacenes] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showCrear, setShowCrear] = useState(false);
  const [nuevoNombre, setNuevoNombre] = useState("");

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setAlmacenes(await invoke("listar_almacenes"));
    } catch (e) {
      error(String(e));
    } finally {
      setLoading(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  async function crear() {
    if (!nuevoNombre.trim()) return;
    try {
      await invoke("crear_almacen", { nombre: nuevoNombre.trim() });
      success(t("Almacén creado correctamente"));
      setShowCrear(false);
      setNuevoNombre("");
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  async function eliminar(id) {
    if (!confirm(t("¿Eliminar este almacén? Todo su inventario se perderá."))) return;
    try {
      await invoke("eliminar_almacen", { id });
      success(t("Almacén eliminado"));
      cargar();
    } catch (e) {
      error(String(e));
    }
  }

  return (
    <div className="space-y-6">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Warehouse size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Almacenes")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Administra los almacenes del sistema")}</p>
        </div>
        <Button onClick={() => { setNuevoNombre(""); setShowCrear(true); }} icon={Plus}>
          {t("Nuevo Almacén")}
        </Button>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-4">
        {loading ? (
          [1,2,3,4,5,6].map(i => (
            <div key={i} className="animate-pulse h-24 rounded-xl bg-surface-800/50 border border-surface-700" />
          ))
        ) : almacenes.length === 0 ? (
          <div className="col-span-full text-center py-16 text-surface-500">
            <Warehouse className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p className="text-lg font-medium">{t("No hay almacenes")}</p>
            <p className="text-sm mt-1">{t("Crea tu primer almacén para empezar")}</p>
          </div>
        ) : (
          almacenes.map((a) => (
            <div
              key={a.id}
              className="rounded-xl border border-surface-700 bg-surface-800/50 p-5 flex items-center justify-between hover:border-primary-500/30 transition-colors"
            >
              <div>
                <h3 className="font-semibold text-surface-50">{a.nombre}</h3>
                <p className="text-xs text-surface-500 mt-1">{t("Creado: {fecha}", { fecha: a.created_at?.slice(0, 10) })}</p>
              </div>
              <button
                onClick={() => eliminar(a.id)}
                className="text-surface-500 hover:text-danger-500 p-2 rounded-lg hover:bg-danger-500/10 transition-colors"
                aria-label={t("Eliminar almacén")}
              >
                <Trash2 size={16} strokeWidth={1.5} />
              </button>
            </div>
          ))
        )}
      </div>

      <Modal isOpen={showCrear} onClose={() => setShowCrear(false)} title={t("Nuevo Almacén")} size="sm">
        <Input
          label={t("Nombre del almacén")}
          value={nuevoNombre}
          onChange={(e) => setNuevoNombre(e.target.value)}
          placeholder={t("Ej: Almacén Norte")}
          onKeyDown={(e) => e.key === "Enter" && crear()}
        />
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowCrear(false)}>{t("Cancelar")}</Button>
          <Button onClick={crear} disabled={!nuevoNombre.trim()}>{t("Crear")}</Button>
        </div>
      </Modal>
    </div>
  );
}
