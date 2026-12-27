import { useEffect, useState } from "react";
import { NavLink, useNavigate, useLocation } from "react-router-dom";
import {
  LayoutDashboard, Package, Store, ShoppingCart, History, BarChart3, FileText, PackagePlus, Printer,
  Warehouse, Settings, ShoppingBag, ShieldCheck, Archive, Cloud, CloudOff, RefreshCw,
  DollarSign, Building2, ChevronDown, CreditCard, CalendarDays, LogOut,
  Users, Truck, Wallet, X, Eye, EyeOff, PanelLeftClose, Wrench, Gift,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useAuth } from "../context/AuthContext";
import { useLang } from "../i18n";
import { useVygConfig } from "../features/vuelve-y-gana/VygConfigContext";
import LanguageSwitcher from "./LanguageSwitcher";
import { Button, Badge } from "./ui";

// Menú agrupado por tareas. `simple: true` = visible en modo fácil.
const gruposMenu = [
  {
    key: "inicio",
    label: "Inicio",
    icon: LayoutDashboard,
    links: [
      { to: "/", label: "Inicio", icon: LayoutDashboard, seccion: "dashboard", simple: true },
      { to: "/ventas", label: "Ventas", icon: ShoppingCart, seccion: "ventas", simple: true },
      { to: "/mi-caja", label: "Mi Caja", icon: Wallet, seccion: "mi-caja", simple: true },
      { to: "/vuelve-y-gana", label: "Vuelve y gana", icon: Gift, seccion: "vuelve-y-gana", simple: true },
    ],
  },
  {
    key: "productos",
    label: "Inventario",
    icon: Package,
    links: [
      { to: "/inventario-tienda", label: "Inventario Tienda", icon: Store, seccion: "inventario-tienda", simple: true },
      { to: "/inventario-general", label: "Inventario General", icon: Package, seccion: "inventario-general" },
      { to: "/almacenes", label: "Almacenes", icon: Warehouse, seccion: "almacenes" },
      { to: "/entrantes", label: "Entrantes", icon: PackagePlus, seccion: "entrantes" },
      { to: "/merma", label: "Mermas", icon: Archive, seccion: "merma" },
    ],
  },
  {
    key: "dinero",
    label: "Dinero",
    icon: DollarSign,
    links: [
      { to: "/ventas-credito", label: "Fiados", icon: CreditCard, seccion: "ventas-credito" },
      { to: "/gastos", label: "Gastos", icon: DollarSign, seccion: "gastos" },
      { to: "/historial", label: "Historial Ventas", icon: BarChart3, seccion: "historial" },
      { to: "/reportes", label: "Reportes", icon: FileText, seccion: "reportes" },
      { to: "/movimientos", label: "Movimientos", icon: History, seccion: "movimientos" },
      { to: "/almanaque", label: "Almanaque", icon: CalendarDays, seccion: "almanaque" },
    ],
  },
  {
    key: "cadena",
    label: "Cadena",
    icon: Building2,
    links: [
      { to: "/cadena", label: "Mi Cadena", icon: Building2, seccion: "cadena" },
      { to: "/negocios", label: "Negocios", icon: Store, seccion: "negocios" },
    ],
  },
  {
    key: "ajustes",
    label: "Ajustes",
    icon: Settings,
    links: [
      { to: "/empleados", label: "Empleados", icon: Users, seccion: "empleados" },
      { to: "/distribuidores", label: "Distribuidores", icon: Truck, seccion: "distribuidores" },
      { to: "/medios-basicos", label: "Medios Básicos", icon: Wrench, seccion: "medios-basicos" },
      { to: "/menu-venta", label: "Menú Venta", icon: Printer, seccion: "menu-venta" },
      { to: "/configuracion", label: "Ajustes", icon: Settings, seccion: "configuracion", simple: true },
    ],
  },
];

// Sidebar de navegación.
// Escritorio (lg+): columna fija de 256px que puede ocultarse con el botón
// del encabezado (o Ctrl+B); el estado se recuerda entre sesiones.
// Móvil / tablet (< lg): panel lateral deslizante (drawer) con fondo oscuro
// de bloqueo; se abre con el botón hamburguesa y se cierra al navegar,
// pulsar el fondo o la X del encabezado.
export default function Sidebar({ abierto = false, onCerrar, oculto = false, onOcultar }) {
  const { usuario, esGerente, puedeVer, cerrarSesion } = useAuth();
  const { moduloActivo, config: configVyg } = useVygConfig();
  const { t } = useLang();
  const navigate = useNavigate();
  const location = useLocation();
  const [sync, setSync] = useState(null);
  const [modoSimple, setModoSimple] = useState(() => {
    try { return localStorage.getItem("ventabox_menu_simple") !== "0"; } catch { return true; }
  });
  // Grupos plegados (se recuerdan entre sesiones).
  const [plegados, setPlegados] = useState(() => {
    try {
      return JSON.parse(localStorage.getItem("ventabox_nav_grupos") || "{}");
    } catch {
      return {};
    }
  });

  const toggleGrupo = (key) => {
    setPlegados((prev) => {
      const next = { ...prev, [key]: !prev[key] };
      try {
        localStorage.setItem("ventabox_nav_grupos", JSON.stringify(next));
      } catch {}
      return next;
    });
  };

  const toggleModoSimple = () => {
    setModoSimple((v) => {
      const next = !v;
      try { localStorage.setItem("ventabox_menu_simple", next ? "1" : "0"); } catch {}
      return next;
    });
  };

  // Grupos y enlaces visibles según permisos, módulo «Vuelve y gana» y modo simple.
  const gruposVisibles = gruposMenu
    .map((g) => ({
      ...g,
      links: g.links.filter(
        (l) =>
          puedeVer(l.seccion) &&
          (l.seccion !== "vuelve-y-gana" || moduloActivo || esGerente) &&
          (!modoSimple || l.simple)
      ),
    }))
    .filter((g) => g.links.length > 0);

  const nombreModuloVyg = String(configVyg?.nombre || "").trim();

  const grupoActivo = (grupo) =>
    grupo.links.some((l) => (l.to === "/" ? location.pathname === "/" : location.pathname.startsWith(l.to)));

  useEffect(() => {
    let activo = true;
    async function cargarSync() {
      try {
        const st = await invoke("sync_status");
        if (activo) setSync(st);
      } catch {
        if (activo) setSync(null);
      }
    }
    cargarSync();
    const timer = setInterval(cargarSync, 30000);
    return () => { activo = false; clearInterval(timer); };
  }, []);

  const syncInfo = sync?.configured
    ? sync.last_ok
      ? { dot: "bg-success-400", label: t("Sincronizado"), title: sync.last_sync || "" }
      : sync.last_error
      ? { dot: "bg-danger-400", label: t("Error de sincronización"), title: sync.last_error || "" }
      : { dot: "bg-warning-400", label: t("Pendiente de sync"), title: "" }
    : { dot: "bg-surface-600", label: t("Sync no configurado"), title: "" };

  // Al navegar en móvil/tablet el drawer se pliega solo.
  const navegarYMovil = () => onCerrar?.();

  return (
    <>
      {abierto && (
        <div
          className="fixed inset-0 z-40 bg-black/60 lg:hidden"
          onClick={onCerrar}
          aria-hidden="true"
        />
      )}
      <aside
        className={`
        fixed lg:static inset-y-0 left-0 z-40 w-64 h-screen flex-col border-r border-surface-700
        bg-surface-900 lg:bg-surface-900/50
        transition-transform duration-200 ease-out
        ${abierto ? "translate-x-0 flex" : "-translate-x-full flex"}
        lg:translate-x-0
        ${oculto ? "lg:hidden" : "lg:flex"}
      `}
      >
        <div className="p-5 border-b border-surface-700">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <h1 className="text-xl font-bold text-surface-50 tracking-wide">VentaBox</h1>
              <p className="text-surface-500 text-xs mt-1 font-medium">{t("Sistema de Inventario")}</p>
            </div>
            <div className="flex items-center gap-1 flex-shrink-0">
              <button
                type="button"
                onClick={onOcultar}
                aria-label={t("Ocultar menú")}
                title={`${t("Ocultar menú")} (Ctrl+B)`}
                className="hidden lg:inline-flex -mr-2 p-2 rounded-lg text-surface-400 hover:text-surface-100 hover:bg-surface-800 transition-colors"
              >
                <PanelLeftClose size={20} />
              </button>
              <button
                type="button"
                onClick={onCerrar}
                aria-label={t("Cerrar menú")}
                className="lg:hidden -mr-2 p-2 rounded-lg text-surface-400 hover:text-surface-100 hover:bg-surface-800 transition-colors"
              >
                <X size={20} />
              </button>
            </div>
          </div>
          <div className="mt-3 flex items-center gap-2 flex-wrap">
            <Badge
              variant={esGerente ? "primary" : "secondary"}
              size="sm"
              className="flex items-center gap-1 max-w-full"
            >
              {esGerente ? <ShieldCheck size={12} /> : <ShoppingBag size={12} />}
              <span className="truncate">{usuario?.nombre || t("Usuario")}</span>
            </Badge>
          </div>
        </div>
        <nav className="flex-1 p-3 space-y-1 overflow-y-auto">
          {gruposVisibles.map((g) => {
            const grupoAbierto = !plegados[g.key] || grupoActivo(g);
            return (
              <div key={g.key}>
                <button
                  type="button"
                  onClick={() => toggleGrupo(g.key)}
                  aria-expanded={grupoAbierto}
                  className="w-full flex items-center gap-3 px-4 py-2.5 rounded-xl text-sm font-semibold text-surface-300 hover:bg-surface-800 hover:text-surface-100 transition-all duration-150"
                >
                  <g.icon size={18} strokeWidth={1.5} className="flex-shrink-0 text-primary-500" />
                  <span className="flex-1 text-left">{t(g.label)}</span>
                  <ChevronDown
                    size={14}
                    className={`shrink-0 text-surface-500 transition-transform ${grupoAbierto ? "rotate-180" : ""}`}
                  />
                </button>
                {grupoAbierto && (
                  <div className="ml-4 mt-1 space-y-1 border-l border-surface-700 pl-2">
                    {g.links.map((l) => (
                      <NavLink
                        key={l.to}
                        to={l.to}
                        end={l.to === "/"}
                        onClick={navegarYMovil}
                        className={({ isActive }) =>
                          `flex items-center gap-3 px-4 py-2 rounded-xl text-sm font-medium transition-all duration-150 ${
                            isActive
                              ? "bg-primary-500/10 text-primary-500 border-l-3 border-primary-500 pl-3"
                              : "text-surface-400 hover:bg-surface-800 hover:text-surface-100"
                          }`
                        }
                      >
                        <l.icon size={17} strokeWidth={1.5} className="flex-shrink-0" />
                        <span>
                          {l.seccion === "vuelve-y-gana" && nombreModuloVyg
                            ? nombreModuloVyg
                            : t(l.label)}
                        </span>
                      </NavLink>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </nav>
        <div className="p-4 border-t border-surface-700 space-y-2">
          <button
            type="button"
            onClick={toggleModoSimple}
            className="w-full flex items-center justify-center gap-2 px-3 py-2 rounded-xl border border-surface-700 bg-surface-800/60 text-xs text-surface-300 hover:text-surface-100 hover:border-surface-500 transition-colors"
          >
            {modoSimple ? <Eye size={14} /> : <EyeOff size={14} />}
            {modoSimple ? t("Modo fácil: activo") : t("Modo fácil: apagado")}
          </button>
          <div
            className="flex items-center justify-center gap-2 text-xs text-surface-500"
            title={syncInfo.title}
          >
            <span className={`w-2 h-2 rounded-full ${syncInfo.dot} ${sync?.configured && !sync.last_ok && sync.last_error ? "animate-pulse" : ""}`} />
            <span className="flex items-center gap-1">
              {sync?.configured ? <Cloud size={12} /> : <CloudOff size={12} />}
              {syncInfo.label}
            </span>
          </div>
          <Button
            variant="ghost"
            size="sm"
            className="w-full justify-center text-xs"
            icon={LogOut}
            onClick={() => {
              cerrarSesion();
              navigate("/");
              if (onCerrar) onCerrar();
            }}
          >
            {t("Cambiar de usuario")}
          </Button>
          <div className="flex justify-center">
            <LanguageSwitcher />
          </div>
          <p className="text-center text-surface-600 text-xs font-medium">v2.0.0</p>
        </div>
      </aside>
    </>
  );
}
