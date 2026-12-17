import { useState } from "react";
import { Settings, Store, Users, Printer, Wifi, Save, Shield, SlidersHorizontal, Palette } from "lucide-react";
import { useLang } from "../i18n";
import { PageHeader, CollapsibleSection } from "../components/ui";
import ThemeSection from "./configuracion/ThemeSection";
import ShortcutsSection from "./configuracion/ShortcutsSection";
import BackupSection from "./configuracion/BackupSection";
import SyncSection from "./configuracion/SyncSection";
import UsuariosSection from "./configuracion/UsuariosSection";
import BankSection from "./configuracion/BankSection";
import PagosMonedaSection from "./configuracion/PagosMonedaSection";
import ImportSection from "./configuracion/ImportSection";
import NegocioSection from "./configuracion/NegocioSection";
import PrintSection from "./configuracion/PrintSection";
import LicenseSection from "./configuracion/LicenseSection";
import PonderacionSection from "./configuracion/PonderacionSection";
import WifiSection from "./configuracion/WifiSection";

export default function Configuracion() {
  const { t } = useLang();
  const [syncRefreshKey, setSyncRefreshKey] = useState(0);

  return (
    <div className="space-y-4 max-w-3xl">
      <PageHeader
        icon={Settings}
        title={t("Ajustes")}
        subtitle={t("Cambia solo lo que necesites. Lo más importante está arriba.")}
      />

      <CollapsibleSection title={t("Apariencia")} icon={Palette} defaultOpen={true}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Colores y tema de la interfaz.")}
          </p>
          <ThemeSection />
        </div>
      </CollapsibleSection>

      <CollapsibleSection title={t("Mi negocio")} icon={Store} defaultOpen={true}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">{t("Datos básicos y opciones de impresión.")}</p>
          <NegocioSection />
          <PrintSection />
        </div>
      </CollapsibleSection>

      <CollapsibleSection title={t("Personas y acceso")} icon={Users} defaultOpen={false}>
        <UsuariosSection />
      </CollapsibleSection>

      <CollapsibleSection title={t("Caja y cobro")} icon={SlidersHorizontal} defaultOpen={false}>
        <div className="space-y-4">
          <BankSection />
          <PagosMonedaSection />
          <PonderacionSection />
        </div>
      </CollapsibleSection>

      <CollapsibleSection title={t("WiFi y conexión")} icon={Wifi} defaultOpen={false}>
        <div className="space-y-4">
          <WifiSection />
          <SyncSection refreshKey={syncRefreshKey} />
        </div>
      </CollapsibleSection>

      <CollapsibleSection title={t("Copias y respaldo")} icon={Save} defaultOpen={false}>
        <div className="space-y-4">
          <BackupSection onRestored={() => setSyncRefreshKey(k => k + 1)} />
          <ImportSection />
        </div>
      </CollapsibleSection>

      <CollapsibleSection title={t("Avanzado")} icon={Shield} defaultOpen={false}>
        <div className="space-y-4">
          <ShortcutsSection />
          <LicenseSection />
        </div>
      </CollapsibleSection>
    </div>
  );
}