import { useLang } from "../../i18n";
import { Badge } from "../../components/ui";

// Piezas compartidas por las tarjetas WiFi de Mi Caja (compacta) y Ajustes
// (completa): interruptor táctil, badge de conexión, resumen de la
// sincronización y último resultado del envío.

export function Switch({ activo, onToggle, label }) {
  return (
    <label className="flex cursor-pointer select-none items-center gap-3">
      <button
        type="button"
        role="switch"
        aria-checked={activo}
        onClick={onToggle}
        className={`h-6 w-10 shrink-0 rounded-full transition-colors ${
          activo ? "bg-primary-500" : "bg-surface-600"
        }`}
      >
        <span
          className={`m-1 block h-4 w-4 rounded-full bg-white transition-transform ${
            activo ? "translate-x-4" : ""
          }`}
        />
      </button>
      <span className="text-sm text-surface-200">{label}</span>
    </label>
  );
}

export function ConexionBadge({ conexion }) {
  const { t } = useLang();
  if (conexion?.conectado === true) {
    return <Badge variant="success" dot size="sm">{t("WiFi conectado")}</Badge>;
  }
  if (conexion?.conectado === false) {
    // Apagar el automático no es una desconexión: solo deja de vigilar.
    if (conexion.motivo === "auto_desactivado") {
      return <Badge variant="secondary" dot size="sm">{t("WiFi en espera")}</Badge>;
    }
    return <Badge variant="danger" dot size="sm">{t("Sin conexión por WiFi")}</Badge>;
  }
  return <Badge variant="secondary" dot size="sm">{t("WiFi en espera")}</Badge>;
}

// Resumen corto de un SincroResultado (catálogo aplicado).
export function resumenCatalogo(r, t) {
  const partes = [];
  if (r.ambito === "negocio" && r.negocio) {
    partes.push(t("Inventario del negocio «{negocio}»", { negocio: r.negocio }));
  }
  if (r.ventas_enviadas > 0) partes.push(t("{n} venta(s) enviada(s)", { n: r.ventas_enviadas }));
  if (r.ventas_fallidas > 0) partes.push(t("{n} venta(s) con error", { n: r.ventas_fallidas }));
  if (r.productos_creados > 0) partes.push(t("{n} producto(s) nuevo(s)", { n: r.productos_creados }));
  if (r.productos_actualizados > 0) partes.push(t("{n} producto(s) actualizado(s)", { n: r.productos_actualizados }));
  if (r.productos_reactivados > 0) partes.push(t("{n} producto(s) reactivado(s)", { n: r.productos_reactivados }));
  if (r.productos_desactivados > 0) partes.push(t("{n} producto(s) desactivado(s)", { n: r.productos_desactivados }));
  if (r.stock_actualizado > 0) partes.push(t("{n} stock(s) ajustado(s)", { n: r.stock_actualizado }));
  return partes.join(" · ") || t("Sin cambios pendientes");
}

// Último resultado de envío/sincronización (manual o automático). Los
// `detalles` vienen del backend y se muestran tal cual.
export function UltimoResultado({ ultimoEnvio }) {
  const { t } = useLang();
  if (!ultimoEnvio) {
    return <p className="text-xs text-surface-500">{t("Aún no hay envíos en esta sesión.")}</p>;
  }
  if (ultimoEnvio.error) {
    return (
      <p className="break-words text-xs text-danger-400">
        {t("Error: {error}", { error: String(ultimoEnvio.error).slice(0, 160) })}
      </p>
    );
  }
  if (ultimoEnvio.motivo === "catalogo") {
    return (
      <div className="space-y-0.5 text-xs">
        <p className="text-surface-300">
          {t("Catálogo actualizado:")} {resumenCatalogo(ultimoEnvio, t)}
        </p>
        {(ultimoEnvio.detalles || []).slice(0, 3).map((d, i) => (
          <p key={`det-${i}`} className="break-words text-surface-500">{d}</p>
        ))}
      </div>
    );
  }
  const enviadas = Number(ultimoEnvio.enviadas) || 0;
  const fallidas = Number(ultimoEnvio.fallidas) || 0;
  return (
    <div className="space-y-0.5 text-xs">
      <p className={fallidas > 0 ? "text-warning-400" : "text-success-400"}>
        {t("Envío {modo}: {n} venta(s) enviada(s)", {
          modo: ultimoEnvio.motivo === "auto" ? t("automático") : t("manual"),
          n: enviadas,
        })}
        {fallidas > 0 ? ` · ${t("{n} con error", { n: fallidas })}` : ""}
      </p>
      {(ultimoEnvio.detalles || []).slice(0, 3).map((d, i) => (
        <p key={`det-${i}`} className="break-words text-surface-500">{d}</p>
      ))}
    </div>
  );
}
