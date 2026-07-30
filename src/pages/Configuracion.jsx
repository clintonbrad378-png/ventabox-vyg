import { useState, useEffect } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Settings, Shield, Lock, Unlock, Eye, EyeOff, KeyRound, Download, Upload, Keyboard, FileSpreadsheet, AlertCircle, CheckCircle2, Smartphone, Image, Trash2, QrCode } from "lucide-react";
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

  useEffect(() => {
    invoke("get_tarjeta_codigo").then(v => { if (v) setTarjetaCodigo(v); }).catch(() => {});
    invoke("get_transferencia_limite").then(v => setTransferenciaLimite(v)).catch(() => {});
    invoke("get_qr_image").then(path => {
      if (path) {
        setQrImagePath(path);
        setQrPreviewUrl(convertFileSrc(path));
      }
    }).catch(() => {});
  }, []);

  useEffect(() => {
    invoke("get_enter_key_action")
      .then(c => setEnterAction(c.action))
      .catch(() => {});
  }, []);

  async function handleTogglePassword() {
    const nuevoEstado = !passwordEnabled;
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

  async function handlePinConfirm() {
    if (!pinInput) return;
    try {
      const ok = await invoke("verify_password", { password: pinInput });
      if (!ok) {
        error("PIN incorrecto");
        setPinInput("");
        return;
      }
      await invoke("set_tarjeta_codigo", { codigo: tarjetaCodigo.trim() });
      await invoke("set_transferencia_limite", { limite: transferenciaLimite });
      success("Configuración de transferencia guardada");
      setShowPinModal(false);
      setPinInput("");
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
                  onClick={() => setShowPinModal(true)}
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
        title="Confirmar con PIN de gerente"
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
    </div>
  );
}
