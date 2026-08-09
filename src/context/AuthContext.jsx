import { createContext, useContext, useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";

const AuthContext = createContext(null);

export function AuthProvider({ children }) {
  const [modo, setModo] = useState("gerente");
  const [passwordEnabled, setPasswordEnabled] = useState(false);
  const [tienePassword, setTienePassword] = useState(false);
  const [autenticado, setAutenticado] = useState(false);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    Promise.all([
      invoke("get_password_enabled"),
      invoke("has_password"),
    ]).then(([enabled, hasPwd]) => {
      setPasswordEnabled(enabled);
      setTienePassword(hasPwd);
      if (!hasPwd || !enabled) {
        setAutenticado(true);
      }
    }).catch(() => {
      setAutenticado(true);
    }).finally(() => setLoading(false));
  }, []);

  const verificarPassword = useCallback(async (password) => {
    try {
      const ok = await invoke("verify_password", { password });
      if (ok) {
        setAutenticado(true);
        setModo("gerente");
      }
      return ok;
    } catch {
      return false;
    }
  }, []);

  const cambiarModo = useCallback((nuevoModo) => {
    setModo(nuevoModo);
    if (nuevoModo === "dependiente") {
      setAutenticado(true);
    } else if (nuevoModo === "gerente" && passwordEnabled && tienePassword) {
      setAutenticado(false);
    }
  }, [passwordEnabled, tienePassword]);

  return (
    <AuthContext.Provider value={{
      modo, setModo: cambiarModo, passwordEnabled, setPasswordEnabled,
      tienePassword, setTienePassword, autenticado, setAutenticado,
      verificarPassword, loading,
    }}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used within AuthProvider");
  return ctx;
}
