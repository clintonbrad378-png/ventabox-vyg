import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Lock } from "lucide-react";
import { useLang } from "../../../i18n";
import { Button, Input, SectionCard } from "../../../components/ui";

// Pantalla de PIN del dueño. El PIN se pide solo al entrar a la sección
// «Vuelve y gana» y lo verifica Rust con `vyg_iniciar_sesion_dueno`.
export default function VygPinGate({ usuario, onSesionIniciada }) {
  const { t } = useLang();
  const [pin, setPin] = useState("");
  const [errorMsg, setErrorMsg] = useState("");
  const [entrando, setEntrando] = useState(false);

  const sinPin = errorMsg.toLowerCase().includes("no tiene pin");

  async function entrar() {
    if (!pin.trim() || entrando || !usuario?.id) return;
    setEntrando(true);
    setErrorMsg("");
    try {
      const sesion = await invoke("vyg_iniciar_sesion_dueno", {
        usuarioId: usuario.id,
        pin,
      });
      setPin("");
      onSesionIniciada(sesion);
    } catch (e) {
      setErrorMsg(String(e?.message || e));
      setPin("");
    } finally {
      setEntrando(false);
    }
  }

  return (
    <div className="max-w-md w-full mx-auto">
      <SectionCard title={t("Acceso del dueño")} icon={Lock}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Ingresa tu PIN de gerente para acceder al panel del dueño.")}
          </p>

          <div className="flex items-center gap-3 rounded-xl border border-surface-700 bg-surface-800/50 px-4 py-3">
            <span className="w-9 h-9 rounded-full bg-primary-500/15 text-primary-400 flex items-center justify-center font-bold text-lg flex-shrink-0">
              {(usuario?.nombre || "?").trim().charAt(0).toUpperCase()}
            </span>
            <div className="min-w-0">
              <p className="text-sm font-semibold text-surface-100 truncate">{usuario?.nombre}</p>
              <p className="text-xs text-surface-500">{t("Gerente")}</p>
            </div>
          </div>

          <Input
            type="password"
            label={t("PIN")}
            value={pin}
            autoFocus
            onChange={(e) => { setPin(e.target.value); setErrorMsg(""); }}
            onKeyDown={(e) => {
              if (e.key === "Enter" && pin.trim() && !entrando) entrar();
            }}
            placeholder={t("PIN...")}
            className="text-center text-lg"
            error={errorMsg || undefined}
          />

          {sinPin ? (
            <div className="rounded-xl border border-warning-500/30 bg-warning-500/10 px-3 py-2 text-xs text-warning-400">
              {t("Si no tienes PIN, créalo en Ajustes → Usuarios.")}
            </div>
          ) : (
            <p className="text-xs text-surface-500">
              {t("Si no tienes PIN, créalo en Ajustes → Usuarios.")}
            </p>
          )}

          <Button
            className="w-full justify-center"
            onClick={entrar}
            disabled={!pin.trim() || entrando}
            isLoading={entrando}
          >
            {t("Ingresar")}
          </Button>
        </div>
      </SectionCard>
    </div>
  );
}
