import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Shield, Lock, Unlock, Eye, EyeOff, KeyRound } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Input, SectionCard } from "../../components/ui";

export default function PasswordSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [passwordEnabled, setLocalEnabled] = useState(auth.passwordEnabled);
  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [showPassword, setShowPassword] = useState(false);
  const [saving, setSaving] = useState(false);

  async function handleTogglePassword() {
    const nuevoEstado = !passwordEnabled;
    if (nuevoEstado && !auth.tienePassword) {
      error(t("Primero establece una contraseña (Sección 'Seguridad')"));
      return;
    }
    setSaving(true);
    try {
      await invoke("set_password_enabled", { enabled: nuevoEstado });
      setLocalEnabled(nuevoEstado);
      auth.setPasswordEnabled(nuevoEstado);
      success(nuevoEstado ? t("Protección por contraseña activada") : t("Protección por contraseña desactivada"));
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleSetPassword() {
    if (!newPassword) {
      error(t("La contraseña no puede estar vacía"));
      return;
    }
    if (newPassword.length < 4) {
      error(t("La contraseña debe tener al menos 4 caracteres"));
      return;
    }
    if (newPassword !== confirmPassword) {
      error(t("Las contraseñas no coinciden"));
      return;
    }

    if (auth.tienePassword && !currentPassword) {
      error(t("Ingresa tu contraseña actual para poder cambiarla"));
      return;
    }

    if (auth.tienePassword && currentPassword) {
      const ok = await invoke("verify_password", { password: currentPassword });
      if (!ok) {
        error(t("La contraseña actual no es correcta"));
        return;
      }
    }

    setSaving(true);
    try {
      await invoke("set_password", { password: newPassword });
      auth.setTienePassword(true);
      success(t("Contraseña guardada correctamente"));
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
    <SectionCard title={t("Protección por Contraseña")} icon={Shield}>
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
                {passwordEnabled ? t("Protección activada") : t("Protección desactivada")}
              </p>
              <p className="text-xs text-surface-500">
                {passwordEnabled
                  ? t("Los dependientes necesitarán contraseña para acceder a secciones restringidas")
                  : t("Todos los usuarios pueden acceder a todas las secciones")}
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
            {passwordEnabled ? t("Desactivar") : t("Activar")}
          </Button>
        </div>

        <div className="border-t border-surface-700 pt-4">
          <h4 className="text-sm font-medium text-surface-200 mb-4 flex items-center gap-2">
            <KeyRound size={16} className="text-primary-500" />
            {auth.tienePassword ? t("Cambiar contraseña") : t("Establecer contraseña")}
          </h4>
          <div className="space-y-4 max-w-sm">
            {auth.tienePassword && (
              <Input
                label={t("Contraseña actual")}
                type={showPassword ? "text" : "password"}
                value={currentPassword}
                onChange={(e) => setCurrentPassword(e.target.value)}
                placeholder={t("Ingresa tu contraseña actual")}
              />
            )}
            <Input
              label={t("Nueva contraseña")}
              type={showPassword ? "text" : "password"}
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              placeholder={t("Mínimo 4 caracteres")}
            />
            <Input
              label={t("Confirmar contraseña")}
              type={showPassword ? "text" : "password"}
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.target.value)}
              placeholder={t("Repite la contraseña")}
            />
            <div className="flex items-center gap-3">
              <Button
                variant="ghost"
                size="sm"
                icon={showPassword ? EyeOff : Eye}
                onClick={() => setShowPassword(!showPassword)}
                className="text-surface-500"
              >
                {showPassword ? t("Ocultar") : t("Mostrar")}
              </Button>
              <Button
                onClick={handleSetPassword}
                disabled={!newPassword || !confirmPassword || saving}
                isLoading={saving}
                size="sm"
              >
                {auth.tienePassword ? t("Cambiar contraseña") : t("Guardar contraseña")}
              </Button>
            </div>
          </div>
        </div>
      </div>
    </SectionCard>
  );
}
