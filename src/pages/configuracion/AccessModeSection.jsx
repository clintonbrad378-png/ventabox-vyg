import { useAuth } from "../../context/AuthContext";
import { Badge, SectionCard } from "../../components/ui";
import { Shield } from "lucide-react";

export default function AccessModeSection() {
  const auth = useAuth();

  return (
    <SectionCard title="Modo de Acceso" icon={Shield}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          Modo actual: <Badge variant={auth.modo === "gerente" ? "primary" : "secondary"}>
            {auth.modo === "gerente" ? "Gerente" : "Dependiente"}
          </Badge>
        </p>
        <p className="text-xs text-surface-500">
          {auth.modo === "gerente"
            ? "Tienes acceso completo a todas las secciones del sistema."
            : "Solo puedes acceder a la sección de Ventas."}
        </p>
      </div>
    </SectionCard>
  );
}