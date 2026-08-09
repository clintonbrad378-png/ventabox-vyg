import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, Upload } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { Button, SectionCard } from "../../components/ui";

export default function BackupSection({ onRestored }) {
  const { success, error } = useToast();
  const [backingUp, setBackingUp] = useState(false);
  const [restoring, setRestoring] = useState(false);

  return (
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
                onRestored?.();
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
  );
}