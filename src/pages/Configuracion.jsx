import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Settings, Shield, Lock, Unlock, Eye, EyeOff, KeyRound, Download, Upload } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../context/AuthContext";
import { Button, Input, SectionCard, Badge } from "../components/ui";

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
    </div>
  );
}
