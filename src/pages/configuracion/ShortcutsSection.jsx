import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Keyboard } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, Select, SectionCard } from "../../components/ui";

export default function ShortcutsSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [enterAction, setEnterAction] = useState("cobrar");
  const [savingEnter, setSavingEnter] = useState(false);

  useEffect(() => {
    invoke("get_enter_key_action")
      .then(c => setEnterAction(c.action))
      .catch(() => {});
  }, []);

  async function handleSaveEnterAction() {
    setSavingEnter(true);
    try {
      await invoke("set_enter_key_action", { action: enterAction });
      success(t("Atajo de teclado guardado"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingEnter(false);
    }
  }

  return (
    <SectionCard title={t("Atajos de Teclado")} icon={Keyboard}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Configura el comportamiento de la tecla")} <kbd className="px-1.5 py-0.5 rounded bg-surface-700 text-surface-200 text-xs font-mono">Enter</kbd> {t("en la sección de Ventas cuando hay productos en el carrito.")}
        </p>
        <div className="flex items-end gap-3">
          <Select
            label={t("Acción al presionar Enter en Ventas")}
            value={enterAction}
            onChange={(e) => setEnterAction(e.target.value)}
            options={[
              { value: "cobrar", label: t("Cobrar") },
              { value: "imprimir_factura", label: t("Cobrar e Imprimir Factura") },
            ]}
            className="flex-1"
          />
          <Button
            onClick={handleSaveEnterAction}
            isLoading={savingEnter}
            disabled={savingEnter}
          >
            {t("Guardar")}
          </Button>
        </div>
        <div className="text-xs text-surface-500 space-y-1 mt-3">
          <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F5</kbd> — {t("Recargar datos en página actual")}</p>
          <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">Ctrl+F</kbd> — {t("Enfocar campo de búsqueda")}</p>
          <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F11</kbd> — {t("Pantalla completa")}</p>
        </div>
      </div>
    </SectionCard>
  );
}