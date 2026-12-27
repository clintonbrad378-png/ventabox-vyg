import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useAuth } from "../../context/AuthContext";

// Estado compartido de la configuración del módulo «Vuelve y gana».
// Se carga cuando hay un usuario autenticado y lo consumen la ruta/menú
// (para ocultar la sección con el módulo desactivado) y las pantallas.
const VygConfigContext = createContext({
  config: null,
  cargando: false,
  moduloActivo: false,
  recargarConfig: async () => {},
});

export function VygConfigProvider({ children }) {
  const { autenticado, usuario } = useAuth();
  const [config, setConfig] = useState(null);
  const [cargando, setCargando] = useState(false);

  const montadoRef = useRef(true);
  const peticionRef = useRef(0);

  useEffect(() => {
    montadoRef.current = true;
    return () => {
      montadoRef.current = false;
    };
  }, []);

  const recargarConfig = useCallback(async () => {
    if (!autenticado) {
      peticionRef.current += 1;
      setConfig(null);
      setCargando(false);
      return;
    }
    const peticion = ++peticionRef.current;
    setCargando(true);
    try {
      const res = await invoke("vyg_obtener_config_modulo");
      if (montadoRef.current && peticion === peticionRef.current) {
        setConfig(res || null);
      }
    } catch (_) {
      // Un fallo no debe romper la app: la sección queda como no disponible.
      if (montadoRef.current && peticion === peticionRef.current) {
        setConfig(null);
      }
    } finally {
      if (montadoRef.current && peticion === peticionRef.current) {
        setCargando(false);
      }
    }
  }, [autenticado]);

  useEffect(() => {
    if (!autenticado) {
      peticionRef.current += 1;
      setConfig(null);
      setCargando(false);
      return;
    }
    recargarConfig();
  }, [autenticado, usuario?.id, recargarConfig]);

  const value = useMemo(
    () => ({
      config,
      cargando,
      moduloActivo: Boolean(config?.activo),
      recargarConfig,
    }),
    [config, cargando, recargarConfig]
  );

  return <VygConfigContext.Provider value={value}>{children}</VygConfigContext.Provider>;
}

export function useVygConfig() {
  return useContext(VygConfigContext);
}
