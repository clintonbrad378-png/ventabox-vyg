import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Globe, Lock, Eye, EyeOff, Cloud, RefreshCw, CheckCircle2, AlertCircle, Trash2, KeyRound, QrCode } from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Input, Select, SectionCard, Modal } from "../../components/ui";

function hoyYmd() {
  const d = new Date();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const día = String(d.getDate()).padStart(2, "0");
  return `${d.getFullYear()}-${m}-${día}`;
}

function hoyYm() {
  return hoyYmd().slice(0, 7);
}

function addDias(ymd, n) {
  const [y, m, d] = ymd.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + n)).toISOString().slice(0, 10);
}

function rangoLimpieza(periodo, dia, mes) {
  if (periodo === "dia") {
    if (!dia) return null;
    return { desde: dia, hasta: addDias(dia, 1), etiqueta: "del día {dia}", params: { dia } };
  }
  if (periodo === "mes") {
    if (!mes) return null;
    const [y, m] = mes.split("-").map(Number);
    const hasta = m === 12 ? `${y + 1}-01-01` : `${y}-${String(m + 1).padStart(2, "0")}-01`;
    return { desde: `${mes}-01`, hasta, etiqueta: "del mes {mes}", params: { mes } };
  }
  return { desde: "1900-01-01", hasta: "9999-12-31", etiqueta: "de todo el historial", params: {} };
}

export default function SyncSection({ refreshKey }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [syncState, setSyncState] = useState(null);
  const [supabaseUrl, setSupabaseUrl] = useState("");
  const [supabaseKey, setSupabaseKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [syncInterval, setSyncInterval] = useState(300);
  const [consultaPin, setConsultaPin] = useState("");
  const [showPin, setShowPin] = useState(false);
  const [savingSync, setSavingSync] = useState(false);
  const [syncingNow, setSyncingNow] = useState(false);
  const [savingPin, setSavingPin] = useState(false);
  const [panelUrl, setPanelUrl] = useState("");
  const [savingPanelUrl, setSavingPanelUrl] = useState(false);
  const [confirmarLimpieza, setConfirmarLimpieza] = useState(false);
  const [limpiandoHistorial, setLimpiandoHistorial] = useState(false);
  const [periodo, setPeriodo] = useState("todo");
  const [fechaDia, setFechaDia] = useState(hoyYmd());
  const [fechaMes, setFechaMes] = useState(hoyYm());

  useEffect(() => {
    invoke("get_panel_url").then(u => { if (u) setPanelUrl(u); }).catch(() => {});
    loadSync();
  }, [refreshKey]);

  async function loadSync() {
    try {
      const st = await invoke("sync_status");
      setSyncState(st);
      setSupabaseUrl(st.url || "");
      setSyncInterval(st.interval_secs || 300);
    } catch (e) {
      error(String(e));
    }
  }

  async function handleSaveSupabase() {
    if (!supabaseUrl.trim() || !supabaseKey.trim()) {
      error(t("Completa la URL del proyecto y la clave de servicio"));
      return;
    }
    setSavingSync(true);
    try {
      const st = await invoke("sync_configure", {
        input: { url: supabaseUrl.trim(), service_key: supabaseKey.trim() },
      });
      setSyncState(st);

      const sync = await invoke("sync_now");
      setSyncState(prev => ({
        ...prev,
        last_sync: sync.last_sync,
        last_error: sync.last_error,
        synced_rows: sync.synced_rows,
        last_ok: sync.last_ok,
      }));
      if (sync.last_ok) {
        success(
          t("Credenciales guardadas y datos sincronizados: {n} registros subidos a la nube", { n: sync.synced_rows })
        );
      } else {
        error(
          t("Credenciales guardadas, pero la sincronización falló: {error}", { error: sync.last_error || t("error desconocido") })
        );
      }
    } catch (e) {
      error(String(e));
    } finally {
      setSavingSync(false);
    }
  }

  async function handleToggleSync() {
    const nuevo = !syncState?.enabled;
    try {
      const st = await invoke("sync_set_enabled", { enabled: nuevo });
      setSyncState(st);
      success(nuevo ? t("Sincronización automática activada") : t("Sincronización automática desactivada"));
    } catch (e) {
      error(String(e));
    }
  }

  async function handleIntervalChange(e) {
    const secs = Number(e.target.value);
    setSyncInterval(secs);
    try {
      const st = await invoke("sync_set_interval", { seconds: secs });
      setSyncState(st);
      success(t("Intervalo de sincronización actualizado"));
    } catch (err) {
      error(String(err));
    }
  }

  async function handleSyncNow() {
    setSyncingNow(true);
    try {
      const st = await invoke("sync_now");
      setSyncState(prev => ({ ...prev, last_sync: st.last_sync, last_error: st.last_error, synced_rows: st.synced_rows, last_ok: st.last_ok }));
      if (st.last_ok) {
        success(t("Sincronizado: {n} registros", { n: st.synced_rows }));
      } else {
        error(st.last_error || t("Error de sincronización"));
      }
    } catch (e) {
      error(String(e));
    } finally {
      setSyncingNow(false);
    }
  }

  async function handleLimpiarHistorial() {
    const rango = rangoLimpieza(periodo, fechaDia, fechaMes);
    if (!rango) {
      error(t("Selecciona una fecha para el borrado"));
      return;
    }
    setLimpiandoHistorial(true);
    try {
      const res = await invoke("sync_limpiar_historial", { desde: rango.desde, hasta: rango.hasta });
      setConfirmarLimpieza(false);
      success(res);
      await loadSync();
    } catch (e) {
      error(String(e));
    } finally {
      setLimpiandoHistorial(false);
    }
  }

  async function handleSavePin() {
    if (!consultaPin) {
      error(t("Ingresa un PIN de al menos 4 dígitos"));
      return;
    }
    setSavingPin(true);
    try {
      await invoke("remote_set_pin", { pin: consultaPin });
      setConsultaPin("");
      success(t("PIN de consulta guardado"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingPin(false);
    }
  }

  async function handleSavePanelUrl() {
    setSavingPanelUrl(true);
    try {
      await invoke("set_panel_url", { url: panelUrl.trim() });
      success(t("URL del panel web guardada"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingPanelUrl(false);
    }
  }

  return (
    <SectionCard title={t("Supabase · Acceso Online")} icon={Cloud}>
      <div className="space-y-5">
        <p className="text-sm text-surface-400">
          {t("Sincroniza los datos del negocio a la nube (Supabase) para consultarlos desde el celular o cualquier navegador con un PIN. La app sigue funcionando 100% local; la nube es solo lectura.")}
        </p>

        <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-4 space-y-4">
          <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
            <Globe size={16} className="text-primary-500" />
            {t("Credenciales del proyecto")}
          </h4>
          <div className="grid gap-4">
            <Input
              label={t("URL del proyecto")}
              value={supabaseUrl}
              onChange={(e) => setSupabaseUrl(e.target.value)}
              placeholder="https://abcdefg.supabase.co"
              disabled={auth.modo !== "gerente"}
            />
            <div className="flex gap-2 items-end">
              <Input
                label={t("Clave de servicio (service_role)")}
                type={showKey ? "text" : "password"}
                value={supabaseKey}
                onChange={(e) => setSupabaseKey(e.target.value)}
                placeholder="eyJhbGciOiJIUzI1NiIs..."
                disabled={auth.modo !== "gerente"}
                className="flex-1"
              />
              <Button
                variant="ghost"
                size="sm"
                icon={showKey ? EyeOff : Eye}
                onClick={() => setShowKey(!showKey)}
                className="text-surface-500"
              >
                {showKey ? t("Ocultar") : t("Ver")}
              </Button>
            </div>
            {auth.modo === "gerente" ? (
              <Button onClick={handleSaveSupabase} isLoading={savingSync} icon={CheckCircle2} disabled={savingSync || !supabaseUrl.trim() || !supabaseKey.trim()}>
                {t("Probar y Guardar")}
              </Button>
            ) : (
              <p className="text-xs text-surface-500 flex items-center gap-1">
                <Lock size={12} /> {t("Solo el gerente puede modificar las credenciales")}
              </p>
            )}
          </div>
        </div>

        <div className="flex items-center justify-between p-4 rounded-xl bg-surface-900/50 border border-surface-700">
          <div className="flex items-center gap-3">
            <RefreshCw size={20} className={syncState?.enabled ? "text-primary-500" : "text-surface-500"} />
            <div>
              <p className="text-sm font-medium text-surface-200">
                {syncState?.enabled ? t("Sincronización automática activa") : t("Sincronización automática desactivada")}
              </p>
              <p className="text-xs text-surface-500">
                {syncState?.enabled
                  ? t("Se sube lo modificado cada {n} minutos", { n: Math.round((syncState.interval_secs || 300) / 60) })
                  : t("Los datos solo se subirán al pulsar 'Sincronizar ahora'")}
              </p>
            </div>
          </div>
          <Button
            variant={syncState?.enabled ? "danger" : "primary"}
            size="sm"
            onClick={handleToggleSync}
            isLoading={savingSync}
            icon={syncState?.enabled ? RefreshCw : CheckCircle2}
            disabled={!syncState?.configured}
          >
            {syncState?.enabled ? t("Desactivar") : t("Activar")}
          </Button>
        </div>

        {syncState?.configured && (
          <div className="flex flex-wrap items-end gap-3">
            <div className="flex-1 min-w-[180px]">
              <Select
                label={t("Frecuencia de sincronización")}
                value={syncInterval}
                onChange={handleIntervalChange}
                options={[
                  { value: 60, label: t("Cada 1 minuto") },
                  { value: 300, label: t("Cada 5 minutos") },
                  { value: 900, label: t("Cada 15 minutos") },
                  { value: 1800, label: t("Cada 30 minutos") },
                  { value: 3600, label: t("Cada 1 hora") },
                ]}
              />
            </div>
              <Button
                variant="outline"
                icon={RefreshCw}
                onClick={handleSyncNow}
                isLoading={syncingNow}
                disabled={syncingNow}
              >
                {t("Sincronizar ahora")}
              </Button>
            </div>
          )}

          {syncState?.configured && (
            <div className="flex flex-wrap items-end gap-3 rounded-xl bg-surface-900/50 border border-danger-500/20 p-4">
              <div className="flex-1 min-w-[160px]">
                <Select
                  label={t("Borrar historial de")}
                  value={periodo}
                  onChange={(e) => setPeriodo(e.target.value)}
                  options={[
                    { value: "dia", label: t("Un día") },
                    { value: "mes", label: t("Un mes") },
                    { value: "todo", label: t("Todo el historial") },
                  ]}
                />
              </div>
              {periodo === "dia" && (
                <Input
                  label={t("Día")}
                  type="date"
                  value={fechaDia}
                  onChange={(e) => setFechaDia(e.target.value)}
                  className="flex-1 min-w-[160px]"
                />
              )}
              {periodo === "mes" && (
                <Input
                  label={t("Mes")}
                  type="month"
                  value={fechaMes}
                  onChange={(e) => setFechaMes(e.target.value)}
                  className="flex-1 min-w-[160px]"
                />
              )}
              <Button
                variant="danger"
                icon={Trash2}
                onClick={() => setConfirmarLimpieza(true)}
disabled={limpiandoHistorial || !rangoLimpieza(periodo, fechaDia, fechaMes)}
              >
                {t("Limpiar historial")}
              </Button>
            </div>
          )}

        {syncState?.configured && (
          <div className={`rounded-xl p-3 text-sm border ${
            syncState.last_ok
              ? "bg-success-500/10 border-success-500/20 text-success-400"
              : syncState.last_error
              ? "bg-danger-500/10 border-danger-500/20 text-danger-400"
              : "bg-surface-800/50 border-surface-700 text-surface-400"
          }`}>
            <div className="flex items-center gap-2">
              {syncState.last_ok ? (
                <CheckCircle2 size={16} className="shrink-0" />
              ) : syncState.last_error ? (
                <AlertCircle size={16} className="shrink-0" />
              ) : (
                <Cloud size={16} className="shrink-0" />
              )}
              <span className="font-medium">
                {syncState.last_ok
                  ? t("Sincronizado: {fecha} · {n} registros en la nube", { fecha: syncState.last_sync || "—", n: syncState.synced_rows })
                  : syncState.last_error
                  ? t("Error de sincronización: {error}", { error: syncState.last_error })
                  : t("Sin sincronizar aún — pulsa 'Sincronizar ahora' para subir los datos a la nube")}
              </span>
            </div>
          </div>
        )}

        <div className="border-t border-surface-700 pt-4 space-y-4">
          <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
            <KeyRound size={16} className="text-primary-500" />
            {t("PIN de consulta (celular)")}
          </h4>

          {syncState?.pin_guardado && syncState?.pin_actual && (
            <div className="flex gap-2 items-end max-w-sm">
              <div className="flex-1 relative">
                <Input
                  type={showPin ? "text" : "password"}
                  value={syncState.pin_actual}
                  readOnly
                  placeholder={t("PIN actual")}
                  className="flex-1 pr-10"
                />
                <button
                  type="button"
                  onClick={() => setShowPin(!showPin)}
                  className="absolute right-3 top-1/2 -translate-y-1/2 text-surface-400 hover:text-surface-200"
                  aria-label={showPin ? t("Ocultar PIN") : t("Ver PIN")}
                >
                  {showPin ? <EyeOff size={18} /> : <Eye size={18} />}
                </button>
              </div>
              <span className="text-xs text-success-400 whitespace-nowrap">{t("PIN actual")}</span>
            </div>
          )}

          <div className="flex gap-2 items-end max-w-sm">
            <Input
              type="password"
              value={consultaPin}
              onChange={(e) => setConsultaPin(e.target.value)}
              placeholder={t("Mínimo 4 dígitos (nuevo PIN)")}
              disabled={auth.modo !== "gerente"}
              className="flex-1"
            />
            <Button onClick={handleSavePin} isLoading={savingPin} disabled={!consultaPin || auth.modo !== "gerente"}>
              {t("Guardar PIN")}
            </Button>
          </div>
          {syncState?.pin_guardado && (
            <p className="text-xs text-success-400 flex items-center gap-1">
              <CheckCircle2 size={12} /> {t("PIN de consulta configurado")}
            </p>
          )}
          <p className="text-xs text-surface-500">
            {t("El celular abrirá el panel web y pedirá este PIN para ver inventario, ventas y movimientos.")}
          </p>
        </div>

        <div className="border-t border-surface-700 pt-4 space-y-4">
          <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
            <QrCode size={16} className="text-primary-500" />
            {t("Panel web (acceso desde el celular)")}
          </h4>
          <div className="flex gap-2 items-end">
            <Input
              label={t("URL del panel desplegado")}
              value={panelUrl}
              onChange={(e) => setPanelUrl(e.target.value)}
              placeholder="https://tu-panel.netlify.app"
              disabled={auth.modo !== "gerente"}
              className="flex-1"
            />
            <Button onClick={handleSavePanelUrl} isLoading={savingPanelUrl} disabled={!panelUrl.trim() || auth.modo !== "gerente"}>
              {t("Guardar")}
            </Button>
          </div>
          {panelUrl && (
            <div className="flex flex-col items-center gap-2 p-3 rounded-xl bg-surface-900/50 border border-surface-700">
              <div className="p-2 rounded-lg bg-white">
                <QRCodeCanvas value={panelUrl} size={150} fgColor="#000000" bgColor="#ffffff" />
              </div>
              <p className="text-xs text-surface-400 text-center break-all max-w-xs">{panelUrl}</p>
              <p className="text-xs text-surface-500 text-center">
                {t("Escanea con el celular para abrir el panel de consulta")}
              </p>
            </div>
          )}
          <p className="text-xs text-surface-500">
            {t("Despliega la carpeta {panel} en Netlify o Vercel (gratis) y pega aquí su URL.", { panel: "panel/" })}
          </p>
        </div>
      </div>

      <Modal
        isOpen={confirmarLimpieza}
        onClose={() => setConfirmarLimpieza(false)}
        title={t("Limpiar historial en la nube")}
        description={t("Esta acción no se puede deshacer.")}
        closeOnOverlayClick={false}
        size="sm"
      >
        <div className="space-y-4">
          <p className="text-sm text-surface-300">
            {t("Se borrarán en la nube (Supabase) y en la app")}{" "}
            <strong>{t(rangoLimpieza(periodo, fechaDia, fechaMes)?.etiqueta || "del periodo seleccionado", rangoLimpieza(periodo, fechaDia, fechaMes)?.params)}</strong>:{" "}
            {t("ventas, movimientos, mermas y cierres de día.")} {t("Los productos y los inventarios de tienda y almacén se conservan.")}
          </p>
          <p className="text-sm text-surface-400">
            {t("La app dejará de subir el historial eliminado, aliviando la base de datos en la nube.")}
          </p>
          <div className="flex justify-end gap-3">
            <Button variant="outline" onClick={() => setConfirmarLimpieza(false)}>
              {t("Cancelar")}
            </Button>
            <Button
              variant="danger"
              icon={Trash2}
              onClick={handleLimpiarHistorial}
              isLoading={limpiandoHistorial}
              disabled={limpiandoHistorial || !rangoLimpieza(periodo, fechaDia, fechaMes)}
            >
              {t("Sí, limpiar historial")}
            </Button>
          </div>
        </div>
      </Modal>
    </SectionCard>
  );
}
