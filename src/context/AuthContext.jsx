import { createContext, useContext, useState, useEffect, useCallback, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";

const AuthContext = createContext(null);

const SESION_TOTAL = {
  usuario: { id: 0, nombre: "Gerente", es_gerente: true },
  secciones: null, // null = acceso total (fallback defensivo)
};

export function AuthProvider({ children }) {
  const [usuario, setUsuario] = useState(null);
  const [secciones, setSecciones] = useState([]);
  const [usuarioTienePin, setUsuarioTienePin] = useState(false);
  const [autenticado, setAutenticado] = useState(false);
  const [loading, setLoading] = useState(true);
  // Compatibilidad legacy (contraseña global anterior / BankSection):
  const [passwordEnabled, setPasswordEnabled] = useState(false);
  const [tienePassword, setTienePassword] = useState(false);

  const esGerente = usuario?.es_gerente ?? false;
  // `modo` se conserva como valor derivado para no romper las pantallas que
  // lo usan (PrintSection, BankSection, HistorialVentas).
  const modo = esGerente ? "gerente" : "dependiente";

  const puedeVer = useCallback((seccion) => {
    if (secciones === null) return true;
    if (esGerente) return true;
    return secciones.includes(seccion);
  }, [secciones, esGerente]);

  const iniciarSesion = useCallback((accesos, tienePin = false) => {
    setUsuario(accesos.usuario);
    setSecciones(accesos.secciones || []);
    setUsuarioTienePin(!!tienePin);
    setAutenticado(true);
  }, []);

  const cerrarSesion = useCallback(() => {
    // Cierra también la sesión del dueño de «Vuelve y gana» en Rust.
    invoke("vyg_cerrar_sesion_dueno").catch(() => {});
    setUsuario(null);
    setSecciones([]);
    setUsuarioTienePin(false);
    setAutenticado(false);
  }, []);

  const cambiarModo = useCallback((nuevoModo) => {
    // Compat: antes alternaba gerente/dependiente. Ahora equivale a salir
    // para elegir otro usuario.
    if (nuevoModo === "dependiente") cerrarSesion();
  }, [cerrarSesion]);

  useEffect(() => {
    async function arranque() {
      try {
        const [usuarios, enabled, hasPwd] = await Promise.all([
          invoke("listar_usuarios"),
          invoke("get_password_enabled").catch(() => false),
          invoke("has_password").catch(() => false),
        ]);
        setPasswordEnabled(!!enabled);
        setTienePassword(!!hasPwd);
        const activos = (usuarios || []).filter((u) => u.activo);
        const protegidos = activos.filter((u) => u.tiene_pin);
        if (activos.length === 0) {
          // Defensa: sin usuarios, acceso total temporal.
          setUsuario(SESION_TOTAL.usuario);
          setSecciones(SESION_TOTAL.secciones);
          setAutenticado(true);
        } else if (protegidos.length === 0 && !enabled) {
          // Sin PINs: entrada directa como gerente (comportamiento anterior
          // cuando la protección estaba desactivada).
          const gerente = activos.find((u) => u.es_gerente) || activos[0];
          const accesos = await invoke("obtener_accesos_usuario", { id: gerente.id });
          iniciarSesion(accesos, gerente.tiene_pin);
        } else {
          setAutenticado(false);
        }
      } catch (e) {
        // Nunca abrir acceso total ante un fallo del backend: sería saltarse
        // los PINs. Se deja la sesión cerrada y se registra el error.
        console.error("No se pudieron cargar los usuarios:", e);
        setUsuario(null);
        setSecciones([]);
        setAutenticado(false);
      } finally {
        setLoading(false);
      }
    }
    arranque();
  }, [iniciarSesion]);

  const verificarPassword = useCallback(async (password) => {
    try {
      return await invoke("verify_password", { password });
    } catch {
      return false;
    }
  }, []);

  const verificarPinActual = useCallback(async (pin) => {
    if (!usuario?.id) {
      try {
        return await invoke("verify_password", { password: pin });
      } catch {
        return false;
      }
    }
    try {
      return await invoke("verificar_pin_usuario", { id: usuario.id, pin });
    } catch {
      return false;
    }
  }, [usuario]);

  const value = useMemo(() => ({
    usuario, secciones, esGerente, modo, puedeVer,
    autenticado, setAutenticado, loading,
    iniciarSesion, cerrarSesion,
    setModo: cambiarModo,
    passwordEnabled, setPasswordEnabled,
    tienePassword, setTienePassword,
    verificarPassword, verificarPinActual,
    usuarioTienePin, setUsuarioTienePin,
  }), [
    usuario, secciones, esGerente, modo, puedeVer,
    autenticado, loading, iniciarSesion, cerrarSesion, cambiarModo,
    passwordEnabled, tienePassword, verificarPassword, verificarPinActual,
    usuarioTienePin,
  ]);

  return (
    <AuthContext.Provider value={value}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used within AuthProvider");
  return ctx;
}
