import { useState } from "react";
import {
  ShoppingCart,
  HandCoins,
  Banknote,
  Package,
  Settings,
} from "lucide-react";
import { Badge } from "./components/ui";
import { useLang } from "./i18n";
import Ventas from "./pages/Ventas";
import Credito from "./pages/Credito";
import Inventario from "./pages/Inventario";
import MiCaja from "./pages/MiCaja";
import Ajustes from "./pages/Ajustes";

// Pestañas de la mini app. Todas tienen pantalla real.
const PESTANAS = [
  { id: "ventas", icono: ShoppingCart, titulo: "Ventas" },
  { id: "credito", icono: HandCoins, titulo: "Crédito" },
  { id: "caja", icono: Banknote, titulo: "Mi Caja" },
  { id: "inventario", icono: Package, titulo: "Inventario" },
  { id: "ajustes", icono: Settings, titulo: "Ajustes" },
];

const PAGINAS = {
  ventas: Ventas,
  credito: Credito,
  caja: MiCaja,
  inventario: Inventario,
  ajustes: Ajustes,
};

export default function App() {
  const { t } = useLang();
  const [activa, setActiva] = useState(PESTANAS[0].id);
  const Pagina = PAGINAS[activa];

  return (
    <div className="flex flex-col h-screen bg-surface-950 text-surface-50">
      {/* Header compacto de la mini app. El padding superior suma el área
          segura (notch) sin perder la separación visual del borde. */}
      <header className="shrink-0 flex items-center justify-between gap-2 px-4 pb-3 pt-[calc(env(safe-area-inset-top)+0.75rem)] border-b border-surface-800">
        <h1 className="text-base font-bold tracking-tight">{t("VentaBox Gerente")}</h1>
        <Badge variant="primary" size="sm">{t("Fase 1B")}</Badge>
      </header>

      {/* Contenido de la pestaña activa. */}
      <main className="flex-1 min-h-0 overflow-y-auto">
        {Pagina ? <Pagina /> : null}
      </main>

      {/* Barra inferior de 5 pestañas. pb-safe respeta la barra de gestos. */}
      <nav className="shrink-0 pb-safe border-t border-surface-800 bg-surface-900">
        <div className="grid grid-cols-5">
          {PESTANAS.map((p) => {
            const Icono = p.icono;
            const seleccionada = p.id === activa;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => setActiva(p.id)}
                aria-current={seleccionada ? "page" : undefined}
                className={`flex flex-col items-center justify-center gap-1 py-2 text-[11px] font-medium transition-colors ${
                  seleccionada ? "text-primary-400" : "text-surface-500 active:text-surface-300"
                }`}
              >
                <Icono size={22} strokeWidth={seleccionada ? 2.2 : 1.8} />
                <span className="truncate max-w-full px-1">{t(p.titulo)}</span>
              </button>
            );
          })}
        </div>
      </nav>
    </div>
  );
}
