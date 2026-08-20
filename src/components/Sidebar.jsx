import { useEffect, useState } from "react";
import { NavLink, useNavigate } from "react-router-dom";
import {
  LayoutDashboard, Package, Store, ShoppingCart, History, BarChart3, FileText, PackagePlus, Printer,
  Warehouse, Settings, UserCog, ShoppingBag, ShieldCheck, Archive, Cloud, CloudOff, RefreshCw,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useAuth } from "../context/AuthContext";
import { useLang } from "../i18n";
import LanguageSwitcher from "./LanguageSwitcher";
import { Button, Badge } from "./ui";

const linksGerente = [
  { to: "/", label: "Dashboard", icon: LayoutDashboard },
  { to: "/inventario-general", label: "Inventario General", icon: Package },
  { to: "/entrantes", label: "Entrantes", icon: PackagePlus },
  { to: "/almacenes", label: "Almacenes", icon: Warehouse },
  { to: "/inventario-tienda", label: "Inventario Tienda", icon: Store },
  { to: "/ventas", label: "Ventas", icon: ShoppingCart },
  { to: "/movimientos", label: "Movimientos", icon: History },
  { to: "/historial", label: "Historial Ventas", icon: BarChart3 },
  { to: "/reportes", label: "Reportes", icon: FileText },
  { to: "/merma", label: "Mermas", icon: Archive },
  { to: "/menu-venta", label: "Menú Venta", icon: Printer },
  { to: "/configuracion", label: "Configuración", icon: Settings },
];

const linksDependiente = [
  { to: "/ventas", label: "Ventas", icon: ShoppingCart },
  { to: "/entrantes", label: "Entrantes", icon: PackagePlus },
  { to: "/merma", label: "Mermas", icon: Archive },
];

export default function Sidebar() {
  const { modo, setModo } = useAuth();
  const { t } = useLang();
  const navigate = useNavigate();
  const links = modo === "gerente" ? linksGerente : linksDependiente;
  const [sync, setSync] = useState(null);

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

  return (
    <aside className="w-64 h-screen flex flex-col bg-surface-900/50 border-r border-surface-700">
      <div className="p-5 border-b border-surface-700">
        <div className="flex items-center justify-between">
          <div>
            <h1 className="text-xl font-bold text-surface-50 tracking-wide">VentaBox</h1>
            <p className="text-surface-500 text-xs mt-1 font-medium">{t("Sistema de Inventario")}</p>
          </div>
        </div>
        <div className="mt-3 flex items-center gap-2">
          <Badge
            variant={modo === "gerente" ? "primary" : "secondary"}
            size="sm"
            className="flex items-center gap-1"
          >
            {modo === "gerente" ? (
              <><UserCog size={12} /> {t("Gerente")}</>
            ) : (
              <><ShoppingBag size={12} /> {t("Dependiente")}</>
            )}
          </Badge>
        </div>
      </div>
      <nav className="flex-1 p-3 space-y-1">
        {links.map((l) => (
          <NavLink
            key={l.to}
            to={l.to}
            end={l.to === "/" && modo === "gerente"}
            className={({ isActive }) =>
              `flex items-center gap-3 px-4 py-2.5 rounded-xl text-sm font-medium transition-all duration-150 ${
                isActive
                  ? "bg-primary-500/10 text-primary-500 border-l-3 border-primary-500 pl-3"
                  : "text-surface-400 hover:bg-surface-800 hover:text-surface-100"
              }`
            }
          >
            <l.icon size={18} strokeWidth={1.5} className="flex-shrink-0" />
            <span>{t(l.label)}</span>
          </NavLink>
        ))}
      </nav>
      <div className="p-4 border-t border-surface-700 space-y-2">
        <div
          className="flex items-center justify-center gap-2 text-xs text-surface-500"
          title={syncInfo.title}
        >
          <span className={`w-2 h-2 rounded-full ${syncInfo.dot} ${sync?.configured && !sync.last_ok && sync.last_error ? "animate-pulse" : ""}`} />
          <span className="flex items-center gap-1">
            {sync?.configured ? <Cloud size={12} /> : <CloudOff size={12} />}
            {syncInfo.label}
          </span>
          {sync?.configured && sync.last_ok && sync.last_sync && (
            <RefreshCw size={11} className="opacity-50" />
          )}
        </div>
        <Button
          variant="ghost"
          size="sm"
          className="w-full justify-center text-xs"
          icon={modo === "gerente" ? ShoppingBag : ShieldCheck}
          onClick={() => {
            if (modo === "gerente") {
              setModo("dependiente");
              navigate("/ventas");
            } else {
              setModo("gerente");
            }
          }}
        >
          {modo === "gerente" ? t("Modo Dependiente") : t("Modo Gerente")}
        </Button>
        <div className="flex justify-center">
          <LanguageSwitcher />
        </div>
        <p className="text-center text-surface-600 text-xs font-medium">v0.1.0</p>
      </div>
    </aside>
  );
}