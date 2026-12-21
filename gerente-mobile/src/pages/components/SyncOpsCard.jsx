import { useState } from "react";
import { RefreshCw, Send, Trash2, Wifi } from "lucide-react";
import { useLang } from "../../i18n";
import { CLAVES_ESPEJO, useEspejoOps } from "../../hooks/useEspejoOps";
import { etiquetaTipoOp } from "../../utils/ops";
import { Badge, Button, ConfirmDialog, SectionCard } from "../../components/ui";

// Nombre visible de cada sección del espejo.
function etiquetaEspejo(clave, t) {
  switch (clave) {
    case "config":
      return t("Configuración");
    case "caja":
      return t("Caja");
    case "creditos":
      return t("Créditos");
    case "ventas_hoy":
      return t("Ventas de hoy");
    default:
      return clave;
  }
}

// Tarjeta de Ajustes: foto del estado de la PC (espejo), cola de operaciones
// del teléfono y acciones para sincronizar el estado y enviar la cola.
export default function SyncOpsCard() {
  const { t } = useLang();
  const sync = useEspejoOps();
  const [descartando, setDescartando] = useState(null);

  return (
    <SectionCard
      title={t("Estado de la PC y operaciones")}
      icon={Wifi}
      action={
        <button
          type="button"
          onClick={sync.refrescar}
          aria-label={t("Actualizar")}
          className="rounded-lg p-1.5 text-surface-400 transition-colors active:bg-surface-700"
        >
          <RefreshCw size={16} />
        </button>
      }
      contentClassName="space-y-4"
    >
      <p className="text-sm text-surface-400">
        {t("Espejo del estado de la PC y operaciones del teléfono.")}
      </p>

      {!sync.hayDestino && (
        <p className="rounded-xl border border-warning-500/30 bg-warning-500/5 px-3 py-2 text-xs text-warning-400">
          {t("No hay destino WiFi configurado. Configúralo en la sección WiFi de arriba para sincronizar con la PC.")}
        </p>
      )}

      {/* Última actualización por sección del espejo */}
      <div className="grid grid-cols-2 gap-2">
        {CLAVES_ESPEJO.map((clave) => (
          <div
            key={clave}
            className="rounded-xl border border-surface-700 bg-surface-900/40 px-3 py-2"
          >
            <p className="text-[11px] text-surface-400">{etiquetaEspejo(clave, t)}</p>
            <p className="mt-0.5 truncate font-mono text-xs text-surface-200">
              {sync.actualizado[clave] ? sync.actualizado[clave].slice(5, 16) : t("Sin datos")}
            </p>
          </div>
        ))}
      </div>

      {/* Acciones: estado (descarga) y operaciones (subida) */}
      <div className="space-y-2">
        <Button
          variant="outline"
          size="sm"
          icon={RefreshCw}
          onClick={() => sync.sincronizarEstado()}
          isLoading={sync.sincronizando}
          disabled={sync.sincronizando}
          fullWidth
        >
          {t("Actualizar desde la PC")}
        </Button>
        <Button
          size="sm"
          icon={Send}
          onClick={() => sync.enviarOps()}
          isLoading={sync.enviandoOps}
          disabled={sync.enviandoOps}
          fullWidth
        >
          {t("Enviar operaciones")}
        </Button>
        <p className="text-[11px] text-surface-500">
          {t("También se envían las ventas pendientes antes de las operaciones.")}
        </p>
      </div>

      {/* Cola de operaciones pendientes o con error */}
      <div className="space-y-2 border-t border-surface-700 pt-3">
        <div className="flex items-center justify-between gap-2">
          <p className="text-xs font-semibold text-surface-200">{t("Operaciones en cola")}</p>
          <Badge variant={sync.ops.length > 0 ? "warning" : "secondary"} size="sm">
            {sync.ops.length}
          </Badge>
        </div>
        {sync.ops.length === 0 ? (
          <p className="text-sm text-surface-500">{t("No hay operaciones pendientes.")}</p>
        ) : (
          <div className="space-y-2">
            {sync.ops.map((op) => (
              <div
                key={op.id}
                className="space-y-1 rounded-xl border border-surface-700 bg-surface-900/40 p-3"
              >
                <div className="flex items-center justify-between gap-2">
                  <p className="truncate text-sm font-medium text-surface-100">
                    {etiquetaTipoOp(op.tipo, t)}
                  </p>
                  <div className="flex shrink-0 items-center gap-1.5">
                    <Badge variant={op.estado === "error" ? "danger" : "warning"} size="sm">
                      {op.estado === "error" ? t("Error") : t("Pendiente")}
                    </Badge>
                    <button
                      type="button"
                      onClick={() => setDescartando(op)}
                      aria-label={t("Descartar")}
                      className="rounded-lg p-1 text-surface-400 transition-colors active:bg-surface-700"
                    >
                      <Trash2 size={14} />
                    </button>
                  </div>
                </div>
                <p className="font-mono text-[11px] text-surface-500">{op.created_at}</p>
                {op.error && (
                  <p className="break-words text-[11px] text-danger-400">{op.error}</p>
                )}
              </div>
            ))}
          </div>
        )}
      </div>

      <ConfirmDialog
        isOpen={!!descartando}
        onClose={() => setDescartando(null)}
        onConfirm={async () => {
          if (!descartando) return;
          await sync.descartarOp(descartando.id);
          setDescartando(null);
        }}
        title={t("Descartar operación")}
        message={
          descartando
            ? t("Se descartará la operación «{tipo}» del {fecha}. No se aplicará en la PC.", {
                tipo: etiquetaTipoOp(descartando.tipo, t),
                fecha: descartando.created_at,
              })
            : ""
        }
        confirmText={t("Descartar")}
        variant="danger"
      />
    </SectionCard>
  );
}
