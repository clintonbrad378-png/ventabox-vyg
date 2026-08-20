import { useAuth } from "../../context/AuthContext";
import { Badge, SectionCard } from "../../components/ui";
import { Shield } from "lucide-react";
import { useLang } from "../../i18n";

export default function AccessModeSection() {
  const auth = useAuth();
  const { t } = useLang();

  return (
    <SectionCard title={t("Modo de Acceso")} icon={Shield}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Modo actual:")} <Badge variant={auth.modo === "gerente" ? "primary" : "secondary"}>
            {auth.modo === "gerente" ? t("Gerente") : t("Dependiente")}
          </Badge>
        </p>
        <p className="text-xs text-surface-500">
          {auth.modo === "gerente"
            ? t("Tienes acceso completo a todas las secciones del sistema.")
            : t("Puedes acceder a Ventas, Entrantes y Mermas. El resto requiere el PIN del gerente.")}
        </p>
      </div>
    </SectionCard>
  );
}