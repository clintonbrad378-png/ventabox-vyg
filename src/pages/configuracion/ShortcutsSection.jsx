import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Keyboard } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { Button, Select, SectionCard } from "../../components/ui";

export default function ShortcutsSection() {
  const { success, error } = useToast();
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
      success("Atajo de teclado guardado");
    } catch (e) {
      error(String(e));
    } finally {
      setSavingEnter(false);
    }
  }

  return (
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
  );
}