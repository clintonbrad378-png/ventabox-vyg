import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Store, Lock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Input, SectionCard } from "../../components/ui";

export default function NegocioSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [nombre, setNombre] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    invoke("get_business_name").then(v => setNombre(v)).catch(() => {});
  }, []);

  async function guardar() {
    if (!nombre.trim()) {
      error(t("El nombre del negocio no puede estar vacío"));
      return;
    }
    setSaving(true);
    try {
      await invoke("set_business_name", { name: nombre.trim() });
      success(t("Nombre del negocio guardado"));
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <SectionCard title={t("Nombre del Negocio")} icon={Store}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Este nombre aparece en las facturas y comprobantes de venta.")}
        </p>
        <div className="flex gap-2 items-end">
          <Input
            label={t("Nombre")}
            value={nombre}
            onChange={(e) => setNombre(e.target.value)}
            placeholder="VentaBox Inventario"
            maxLength={60}
            disabled={auth.modo !== "gerente"}
            className="flex-1"
          />
          {auth.modo === "gerente" && (
            <Button onClick={guardar} isLoading={saving} disabled={!nombre.trim()}>
              {t("Guardar")}
            </Button>
          )}
        </div>
        {auth.modo !== "gerente" && (
          <p className="text-xs text-surface-500 flex items-center gap-1">
            <Lock size={12} /> {t("Solo el gerente puede modificar este valor")}
          </p>
        )}
      </div>
    </SectionCard>
  );
}
