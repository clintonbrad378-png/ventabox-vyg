import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, Upload } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard } from "../../components/ui";

export default function BackupSection({ onRestored }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [backingUp, setBackingUp] = useState(false);
  const [restoring, setRestoring] = useState(false);

  return (
    <SectionCard title={t("Respaldo de Base de Datos")} icon={Download}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Exporta una copia de seguridad de todos tus datos o restaura desde un archivo previo.")}
        </p>
        <div className="flex flex-wrap gap-3">
          <Button
            icon={Download}
            variant="primary"
            onClick={async () => {
              setBackingUp(true);
              try {
                const path = await invoke("crear_respaldo");
                success(t("Respaldo creado: {ruta}", { ruta: path }));
              } catch (e) {
                error(String(e));
              } finally {
                setBackingUp(false);
              }
            }}
            isLoading={backingUp}
          >
            {t("Crear Respaldo")}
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
            {t("Restaurar Respaldo")}
          </Button>
        </div>
        <p className="text-xs text-surface-500">
          {t("La restauración reemplazará todos los datos actuales con los del archivo seleccionado.")}
        </p>
      </div>
    </SectionCard>
  );
}