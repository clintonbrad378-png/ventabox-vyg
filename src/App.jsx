import { useState, useEffect, useCallback } from "react";
import { Routes, Route, Navigate } from "react-router-dom";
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
import ActivacionLicencia from "./pages/ActivacionLicencia";
import { Button, Input } from "./components/ui";
import ErrorBoundary from "./components/ErrorBoundary";
import LanguageSwitcher from "./components/LanguageSwitcher";
import { useLang } from "./i18n";
import { Lock, UserRound, Info } from "lucide-react";
import { toggleFullscreen } from "./hooks/useKeyboardShortcuts";
import { applyPrintWidth } from "./utils/print";

function PasswordGate() {
  const { verificarPassword, passwordEnabled, loading, setModo } = useAuth();
  const { t } = useLang();
  const [password, setPassword] = useState("");
  const [errorMsg, setErrorMsg] = useState("");

  if (loading) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  if (!passwordEnabled) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-surface-950/90 backdrop-blur-sm">
      <div className="w-full max-w-sm mx-4 rounded-2xl border border-surface-700 bg-surface-900 p-8 shadow-2xl">
        <div className="text-center mb-6">
          <Lock size={40} className="mx-auto text-primary-500 mb-3" />
          <h2 className="text-xl font-bold text-surface-50">{t("Acceso Restringido")}</h2>
          <p className="text-surface-500 text-sm mt-1">{t("Ingresa la contraseña de gerente")}</p>
        </div>
        <Input
          type="password"
          value={password}
          onChange={(e) => { setPassword(e.target.value); setErrorMsg(""); }}
          onKeyDown={async (e) => {
            if (e.key === "Enter" && password) {
              const ok = await verificarPassword(password);
              if (!ok) setErrorMsg(t("Contraseña incorrecta"));
              setPassword("");
            }
          }}
          placeholder={t("Contraseña...")}
          className="text-center text-lg"
        />
        {errorMsg && <p className="text-danger-500 text-xs mt-2 text-center">{errorMsg}</p>}
        <Button
          className="w-full justify-center mt-4"
          disabled={!password}
          onClick={async () => {
            const ok = await verificarPassword(password);
            if (!ok) setErrorMsg(t("Contraseña incorrecta"));
            setPassword("");
          }}
        >
          {t("Ingresar")}
        </Button>
        <div className="flex items-center gap-3 my-4">
          <div className="h-px flex-1 bg-surface-700" />
          <span className="text-xs text-surface-500">{t("o")}</span>
          <div className="h-px flex-1 bg-surface-700" />
        </div>
        <Button
          variant="secondary"
          icon={UserRound}
          className="w-full justify-center"
          onClick={() => setModo("dependiente")}
        >
          {t("Entrar como dependiente")}
        </Button>
        <p className="mt-3 flex items-start gap-1.5 text-xs text-surface-500">
          <Info className="w-3.5 h-3.5 mt-0.5 flex-shrink-0" />
          <span>
            {t("Modo dependiente: ventas, entrantes y mermas. El resto de funciones requieren el PIN del gerente.")}
          </span>
        </p>
        <div className="mt-4 pt-4 border-t border-surface-700 flex justify-center">
          <LanguageSwitcher />
        </div>
      </div>
    </div>
  );
}

function AppContent() {
  const { modo, autenticado, loading } = useAuth();

  useKeyboardShortcuts({});

  if (loading) {
    return (
      <div className="flex items-center justify-center h-screen bg-surface-950">
        <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
      </div>
    );
  }

  if (!autenticado) {
    return <PasswordGate />;
  }

  const restricted = modo === "dependiente";
  const redirectTo = restricted ? "/ventas" : null;

  return (
    <div className="flex h-screen bg-surface-950 text-surface-50">
      <Sidebar />
      <main className="flex-1 overflow-auto p-6">
        <Routes>
          <Route path="/" element={redirectTo ? <ErrorBoundary><Ventas /></ErrorBoundary> : <ErrorBoundary><Dashboard /></ErrorBoundary>} />
          {!restricted && (
            <>
              <Route path="/inventario-general" element={<ErrorBoundary><InventarioGeneral /></ErrorBoundary>} />
              <Route path="/inventario-tienda" element={<ErrorBoundary><InventarioTienda /></ErrorBoundary>} />
              <Route path="/gastos" element={<ErrorBoundary><Gastos /></ErrorBoundary>} />
              <Route path="/movimientos" element={<ErrorBoundary><Movimientos /></ErrorBoundary>} />
              <Route path="/historial" element={<ErrorBoundary><HistorialVentas /></ErrorBoundary>} />
              <Route path="/almanaque" element={<ErrorBoundary><Almanaque /></ErrorBoundary>} />
              <Route path="/reportes" element={<ErrorBoundary><Reportes /></ErrorBoundary>} />
              <Route path="/menu-venta" element={<ErrorBoundary><MenuVenta /></ErrorBoundary>} />
              <Route path="/almacenes" element={<ErrorBoundary><Almacenes /></ErrorBoundary>} />
              <Route path="/configuracion" element={<ErrorBoundary><Configuracion /></ErrorBoundary>} />
              <Route path="/cadena" element={<ErrorBoundary><MiCadena /></ErrorBoundary>} />
              <Route path="/negocios" element={<ErrorBoundary><Negocios /></ErrorBoundary>} />
              <Route path="/cadena/:negocioId" element={<ErrorBoundary><NegocioDetalle /></ErrorBoundary>} />
            </>
          )}
          <Route path="/entrantes" element={<ErrorBoundary><Entrantes /></ErrorBoundary>} />
          <Route path="/merma" element={<ErrorBoundary><Merma /></ErrorBoundary>} />
          <Route path="/ventas" element={<ErrorBoundary><Ventas /></ErrorBoundary>} />
          <Route path="/ventas-credito" element={<ErrorBoundary><VentasCredito /></ErrorBoundary>} />
          {restricted && <Route path="*" element={<Navigate to="/ventas" replace />} />}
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
      if (estado.activa) setErrorLicencia(null);
    } catch (e) {
      console.error("Error al verificar licencia:", e);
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
      <AppContent />
    </AuthProvider>
  );
}

export default App;
