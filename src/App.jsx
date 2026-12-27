import { useState, useEffect, useCallback, useRef } from "react";
import { Routes, Route, Navigate, useLocation } from "react-router-dom";
import { invoke } from "@tauri-apps/api/core";
import { AuthProvider, useAuth } from "./context/AuthContext";
import { useKeyboardShortcuts } from "./hooks/useKeyboardShortcuts";
import Sidebar from "./components/Sidebar";
import Dashboard from "./pages/Dashboard";
import InventarioGeneral from "./pages/InventarioGeneral";
import Entrantes from "./pages/Entrantes";
import InventarioTienda from "./pages/InventarioTienda";
import Ventas from "./pages/Ventas";
import VentasCredito from "./pages/VentasCredito";
import Movimientos from "./pages/Movimientos";
import HistorialVentas from "./pages/HistorialVentas";
import Almanaque from "./pages/Almanaque";
import Reportes from "./pages/Reportes";
import MenuVenta from "./pages/MenuVenta";
import Almacenes from "./pages/Almacenes";
import Configuracion from "./pages/Configuracion";
import Merma from "./pages/Merma";
import Gastos from "./pages/Gastos";
import MiCadena from "./pages/MiCadena";
import Negocios from "./pages/Negocios";
import NegocioDetalle from "./pages/NegocioDetalle";
import Empleados from "./pages/Empleados";
import Distribuidores from "./pages/Distribuidores";
import MediosBasicos from "./pages/MediosBasicos";
import MiCaja from "./pages/MiCaja";
import ActivacionLicencia from "./pages/ActivacionLicencia";
import VuelveYGana from "./features/vuelve-y-gana/VuelveYGana";
import { VygConfigProvider, useVygConfig } from "./features/vuelve-y-gana/VygConfigContext";
import { Button, Input, Badge } from "./components/ui";
import ErrorBoundary from "./components/ErrorBoundary";
import LanguageSwitcher from "./components/LanguageSwitcher";
import { useLang } from "./i18n";
import { Menu, PanelLeftOpen } from "lucide-react";
import { Lock, UserRound, ArrowLeft, ShieldAlert } from "lucide-react";
import { toggleFullscreen } from "./hooks/useKeyboardShortcuts";
import { applyPrintWidth } from "./utils/print";
import { registrarErrorApp } from "./utils/errorLog";

// Tabla central de rutas: cada ruta exige la sección indicada.
// Debe mantenerse sincronizada con el catálogo de `src/utils/permisos.js`.
const RUTAS = [
  { path: "/ventas", seccion: "ventas", element: <Ventas /> },
  { path: "/ventas-credito", seccion: "ventas-credito", element: <VentasCredito /> },
  { path: "/mi-caja", seccion: "mi-caja", element: <MiCaja /> },
  { path: "/inventario-tienda", seccion: "inventario-tienda", element: <InventarioTienda /> },
  { path: "/inventario-general", seccion: "inventario-general", element: <InventarioGeneral /> },
  { path: "/entrantes", seccion: "entrantes", element: <Entrantes /> },
  { path: "/almacenes", seccion: "almacenes", element: <Almacenes /> },
  { path: "/movimientos", seccion: "movimientos", element: <Movimientos /> },
  { path: "/historial", seccion: "historial", element: <HistorialVentas /> },
  { path: "/almanaque", seccion: "almanaque", element: <Almanaque /> },
  { path: "/reportes", seccion: "reportes", element: <Reportes /> },
  { path: "/merma", seccion: "merma", element: <Merma /> },
  { path: "/gastos", seccion: "gastos", element: <Gastos /> },
  { path: "/menu-venta", seccion: "menu-venta", element: <MenuVenta /> },
  { path: "/cadena", seccion: "cadena", element: <MiCadena /> },
  { path: "/negocios", seccion: "negocios", element: <Negocios /> },
  { path: "/cadena/:negocioId", seccion: "negocios", element: <NegocioDetalle /> },
  { path: "/configuracion", seccion: "configuracion", element: <Configuracion /> },
  { path: "/empleados", seccion: "empleados", element: <Empleados /> },
  { path: "/distribuidores", seccion: "distribuidores", element: <Distribuidores /> },
  { path: "/medios-basicos", seccion: "medios-basicos", element: <MediosBasicos /> },
  { path: "/vuelve-y-gana", seccion: "vuelve-y-gana", element: <VuelveYGana /> },
];

function UserGate() {
  const { iniciarSesion, loading } = useAuth();
  const { t } = useLang();
  const [usuarios, setUsuarios] = useState(null);
  const [seleccionado, setSeleccionado] = useState(null);
  const [pin, setPin] = useState("");
  const [errorMsg, setErrorMsg] = useState("");
  const [entrando, setEntrando] = useState(false);

  useEffect(() => {
    invoke("listar_usuarios")
      .then((u) => setUsuarios((u || []).filter((x) => x.activo)))
      .catch(() => setUsuarios([]));
  }, []);

  async function entrar(usuario, pinIngresado) {
    setEntrando(true);
    setErrorMsg("");
    try {
      if (usuario.tiene_pin) {
        const ok = await invoke("verificar_pin_usuario", { id: usuario.id, pin: pinIngresado || "" });
        if (!ok) {
          setErrorMsg(t("PIN incorrecto"));
          setPin("");
          return;
        }
      }
      const accesos = await invoke("obtener_accesos_usuario", { id: usuario.id });
      iniciarSesion(accesos, usuario.tiene_pin);
    } catch (e) {
      setErrorMsg(String(e?.message || e));
    } finally {
      setEntrando(false);
    }
  }

  if (loading || usuarios === null) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-surface-950/90 backdrop-blur-sm">
      <div className="w-full max-w-sm mx-4 rounded-2xl border border-surface-700 bg-surface-900 p-5 sm:p-8 shadow-2xl max-h-[92dvh] overflow-y-auto">
        <div className="text-center mb-6">
          <UserRound size={40} className="mx-auto text-primary-500 mb-3" />
          <h2 className="text-xl font-bold text-surface-50">{t("¿Quién entra?")}</h2>
          <p className="text-surface-500 text-sm mt-1">{t("Selecciona tu usuario para continuar")}</p>
        </div>

        {seleccionado === null ? (
          <div className="space-y-2 max-h-80 overflow-y-auto">
            {usuarios.length === 0 && (
              <p className="text-center text-sm text-surface-500">{t("No hay usuarios activos")}</p>
            )}
            {usuarios.map((u) => (
              <button
                key={u.id}
                type="button"
                disabled={entrando}
                onClick={() => {
                  if (u.tiene_pin) {
                    setSeleccionado(u);
                    setPin("");
                    setErrorMsg("");
                  } else {
                    entrar(u, "");
                  }
                }}
                className="w-full flex items-center gap-3 px-4 py-3 rounded-xl border border-surface-700 bg-surface-800/50 hover:border-primary-500/60 hover:bg-surface-800 transition-colors text-left disabled:opacity-50"
              >
                <span className="w-9 h-9 rounded-full bg-primary-500/15 text-primary-400 flex items-center justify-center font-bold text-lg flex-shrink-0">
                  {(u.nombre || "?").trim().charAt(0).toUpperCase()}
                </span>
                <span className="flex-1 min-w-0">
                  <span className="block text-sm font-semibold text-surface-100 truncate">{u.nombre}</span>
                  <span className="block text-xs text-surface-500 truncate">
                    {u.es_gerente ? t("Gerente") : t("{n} secciones", { n: u.num_secciones })}
                  </span>
                </span>
                {u.tiene_pin
                  ? <Lock size={16} className="text-surface-500 flex-shrink-0" />
                  : <Badge variant={u.es_gerente ? "primary" : "secondary"} size="sm">{t("Entrar")}</Badge>}
              </button>
            ))}
          </div>
        ) : (
          <div>
            <div className="flex items-center gap-3 px-4 py-3 rounded-xl border border-surface-700 bg-surface-800/50 mb-4">
              <span className="w-9 h-9 rounded-full bg-primary-500/15 text-primary-400 flex items-center justify-center font-bold text-lg flex-shrink-0">
                {(seleccionado.nombre || "?").trim().charAt(0).toUpperCase()}
              </span>
              <span className="flex-1 min-w-0">
                <span className="block text-sm font-semibold text-surface-100 truncate">{seleccionado.nombre}</span>
                <span className="block text-xs text-surface-500 truncate">
                  {seleccionado.es_gerente ? t("Gerente") : t("{n} secciones", { n: seleccionado.num_secciones })}
                </span>
              </span>
            </div>
            <Input
              type="password"
              value={pin}
              autoFocus
              onChange={(e) => { setPin(e.target.value); setErrorMsg(""); }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && pin && !entrando) entrar(seleccionado, pin);
              }}
              placeholder={t("PIN...")}
              className="text-center text-lg"
            />
            {errorMsg && <p className="text-danger-500 text-xs mt-2 text-center">{errorMsg}</p>}
            <Button
              className="w-full justify-center mt-4"
              disabled={!pin || entrando}
              isLoading={entrando}
              onClick={() => entrar(seleccionado, pin)}
            >
              {t("Ingresar")}
            </Button>
            <Button
              variant="ghost"
              size="sm"
              icon={ArrowLeft}
              className="w-full justify-center mt-2"
              disabled={entrando}
              onClick={() => { setSeleccionado(null); setPin(""); setErrorMsg(""); }}
            >
              {t("Cambiar de usuario")}
            </Button>
          </div>
        )}

        <div className="mt-4 pt-4 border-t border-surface-700 flex justify-center">
          <LanguageSwitcher />
        </div>
      </div>
    </div>
  );
}

function SinAcceso() {
  const { t } = useLang();
  return (
    <div className="flex flex-col items-center justify-center h-full text-center gap-3 py-20">
      <ShieldAlert size={40} className="text-warning-500" />
      <h2 className="text-lg font-bold text-surface-100">{t("Sin acceso")}</h2>
      <p className="text-sm text-surface-500 max-w-sm">
        {t("Tu rol no tiene acceso a ninguna sección. Pide al gerente que configure tus permisos.")}
      </p>
    </div>
  );
}

function AppContent() {
  const { autenticado, loading, puedeVer, esGerente } = useAuth();
  const { moduloActivo } = useVygConfig();
  const { t } = useLang();
  const location = useLocation();
  const rutaAnteriorRef = useRef(null);
  // En móvil/tablet el sidebar es un drawer: custodiamos su apertura aquí.
  const [menuAbierto, setMenuAbierto] = useState(false);
  // En escritorio el sidebar se puede ocultar/mostrar y se recuerda la preferencia.
  const [sidebarOculto, setSidebarOculto] = useState(() => {
    try { return localStorage.getItem("ventabox_sidebar_oculto") === "1"; } catch { return false; }
  });

  const cambiarSidebar = (ocultar) => {
    setSidebarOculto(ocultar);
    if (ocultar) setMenuAbierto(false);
    try { localStorage.setItem("ventabox_sidebar_oculto", ocultar ? "1" : "0"); } catch {}
  };

  useKeyboardShortcuts({});

  useEffect(() => {
    function onKeyDown(e) {
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        cambiarSidebar(!sidebarOculto);
      }
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [sidebarOculto]);

  // Al salir de «Vuelve y gana» se cierra la sesión del dueño. Se compara con
  // la ruta anterior guardada en un ref (no en el cleanup del efecto) para no
  // cerrarla en el montaje inicial ni con StrictMode.
  useEffect(() => {
    const anterior = rutaAnteriorRef.current;
    rutaAnteriorRef.current = location.pathname;
    if (anterior === "/vuelve-y-gana" && location.pathname !== "/vuelve-y-gana") {
      invoke("vyg_cerrar_sesion_dueno").catch(() => {});
    }
  }, [location.pathname]);

  if (loading) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  if (!autenticado) {
    return <UserGate />;
  }

  const permitidas = RUTAS.filter(
    (r) =>
      puedeVer(r.seccion) &&
      (r.seccion !== "vuelve-y-gana" || moduloActivo || esGerente)
  );
  const inicio = puedeVer("dashboard")
    ? <ErrorBoundary><Dashboard /></ErrorBoundary>
    : (permitidas[0]
      ? <ErrorBoundary key={permitidas[0].path}>{permitidas[0].element}</ErrorBoundary>
      : <SinAcceso />);

  return (
    <div className="flex h-screen bg-surface-950 text-surface-50">
      <Sidebar
        abierto={menuAbierto}
        onCerrar={() => setMenuAbierto(false)}
        oculto={sidebarOculto}
        onOcultar={() => cambiarSidebar(true)}
      />
      <main className={`flex-1 min-w-0 overflow-auto p-4 pt-14 md:p-5 lg:p-6 lg:pt-6 ${sidebarOculto ? "lg:pl-16" : ""}`}>
        {/* Botón hamburguesa: solo visible en móvil y tablet (< lg). */}
        <button
          type="button"
          onClick={() => setMenuAbierto(true)}
          aria-label={t("Abrir menú")}
          className="lg:hidden fixed top-3 left-3 z-30 inline-flex items-center justify-center w-10 h-10 rounded-xl bg-surface-900 border border-surface-700 text-surface-200 shadow-md active:bg-surface-800 transition-colors"
        >
          <Menu size={20} />
        </button>
        {/* En escritorio, cuando el sidebar está oculto, botón para mostrarlo. */}
        {sidebarOculto && (
          <button
            type="button"
            onClick={() => cambiarSidebar(false)}
            aria-label={t("Mostrar menú")}
            title={`${t("Mostrar menú")} (Ctrl+B)`}
            className="hidden lg:inline-flex fixed top-3 left-3 z-30 items-center justify-center w-10 h-10 rounded-xl bg-surface-900 border border-surface-700 text-surface-200 shadow-md hover:bg-surface-800 hover:text-surface-50 transition-colors"
          >
            <PanelLeftOpen size={20} />
          </button>
        )}
        <Routes>
          <Route path="/" element={inicio} />
          {permitidas.map((r) => (
            <Route key={r.path} path={r.path} element={<ErrorBoundary>{r.element}</ErrorBoundary>} />
          ))}
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </main>
    </div>
  );
}

function App() {
  // La app depende de Tauri (comandos del sistema, licencia, base de datos
  // local). Si se abre en un navegador sin Tauri, se muestra un aviso claro
  // en lugar de una pantalla colgada.
  const esTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
  const { t } = useLang();

  const [licenciaValida, setLicenciaValida] = useState(null);
  const [errorLicencia, setErrorLicencia] = useState(null);

  const verificarLicencia = useCallback(async () => {
    try {
      const estado = await invoke("obtener_estado_licencia");
      setLicenciaValida(estado.activa);
      if (estado.activa) {
        setErrorLicencia(null);
      } else if (estado.error) {
        // Antes este motivo se descartaba y cualquier rechazo (fingerprint,
        // reloj retrocedido, expirada…) se veía como una pantalla de
        // activación sin explicación.
        setErrorLicencia(estado.error);
      }
    } catch (e) {
      console.error("Error al verificar licencia:", e);
      registrarErrorApp("licencia", String(e));
      setLicenciaValida(false);
      setErrorLicencia(t("Error al verificar licencia: {err}", { err: String(e) }));
    }
  }, [t]);

  useEffect(() => {
    verificarLicencia();
    const intervalo = setInterval(verificarLicencia, 60 * 60 * 1000);
    return () => clearInterval(intervalo);
  }, [verificarLicencia]);

  useEffect(() => {
    // El @page global siempre es A4 (documentos grandes). El ancho del ticket
    // solo se aplica puntualmente al imprimir facturas vía applyTicketPage().
    invoke("get_print_width").then(w => applyPrintWidth(w)).catch(() => applyPrintWidth(80));
  }, []);

  useEffect(() => {
    function onKeyDown(e) {
      if (e.key === "F11") {
        e.preventDefault();
        toggleFullscreen();
      }
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, []);

  if (!esTauri) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950 p-6">
        <div className="max-w-md w-full text-center">
          <h1 className="text-2xl font-bold text-surface-50 mb-3">{t("VentaBox Inventario")}</h1>
          <p className="text-surface-500 text-sm">
            {t("Esta aplicación se ejecuta en el escritorio y no es compatible con un navegador.")}{" "}
            {t("Ábrela desde su ejecutable (o con")} <code className="text-surface-300">npm run tauri dev</code>).
          </p>
        </div>
      </div>
    );
  }

  if (licenciaValida === null) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  if (!licenciaValida) {
    return <ActivacionLicencia onActivada={() => setLicenciaValida(true)} errorInicial={errorLicencia} />;
  }

  return (
    <AuthProvider>
      <VygConfigProvider>
        <ErrorBoundary>
          <AppContent />
        </ErrorBoundary>
      </VygConfigProvider>
    </AuthProvider>
  );
}

export default App;
