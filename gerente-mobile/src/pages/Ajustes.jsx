import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { HardDrive, Images, KeyRound, RefreshCw, Settings, Trash2 } from "lucide-react";
import { Badge, Button, ConfirmDialog, PageHeader, SectionCard } from "../components/ui";
import { useToast } from "../hooks/useToast";
import { useLang } from "../i18n";
import WifiAjustesCard from "./components/WifiAjustesCard";
import SyncOpsCard from "./components/SyncOpsCard";

// Tamaño legible para el resumen de fotos (KB/MB).
function tamanoLegible(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / (1024 * 1024)).toFixed(2)} MB`;
}

// Ajustes del mini app: sincronización WiFi (lado cliente), licencia (Fase 4)
// y gestión de las fotos guardadas en el dispositivo. Las fotos son locales:
// nunca viajan por WiFi ni forman parte de los comprobantes.
export default function Ajustes() {
  const { t } = useLang();
  const { success, error } = useToast();

  const [resumen, setResumen] = useState(null);
  const [cargando, setCargando] = useState(true);
  const [confirmarBorrado, setConfirmarBorrado] = useState(false);
  const [borrando, setBorrando] = useState(false);
  // Guarda síncrona contra doble toque: el estado de React se aplica después
  // del handler y dos toques rápidos podrían recorrer las fotos dos veces.
  const borrandoRef = useRef(false);

  const cargarResumen = useCallback(async () => {
    setCargando(true);
    try {
      const res = await invoke("resumen_fotos");
      setResumen({
        cantidad: Number(res?.cantidad) || 0,
        bytes: Number(res?.bytes) || 0,
      });
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargando(false);
    }
  }, [error]);

  useEffect(() => {
    cargarResumen();
  }, [cargarResumen]);

  // El backend solo expone el borrado por producto: se recorre la lista y se
  // elimina una por una (secuencial, para no pelear por el lock de SQLite).
  async function borrarTodasLasFotos() {
    if (borrandoRef.current) return;
    borrandoRef.current = true;
    setBorrando(true);
    let borradas = 0;
    try {
      const lista = await invoke("listar_fotos_productos");
      for (const foto of Array.isArray(lista) ? lista : []) {
        await invoke("eliminar_foto_producto", { productId: foto.product_id });
        borradas += 1;
      }
      success(t("{n} foto(s) eliminada(s)", { n: borradas }));
      setConfirmarBorrado(false);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      borrandoRef.current = false;
      setBorrando(false);
      // Refresca el resumen aunque el borrado se corte a medias.
      await cargarResumen();
    }
  }

  const cantidad = resumen?.cantidad ?? 0;
  const bytes = resumen?.bytes ?? 0;

  return (
    <div className="space-y-4 p-4">
      <PageHeader
        icon={Settings}
        title={t("Ajustes")}
        subtitle={t("WiFi, estado de la PC, licencia y fotos locales")}
      />

      <WifiAjustesCard />

      <SyncOpsCard />

      <SectionCard
        title={t("Licencia")}
        icon={KeyRound}
        action={
          <Badge variant="warning" size="sm">
            {t("Disponible en la Fase 4")}
          </Badge>
        }
      >
        <p className="text-sm text-surface-400">
          {t("Activación y estado de la licencia de este dispositivo.")}
        </p>
      </SectionCard>

      <SectionCard
        title={t("Fotos de productos")}
        icon={Images}
        action={
          <button
            type="button"
            onClick={cargarResumen}
            disabled={cargando}
            aria-label={t("Actualizar")}
            className="rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700 disabled:opacity-50"
          >
            <RefreshCw size={16} className={cargando ? "animate-spin" : ""} />
          </button>
        }
      >
        <div className="space-y-3">
          <div className="flex items-center justify-between gap-3 rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2.5">
            <div className="flex items-center gap-2 text-sm text-surface-300">
              <HardDrive size={16} className="text-surface-500" />
              {t("Espacio usado")}
            </div>
            <p className="font-mono text-sm font-semibold text-surface-50">
              {cargando
                ? "…"
                : `${t("{n} foto(s)", { n: cantidad })} · ${tamanoLegible(bytes)}`}
            </p>
          </div>
          <p className="text-xs text-surface-500">
            {t("Las fotos son locales del dispositivo y nunca se sincronizan por WiFi ni forman parte de los comprobantes.")}
          </p>
          <Button
            variant="danger"
            size="sm"
            icon={Trash2}
            onClick={() => setConfirmarBorrado(true)}
            disabled={cargando || cantidad === 0}
            className="w-full justify-center"
          >
            {t("Borrar todas")}
          </Button>
        </div>
      </SectionCard>

      <ConfirmDialog
        isOpen={confirmarBorrado}
        onClose={() => { if (!borrando) setConfirmarBorrado(false); }}
        onConfirm={borrarTodasLasFotos}
        title={t("Borrar todas las fotos")}
        message={t(
          "Se eliminarán las {n} fotos guardadas en este dispositivo. Esta acción no se puede deshacer.",
          { n: cantidad }
        )}
        confirmText={t("Sí, borrar todas")}
        variant="danger"
        isLoading={borrando}
      />
    </div>
  );
}
