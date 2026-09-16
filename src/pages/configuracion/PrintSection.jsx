import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Printer, Lock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Select, SectionCard } from "../../components/ui";
import { applyDocumentPage, setTicketWidth } from "../../utils/print";

export default function PrintSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [width, setWidth] = useState(80);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    invoke("get_print_width").then(w => setWidth(w)).catch(() => setWidth(80));
  }, []);

  async function guardar() {
    setSaving(true);
    try {
      await invoke("set_print_width", { width });
      // El ancho solo afecta a los tickets (Ventas / factura individual).
      // Los inventarios y reportes siempre salen en hoja grande (A4).
      setTicketWidth(width);
      applyDocumentPage();
      success(t("Ancho de papel guardado (solo tickets de venta)"));
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <SectionCard title={t("Impresión de Tickets")} icon={Printer}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Configura el ancho del papel para la impresora térmica de tickets (solo comprobantes de venta). Los inventarios, reportes e historial se imprimen en hoja grande (A4).")}
        </p>
        <div className="flex items-end gap-3">
          <Select
            label={t("Ancho del papel")}
            value={String(width)}
            onChange={(e) => setWidth(Number(e.target.value))}
            options={[
              { value: "80", label: "80mm — " + t("(estándar)") },
              { value: "58", label: "58mm — " + t("(portátil)") },
            ]}
            className="flex-1"
            disabled={auth.modo !== "gerente"}
          />
          {auth.modo === "gerente" && (
            <Button onClick={guardar} isLoading={saving} disabled={saving}>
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