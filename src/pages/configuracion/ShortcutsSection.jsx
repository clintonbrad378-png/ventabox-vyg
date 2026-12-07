import { Keyboard } from "lucide-react";
import { useLang } from "../../i18n";
import { SectionCard } from "../../components/ui";

export default function ShortcutsSection() {
  const { t } = useLang();

  return (
    <SectionCard title={t("Atajos de Teclado")} icon={Keyboard}>
      <div className="text-xs text-surface-500 space-y-1">
        <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F5</kbd> — {t("Recargar datos en página actual")}</p>
        <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">Ctrl+F</kbd> — {t("Enfocar campo de búsqueda")}</p>
        <p><kbd className="px-1 py-0.5 rounded bg-surface-700 text-surface-300 font-mono">F11</kbd> — {t("Pantalla completa")}</p>
      </div>
    </SectionCard>
  );
}
