import { useState } from "react";
import { Settings } from "lucide-react";
import { useLang } from "../i18n";
import PasswordSection from "./configuracion/PasswordSection";
import ShortcutsSection from "./configuracion/ShortcutsSection";
import BackupSection from "./configuracion/BackupSection";
import SyncSection from "./configuracion/SyncSection";
import AccessModeSection from "./configuracion/AccessModeSection";
import BankSection from "./configuracion/BankSection";
import ImportSection from "./configuracion/ImportSection";
import NegocioSection from "./configuracion/NegocioSection";
import PrintSection from "./configuracion/PrintSection";
import LicenseSection from "./configuracion/LicenseSection";

export default function Configuracion() {
  const { t } = useLang();
  const [syncRefreshKey, setSyncRefreshKey] = useState(0);

  return (
    <div className="space-y-6 max-w-2xl">
      <div>
        <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
          <Settings size={22} strokeWidth={1.5} className="text-primary-500" />
          {t("Configuración")}
        </h2>
        <p className="text-surface-500 text-sm mt-1">{t("Gestiona la seguridad y preferencias del sistema")}</p>
      </div>

      <PasswordSection />
      <LicenseSection />
      <NegocioSection />
      <PrintSection />
      <ShortcutsSection />
      <BackupSection onRestored={() => setSyncRefreshKey(k => k + 1)} />
      <SyncSection refreshKey={syncRefreshKey} />
      <AccessModeSection />
      <BankSection />
      <ImportSection />
    </div>
  );
}