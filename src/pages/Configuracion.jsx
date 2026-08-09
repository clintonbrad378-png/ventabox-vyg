import { useState, useEffect } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Settings, Shield, Lock, Unlock, Eye, EyeOff, KeyRound, Download, Upload, Keyboard, FileSpreadsheet, AlertCircle, CheckCircle2, Smartphone, Image, Trash2, QrCode, Cloud, RefreshCw, Globe } from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../context/AuthContext";
import { Button, Input, Select, SectionCard, Badge, Modal } from "../components/ui";

export default function Configuracion() {
  const { success, error } = useToast();
  const auth = useAuth();
  const [passwordEnabled, setLocalEnabled] = useState(auth.passwordEnabled);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [saving, setSaving] = useState(false);
  const [backingUp, setBackingUp] = useState(false);
  const [restoring, setRestoring] = useState(false);
  const [enterAction, setEnterAction] = useState("cobrar");
  const [savingEnter, setSavingEnter] = useState(false);
  const [importDestino, setImportDestino] = useState("general");
  const [archivo, setArchivo] = useState(null);
  const [importando, setImportando] = useState(false);
  const [resultado, setResultado] = useState(null);

  const [tarjetaCodigo, setTarjetaCodigo] = useState("");
  const [transferenciaLimite, setTransferenciaLimite] = useState(1500);
  const [savingTransfer, setSavingTransfer] = useState(false);
  const [showPinModal, setShowPinModal] = useState(false);
  const [pinInput, setPinInput] = useState("");
  const [qrImagePath, setQrImagePath] = useState(null);
  const [qrPreviewUrl, setQrPreviewUrl] = useState(null);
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

  useEffect(() => {
    invoke("get_tarjeta_codigo").then(v => { if (v) setTarjetaCodigo(v); }).catch(() => {});
    invoke("get_transferencia_limite").then(v => setTransferenciaLimite(v)).catch(() => {});
    invoke("get_qr_image").then(path => {
      if (path) {
        setQrImagePath(path);
        setQrPreviewUrl(convertFileSrc(path));
      }
    }).catch(() => {});
    invoke("get_panel_url").then(u => { if (u) setPanelUrl(u); }).catch(() => {});
    loadSync();
  }, []);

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

  useEffect(() => {
    invoke("get_enter_key_action")
      .then(c => setEnterAction(c.action))
      .catch(() => {});
  }, []);

  async function handleTogglePassword() {
    const nuevoEstado = !passwordEnabled;
    if (nuevoEstado && !auth.tienePassword) {
      error("Primero establece una contraseña (Sección 'Seguridad')");
      return;
    }
    setSaving(true);
    try {
      await invoke("set_password_enabled", { enabled: nuevoEstado });
      setLocalEnabled(nuevoEstado);
      auth.setPasswordEnabled(nuevoEstado);
      success(nuevoEstado ? "Protección por contraseña activada" : "Protección por contraseña desactivada");
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleSetPassword() {
    if (!newPassword) {
      error("La contraseña no puede estar vacía");
      return;
    }
    if (newPassword.length < 4) {
      error("La contraseña debe tener al menos 4 caracteres");
      return;
    }
    if (newPassword !== confirmPassword) {
      error("Las contraseñas no coinciden");
      return;
    }

    if (auth.tienePassword && !currentPassword) {
      error("Ingresa tu contraseña actual para poder cambiarla");
      return;
    }

    if (auth.tienePassword && currentPassword) {
      const ok = await invoke("verify_password", { password: currentPassword });
      if (!ok) {
        error("La contraseña actual no es correcta");
        return;
      }
    }

    setSaving(true);
    try {
      await invoke("set_password", { password: newPassword });
      auth.setTienePassword(true);
      success("Contraseña guardada correctamente");
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleSaveEnterAction() {
    setSavingEnter(true);
    try {
      await invoke("set_enter_key_action", { action: enterAction });
      success("Atajo de teclado guardado");
    } catch (e) {
      error(String(e));
    } finally {
      setSavingEnter(false);
    }
  }

  async function handleSeleccionarArchivo() {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          { name: "Archivos de productos", extensions: ["csv", "xlsx", "xls", "ods"] },
        ],
      });
      if (selected) {
        setArchivo(selected);
        setResultado(null);
      }
    } catch (e) {
      error("Error al seleccionar archivo: " + e);
    }
  }

  async function handleUploadQr() {
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: "Imágenes", extensions: ["png", "jpg", "jpeg", "gif", "webp"] }],
      });
      if (selected) {
        const savedPath = await invoke("save_qr_image", { sourcePath: selected });
        setQrImagePath(savedPath);
        setQrPreviewUrl(convertFileSrc(savedPath));
        success("Imagen QR guardada correctamente");
      }
    } catch (e) {
      error("Error al subir imagen: " + e);
    }
  }

  async function handleDeleteQr() {
    try {
      await invoke("delete_qr_image");
      setQrImagePath(null);
      setQrPreviewUrl(null);
      success("Imagen QR eliminada");
    } catch (e) {
      error("Error al eliminar imagen: " + e);
    }
  }

  async function saveTransferConfig() {
    try {
      await invoke("set_tarjeta_codigo", { codigo: tarjetaCodigo.trim() });
      await invoke("set_transferencia_limite", { limite: transferenciaLimite });
      success("Configuración de transferencia guardada");
      setShowPinModal(false);
      setPinInput("");
    } catch (e) {
      error(String(e));
    }
  }

  async function handlePinConfirm() {
    if (!pinInput) return;
    try {
      // Si no hay contraseña configurada no existe PIN que verificar.
      if (auth.tienePassword) {
        const ok = await invoke("verify_password", { password: pinInput });
        if (!ok) {
          error("PIN incorrecto");
          setPinInput("");
          return;
        }
      }
      await saveTransferConfig();
    } catch (e) {
      error(String(e));
    }
  }

  async function handleImportar() {
    if (!archivo) return;
    setImportando(true);
    setResultado(null);
    try {
      const res = await invoke("importar_productos", { ruta: archivo, destino: importDestino });
      setResultado(res);
      if (res.errors.length === 0) {
        success(`${res.imported} producto${res.imported !== 1 ? "s" : ""} importado${res.imported !== 1 ? "s" : ""} correctamente`);
      } else {
        success(`${res.imported} producto${res.imported !== 1 ? "s" : ""} importado${res.imported !== 1 ? "s" : ""} con ${res.errors.length} error${res.errors.length !== 1 ? "es" : ""}`);
      }
    } catch (e) {
      error(String(e));
      setResultado({ imported: 0, errors: [String(e)] });
    } finally {
      setImportando(false);
    }
  }

  async function handleSaveSupabase() {
    if (!supabaseUrl.trim() || !supabaseKey.trim()) {
      error("Completa la URL del proyecto y la clave de servicio");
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
          `Credenciales guardadas y datos sincronizados: ${sync.synced_rows} registros subidos a la nube`
        );
      } else {
        error(
          `Credenciales guardadas, pero la sincronización falló: ${sync.last_error || "error desconocido"}`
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
      success(nuevo ? "Sincronización automática activada" : "Sincronización automática desactivada");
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
      success("Intervalo de sincronización actualizado");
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
        success(`Sincronizado: ${st.synced_rows} registros`);
      } else {
        error(st.last_error || "Error de sincronización");
      }
    } catch (e) {
      error(String(e));
    } finally {
      setSyncingNow(false);
    }
  }

  async function handleLimpiarHistorial() {
    setLimpiandoHistorial(true);
    try {
      const res = await invoke("sync_limpiar_historial");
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
      error("Ingresa un PIN de al menos 4 dígitos");
      return;
    }
    setSavingPin(true);
    try {
      await invoke("remote_set_pin", { pin: consultaPin });
      setConsultaPin("");
      success("PIN de consulta guardado");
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
      success("URL del panel web guardada");
    } catch (e) {
      error(String(e));
    } finally {
      setSavingPanelUrl(false);
    }
  }

  return (
    <div className="space-y-6 max-w-2xl">
      <div>
        <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
          <Settings size={22} strokeWidth={1.5} className="text-primary-500" />
          Configuración
        </h2>
        <p className="text-surface-500 text-sm mt-1">Gestiona la seguridad y preferencias del sistema</p>
      </div>

      <SectionCard title="Protección por Contraseña" icon={Shield}>
        <div className="space-y-6">
          <div className="flex items-center justify-between p-4 rounded-xl bg-surface-900/50 border border-surface-700">
            <div className="flex items-center gap-3">
              {passwordEnabled ? (
                <Lock size={20} className="text-primary-500" />
              ) : (
                <Unlock size={20} className="text-surface-500" />
              )}
              <div>
                <p className="text-sm font-medium text-surface-200">
                  {passwordEnabled ? "Protección activada" : "Protección desactivada"}
                </p>
                <p className="text-xs text-surface-500">
                  {passwordEnabled
                    ? "Los dependientes necesitarán contraseña para acceder a secciones restringidas"
                    : "Todos los usuarios pueden acceder a todas las secciones"}
                </p>
              </div>
            </div>
            <Button
              variant={passwordEnabled ? "danger" : "primary"}
              size="sm"
              onClick={handleTogglePassword}
              isLoading={saving}
              icon={passwordEnabled ? Lock : Unlock}
            >
              {passwordEnabled ? "Desactivar" : "Activar"}
            </Button>
          </div>

          <div className="border-t border-surface-700 pt-4">
            <h4 className="text-sm font-medium text-surface-200 mb-4 flex items-center gap-2">
              <KeyRound size={16} className="text-primary-500" />
              {auth.tienePassword ? "Cambiar contraseña" : "Establecer contraseña"}
            </h4>
            <div className="space-y-4 max-w-sm">
              {auth.tienePassword && (
                <Input
                  label="Contraseña actual"
                  type={showPassword ? "text" : "password"}
                  value={currentPassword}
                  onChange={(e) => setCurrentPassword(e.target.value)}
                  placeholder="Ingresa tu contraseña actual"
                />
              )}
              <Input
                label="Nueva contraseña"
                type={showPassword ? "text" : "password"}
                value={newPassword}
                onChange={(e) => setNewPassword(e.target.value)}
                placeholder="Mínimo 4 caracteres"
              />
              <Input
                label="Confirmar contraseña"
                type={showPassword ? "text" : "password"}
                value={confirmPassword}
                onChange={(e) => setConfirmPassword(e.target.value)}
                placeholder="Repite la contraseña"
              />
              <div className="flex items-center gap-3">
                <Button
                  variant="ghost"
                  size="sm"
                  icon={showPassword ? EyeOff : Eye}
                  onClick={() => setShowPassword(!showPassword)}
                  className="text-surface-500"
                >
                  {showPassword ? "Ocultar" : "Mostrar"}
                </Button>
                <Button
                  onClick={handleSetPassword}
                  disabled={!newPassword || !confirmPassword || saving}
                  isLoading={saving}
                  size="sm"
                >
                  {auth.tienePassword ? "Cambiar contraseña" : "Guardar contraseña"}
                </Button>
              </div>
            </div>
          </div>
        </div>
      </SectionCard>

      <SectionCard title="Atajos de Teclado" icon={Keyboard}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            Configura el comportamiento de la tecla <kbd className="px-1.5 py-0.5 rounded bg-surface-700 text-surface-200 text-xs font-mono">Enter</kbd> en la sección de Ventas cuando hay productos en el carrito.
          </p>
          <div className="flex items-end gap-3">
            <Select
              label="Acción al presionar Enter en Ventas"
              value={enterAction}
              onChange={(e) => setEnterAction(e.target.value)}
              options={[
                { value: "cobrar", label: "Cobrar" },
                { value: "imprimir_factura", label: "Cobrar e Imprimir Factura" },
              ]}
              className="flex-1"
            />
            <Button
              onClick={handleSaveEnterAction}
              isLoading={savingEnter}
              disabled={savingEnter}
            >
              Guardar
            </Button>
          </div>
          <div className="text-xs text-surface-500 space-y-1 mt-3">
            <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F5</kbd> — Recargar datos en página actual</p>
            <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">Ctrl+F</kbd> — Enfocar campo de búsqueda</p>
            <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F11</kbd> — Pantalla completa</p>
          </div>
        </div>
      </SectionCard>

      <SectionCard title="Respaldo de Base de Datos" icon={Download}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            Exporta una copia de seguridad de todos tus datos o restaura desde un archivo previo.
          </p>
          <div className="flex flex-wrap gap-3">
            <Button
              icon={Download}
              variant="primary"
              onClick={async () => {
                setBackingUp(true);
                try {
                  const path = await invoke("crear_respaldo");
                  success(`Respaldo creado: ${path}`);
                } catch (e) {
                  error(String(e));
                } finally {
                  setBackingUp(false);
                }
              }}
              isLoading={backingUp}
            >
              Crear Respaldo
            </Button>
            <Button
              icon={Upload}
              variant="danger"
              onClick={async () => {
                setRestoring(true);
                try {
                  const msg = await invoke("restaurar_respaldo");
                  success(msg);
                  loadSync();
                } catch (e) {
                  error(String(e));
                } finally {
                  setRestoring(false);
                }
              }}
              isLoading={restoring}
            >
              Restaurar Respaldo
            </Button>
          </div>
          <p className="text-xs text-surface-500">
            La restauración reemplazará todos los datos actuales con los del archivo seleccionado.
          </p>
        </div>
      </SectionCard>

      <SectionCard title="Supabase · Acceso Online" icon={Cloud}>
        <div className="space-y-5">
          <p className="text-sm text-surface-400">
            Sincroniza los datos del negocio a la nube (Supabase) para consultarlos desde el celular o cualquier navegador con un PIN. La app sigue funcionando 100% local; la nube es solo lectura.
          </p>

          <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-4 space-y-4">
            <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
              <Globe size={16} className="text-primary-500" />
              Credenciales del proyecto
            </h4>
            <div className="grid gap-4">
              <Input
                label="URL del proyecto"
                value={supabaseUrl}
                onChange={(e) => setSupabaseUrl(e.target.value)}
                placeholder="https://abcdefg.supabase.co"
                disabled={auth.modo !== "gerente"}
              />
              <div className="flex gap-2 items-end">
                <Input
                  label="Clave de servicio (service_role)"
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
                  {showKey ? "Ocultar" : "Ver"}
                </Button>
              </div>
              {auth.modo === "gerente" ? (
                <Button onClick={handleSaveSupabase} isLoading={savingSync} icon={CheckCircle2} disabled={savingSync || !supabaseUrl.trim() || !supabaseKey.trim()}>
                  Probar y Guardar
                </Button>
              ) : (
                <p className="text-xs text-surface-500 flex items-center gap-1">
                  <Lock size={12} /> Solo el gerente puede modificar las credenciales
                </p>
              )}
            </div>
          </div>

          <div className="flex items-center justify-between p-4 rounded-xl bg-surface-900/50 border border-surface-700">
            <div className="flex items-center gap-3">
              <RefreshCw size={20} className={syncState?.enabled ? "text-primary-500" : "text-surface-500"} />
              <div>
                <p className="text-sm font-medium text-surface-200">
                  {syncState?.enabled ? "Sincronización automática activa" : "Sincronización automática desactivada"}
                </p>
                <p className="text-xs text-surface-500">
                  {syncState?.enabled
                    ? `Se sube lo modificado cada ${Math.round((syncState.interval_secs || 300) / 60)} minutos`
                    : "Los datos solo se subirán al pulsar 'Sincronizar ahora'"}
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
              {syncState?.enabled ? "Desactivar" : "Activar"}
            </Button>
          </div>

          {syncState?.configured && (
            <div className="flex flex-wrap items-end gap-3">
              <div className="flex-1 min-w-[180px]">
                <Select
                  label="Frecuencia de sincronización"
                  value={syncInterval}
                  onChange={handleIntervalChange}
                  options={[
                    { value: 60, label: "Cada 1 minuto" },
                    { value: 300, label: "Cada 5 minutos" },
                    { value: 900, label: "Cada 15 minutos" },
                    { value: 1800, label: "Cada 30 minutos" },
                    { value: 3600, label: "Cada 1 hora" },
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
                Sincronizar ahora
              </Button>
              <Button
                variant="danger"
                icon={Trash2}
                onClick={() => setConfirmarLimpieza(true)}
                disabled={limpiandoHistorial}
              >
                Limpiar historial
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
                    ? `Sincronizado: ${syncState.last_sync || "—"} · ${syncState.synced_rows} registros en la nube`
                    : syncState.last_error
                    ? `Error de sincronización: ${syncState.last_error}`
                    : "Sin sincronizar aún — pulsa 'Sincronizar ahora' para subir los datos a la nube"}
                </span>
              </div>
            </div>
          )}

          <div className="border-t border-surface-700 pt-4 space-y-4">
            <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
              <KeyRound size={16} className="text-primary-500" />
              PIN de consulta (celular)
            </h4>

            {syncState?.pin_guardado && syncState?.pin_actual && (
              <div className="flex gap-2 items-end max-w-sm">
                <div className="flex-1 relative">
                  <Input
                    type={showPin ? "text" : "password"}
                    value={syncState.pin_actual}
                    readOnly
                    placeholder="PIN actual"
                    className="flex-1 pr-10"
                  />
                  <button
                    type="button"
                    onClick={() => setShowPin(!showPin)}
                    className="absolute right-3 top-1/2 -translate-y-1/2 text-surface-400 hover:text-surface-200"
                    aria-label={showPin ? "Ocultar PIN" : "Ver PIN"}
                  >
                    {showPin ? <EyeOff size={18} /> : <Eye size={18} />}
                  </button>
                </div>
                <span className="text-xs text-success-400 whitespace-nowrap">PIN actual</span>
              </div>
            )}

            <div className="flex gap-2 items-end max-w-sm">
              <Input
                type="password"
                value={consultaPin}
                onChange={(e) => setConsultaPin(e.target.value)}
                placeholder="Mínimo 4 dígitos (nuevo PIN)"
                disabled={auth.modo !== "gerente"}
                className="flex-1"
              />
              <Button onClick={handleSavePin} isLoading={savingPin} disabled={!consultaPin || auth.modo !== "gerente"}>
                Guardar PIN
              </Button>
            </div>
            {syncState?.pin_guardado && (
              <p className="text-xs text-success-400 flex items-center gap-1">
                <CheckCircle2 size={12} /> PIN de consulta configurado
              </p>
            )}
            <p className="text-xs text-surface-500">
              El celular abrirá el panel web y pedirá este PIN para ver inventario, ventas y movimientos.
            </p>
          </div>

          <div className="border-t border-surface-700 pt-4 space-y-4">
            <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
              <QrCode size={16} className="text-primary-500" />
              Panel web (acceso desde el celular)
            </h4>
            <div className="flex gap-2 items-end">
              <Input
                label="URL del panel desplegado"
                value={panelUrl}
                onChange={(e) => setPanelUrl(e.target.value)}
                placeholder="https://tu-panel.netlify.app"
                disabled={auth.modo !== "gerente"}
                className="flex-1"
              />
              <Button onClick={handleSavePanelUrl} isLoading={savingPanelUrl} disabled={!panelUrl.trim() || auth.modo !== "gerente"}>
                Guardar
              </Button>
            </div>
            {panelUrl && (
              <div className="flex flex-col items-center gap-2 p-3 rounded-xl bg-surface-900/50 border border-surface-700">
                <div className="p-2 rounded-lg bg-white">
                  <QRCodeCanvas value={panelUrl} size={150} fgColor="#000000" bgColor="#ffffff" />
                </div>
                <p className="text-xs text-surface-400 text-center break-all max-w-xs">{panelUrl}</p>
                <p className="text-xs text-surface-500 text-center">
                  Escanea con el celular para abrir el panel de consulta
                </p>
              </div>
            )}
            <p className="text-xs text-surface-500">
              Despliega la carpeta <span className="font-mono text-primary-400">panel/</span> en Netlify o Vercel (gratis) y pega aquí su URL.
            </p>
          </div>
        </div>
      </SectionCard>

      <SectionCard title="Modo de Acceso" icon={Shield}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            Modo actual: <Badge variant={auth.modo === "gerente" ? "primary" : "secondary"}>
              {auth.modo === "gerente" ? "Gerente" : "Dependiente"}
            </Badge>
          </p>
          <p className="text-xs text-surface-500">
            {auth.modo === "gerente"
              ? "Tienes acceso completo a todas las secciones del sistema."
              : "Solo puedes acceder a la sección de Ventas."}
          </p>
        </div>
      </SectionCard>

      <SectionCard title="Transferencia Bancaria" icon={Smartphone}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            Configura los datos para cobros por transferencia bancaria (pago mixto).
          </p>
          <div className="flex gap-6">
            <div className="flex-1 space-y-4">
              <Input
                label="Número de tarjeta"
                value={tarjetaCodigo}
                onChange={(e) => setTarjetaCodigo(e.target.value)}
                placeholder="Ej: 1234 5678 9012 3456"
                disabled={auth.modo !== "gerente"}
              />
              <Input
                label="Límite de transferencia (MN)"
                type="number"
                value={transferenciaLimite}
                onChange={(e) => setTransferenciaLimite(Number(e.target.value))}
                disabled={auth.modo !== "gerente"}
              />
              {auth.modo === "gerente" && (
                <Button
                  onClick={() => {
                    if (auth.tienePassword) {
                      setShowPinModal(true);
                    } else {
                      saveTransferConfig();
                    }
                  }}
                  isLoading={savingTransfer}
                  icon={QrCode}
                  disabled={!tarjetaCodigo.trim()}
                >
                  Guardar configuración
                </Button>
              )}
              {auth.modo !== "gerente" && (
                <p className="text-xs text-surface-500 flex items-center gap-1">
                  <Lock size={12} /> Solo el gerente puede modificar estos valores
                </p>
              )}
            </div>
            <div className="flex flex-col items-center gap-3">
              {qrPreviewUrl ? (
                <div className="flex flex-col items-center gap-2 p-3 rounded-xl bg-white">
                  <img src={qrPreviewUrl} alt="QR de tarjeta" className="w-[140px] h-[140px] object-contain rounded" />
                  {auth.modo === "gerente" && (
                    <Button variant="ghost" size="sm" leftIcon={Trash2} onClick={handleDeleteQr} className="text-danger-500 hover:text-danger-400">
                      Eliminar
                    </Button>
                  )}
                </div>
              ) : (
                <div className="flex flex-col items-center gap-2 p-4 rounded-xl bg-surface-800/50 border border-surface-700">
                  <Image size={48} className="text-surface-600" />
                  <p className="text-xs text-surface-500 text-center">No hay imagen QR cargada</p>
                </div>
              )}
              {auth.modo === "gerente" && (
                <Button variant="outline" size="sm" leftIcon={Upload} onClick={handleUploadQr}>
                  {qrPreviewUrl ? "Cambiar imagen QR" : "Subir imagen QR"}
                </Button>
              )}
            </div>
          </div>
        </div>
      </SectionCard>

      <Modal
        isOpen={showPinModal}
        onClose={() => { setShowPinModal(false); setPinInput(""); }}
        title="Confirmar con contraseña de gerente"
        size="sm"
      >
        <div className="space-y-4">
          <Input
            type="password"
            value={pinInput}
            onChange={(e) => setPinInput(e.target.value)}
            placeholder="Ingresa tu PIN de gerente"
            autoFocus
          />
          <div className="flex justify-end gap-3">
            <Button variant="secondary" onClick={() => { setShowPinModal(false); setPinInput(""); }}>
              Cancelar
            </Button>
            <Button onClick={handlePinConfirm} disabled={!pinInput}>
              Confirmar
            </Button>
          </div>
        </div>
      </Modal>

      <SectionCard title="Importar Productos" icon={FileSpreadsheet}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            Importa productos desde un archivo CSV o Excel. Las columnas deben incluir:
          </p>
          <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-3 text-xs text-surface-400 space-y-1">
            <p><span className="text-primary-400 font-medium">nombre</span> — Nombre del producto <span className="text-danger-500">*</span></p>
            <p><span className="text-primary-400 font-medium">precio_unitario</span> — Precio de costo <span className="text-danger-500">*</span></p>
            <p><span className="text-primary-400 font-medium">precio_venta</span> — Precio de venta <span className="text-warning-500">(requerido para Tienda)</span></p>
            <p><span className="text-surface-300 font-medium">categoria</span> — Categoría (opcional)</p>
            <p><span className="text-surface-300 font-medium">unidad_medida</span> — Unidad (opcional, default "Unidades")</p>
            <p><span className="text-surface-300 font-medium">cantidad</span> — Stock inicial (opcional, default 0)</p>
            <p><span className="text-surface-300 font-medium">stock_minimo</span> — Stock mínimo (opcional, default 0)</p>
          </div>

          <div className="flex gap-3 items-end">
            <div className="flex-1">
              <label className="block text-xs font-medium text-surface-300 mb-1">Destino</label>
              <div className="flex gap-4">
                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="radio"
                    name="importDestino"
                    value="general"
                    checked={importDestino === "general"}
                    onChange={() => setImportDestino("general")}
                    className="accent-primary-500"
                  />
                  <span className="text-sm text-surface-200">Inventario General</span>
                </label>
                <label className="flex items-center gap-2 cursor-pointer">
                  <input
                    type="radio"
                    name="importDestino"
                    value="tienda"
                    checked={importDestino === "tienda"}
                    onChange={() => setImportDestino("tienda")}
                    className="accent-primary-500"
                  />
                  <span className="text-sm text-surface-200">Inventario Tienda</span>
                </label>
              </div>
            </div>
            <Button
              variant="outline"
              icon={Upload}
              onClick={handleSeleccionarArchivo}
              disabled={importando}
            >
              Seleccionar Archivo
            </Button>
          </div>

          {archivo && (
            <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-3 text-sm text-surface-300 flex items-center justify-between">
              <div className="flex items-center gap-2 min-w-0">
                <FileSpreadsheet size={16} className="text-primary-500 shrink-0" />
                <span className="truncate">{archivo}</span>
              </div>
              <Button
                size="sm"
                onClick={handleImportar}
                isLoading={importando}
                disabled={importando}
              >
                {importando ? "Importando..." : "Importar"}
              </Button>
            </div>
          )}

          {resultado && (
            <div className={`rounded-xl p-3 text-sm border ${
              resultado.imported > 0 && resultado.errors.length === 0
                ? "bg-success-500/10 border-success-500/20 text-success-400"
                : resultado.imported > 0
                ? "bg-warning-500/10 border-warning-500/20 text-warning-400"
                : "bg-danger-500/10 border-danger-500/20 text-danger-400"
            }`}>
              <div className="flex items-center gap-2 mb-1">
                {resultado.errors.length === 0
                  ? <CheckCircle2 size={16} className="shrink-0" />
                  : <AlertCircle size={16} className="shrink-0" />
                }
                <span className="font-medium">
                  {resultado.imported} producto{resultado.imported !== 1 ? "s" : ""} importado{resultado.imported !== 1 ? "s" : ""}
                  {resultado.errors.length > 0 && `, ${resultado.errors.length} error${resultado.errors.length !== 1 ? "es" : ""}`}
                </span>
              </div>
              {resultado.errors.length > 0 && (
                <div className="max-h-32 overflow-y-auto space-y-0.5 mt-1">
                  {resultado.errors.map((err, idx) => (
                    <p key={idx} className="text-xs text-danger-400/80">⚠ {err}</p>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </SectionCard>

      <Modal
        isOpen={confirmarLimpieza}
        onClose={() => setConfirmarLimpieza(false)}
        title="Limpiar historial en la nube"
        description="Esta acción no se puede deshacer."
        closeOnOverlayClick={false}
        size="sm"
      >
        <div className="space-y-4">
          <p className="text-sm text-surface-300">
            Se borrarán <strong>en la nube (Supabase) y en la app</strong>: ventas,
            movimientos, mermas y cierres de día. Los productos y los inventarios
            de tienda y almacén <strong>se conservan</strong>.
          </p>
          <p className="text-sm text-surface-400">
            La app dejará de subir el historial eliminado, aliviando la base de datos
            en la nube.
          </p>
          <div className="flex justify-end gap-3">
            <Button variant="outline" onClick={() => setConfirmarLimpieza(false)}>
              Cancelar
            </Button>
            <Button
              variant="danger"
              icon={Trash2}
              onClick={handleLimpiarHistorial}
              isLoading={limpiandoHistorial}
              disabled={limpiandoHistorial}
            >
              Sí, limpiar historial
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
