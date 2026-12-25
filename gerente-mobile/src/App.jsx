import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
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
import ActivacionLicencia from "./pages/ActivacionLicencia";
import { registrarErrorApp } from "./utils/errorLog";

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

const STORAGE_KEY_PESTANA = "ventabox_pestana";

function pestanaInicial() {
  try {
    const guardada = localStorage.getItem(STORAGE_KEY_PESTANA);
    if (guardada && Object.prototype.hasOwnProperty.call(PAGINAS, guardada)) {
      return guardada;
    }
  } catch {
    // Sin localStorage (o bloqueado): se arranca en la primera pestaña.
  }
  return PESTANAS[0].id;
}

export default function App() {
  const { t, tr } = useLang();
  const [activa, setActiva] = useState(pestanaInicial);
  // Pestañas ya visitadas: se mantienen montadas (ocultas) para no perder su
  // estado, p. ej. el carrito de Ventas al cambiar a otra pestaña.
  const [montadas, setMontadas] = useState(() => [pestanaInicial()]);
  // null = comprobando; false = sin licencia válida; true = puede entrar.
  const [licenciaValida, setLicenciaValida] = useState(null);
  const [errorLicencia, setErrorLicencia] = useState(null);
  // Indica si ya hubo una validación positiva: si luego vence la licencia, se
  // muestra la activación como overlay sin desmontar las páginas.
  const [algunaVezValida, setAlgunaVezValida] = useState(false);

  // Se comprueba al arrancar y cada hora (igual que la app grande): sin
  // licencia válida no se muestran las pestañas.
  const verificarLicencia = useCallback(async () => {
    try {
      const estado = await invoke("obtener_estado_licencia");
      setLicenciaValida(!!estado?.activa);
      setErrorLicencia(estado?.activa ? null : estado?.error ? tr(estado.error) : null);
    } catch (e) {
      // Un fallo del comando no bloquea la app en silencio: se muestra el
      // error en la pantalla de activación, que ofrece reintentar.
      registrarErrorApp("licencia", String(e));
      setLicenciaValida(false);
      setErrorLicencia(t("Error al verificar licencia: {err}", { err: String(e) }));
    }
  }, [t, tr]);

  useEffect(() => {
    verificarLicencia();
    const intervalo = setInterval(verificarLicencia, 60 * 60 * 1000);
    return () => clearInterval(intervalo);
  }, [verificarLicencia]);

  useEffect(() => {
    if (licenciaValida) setAlgunaVezValida(true);
  }, [licenciaValida]);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY_PESTANA, activa);
    } catch {
      // Sin almacenamiento disponible: la pestaña activa solo vive en memoria.
    }
  }, [activa]);

  const cambiarPestana = useCallback((id) => {
    if (!Object.prototype.hasOwnProperty.call(PAGINAS, id)) return;
    setActiva(id);
    setMontadas((prev) => (prev.includes(id) ? prev : [...prev, id]));
  }, []);

  if (licenciaValida === null) {
    return (
      <div className="flex h-screen items-center justify-center bg-surface-950">
        <div className="h-8 w-8 animate-spin rounded-full border-b-2 border-primary-500" />
      </div>
    );
  }

  if (!licenciaValida && !algunaVezValida) {
    return <ActivacionLicencia onActivada={verificarLicencia} errorInicial={errorLicencia} />;
  }

  const mostrarOverlayLicencia = !licenciaValida;

  return (
    <div className="flex flex-col h-screen bg-surface-950 text-surface-50">
      {/* Header compacto de la mini app. El padding superior suma el área
          segura (notch) sin perder la separación visual del borde. */}
      <header className="shrink-0 flex items-center justify-between gap-2 px-4 pb-3 pt-[calc(env(safe-area-inset-top)+0.75rem)] border-b border-surface-800">
        <h1 className="text-base font-bold tracking-tight">{t("VentaBox Gerente")}</h1>
        <Badge variant="primary" size="sm">{t("Fase 1B")}</Badge>
      </header>

      {/* Contenido de las pestañas ya visitadas; las inactivas quedan ocultas
          con display:none para conservar su estado. */}
      <main className="flex-1 min-h-0 overflow-y-auto">
        {montadas.map((id) => {
          const Pagina = PAGINAS[id];
          if (!Pagina) return null;
          const esActiva = id === activa;
          return (
            <div
              key={id}
              hidden={!esActiva}
              style={esActiva ? undefined : { display: "none" }}
            >
              <Pagina />
            </div>
          );
        })}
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
                onClick={() => cambiarPestana(p.id)}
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

      {mostrarOverlayLicencia && (
        <div
          role="dialog"
          aria-modal="true"
          className="fixed inset-0 z-50 overflow-y-auto bg-surface-950"
        >
          <ActivacionLicencia onActivada={verificarLicencia} errorInicial={errorLicencia} />
        </div>
      )}
    </div>
  );
}
