import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useLang } from "../i18n";
import { registrarErrorApp } from "../utils/errorLog";

// Estado y acciones de la licencia Ed25519 del dispositivo (la misma que usa
// la app grande). Encapsula obtener_fingerprint, obtener_estado_licencia,
// activar_licencia y generar_licencia_demo.
// Nota Android: el selector de archivos devuelve un URI content://; se guarda
// tal cual y se pasa a activar_licencia, que lo lee con el plugin fs.
export function useLicencia({ auto = true } = {}) {
  const { t, tr } = useLang();
  const [estado, setEstado] = useState(null);
  const [fingerprint, setFingerprint] = useState("");
  const [cargando, setCargando] = useState(auto);
  const [activando, setActivando] = useState(false);
  const [generandoDemo, setGenerandoDemo] = useState(false);
  // Errores separados para que las consultas concurrentes de estado y
  // fingerprint no se pisen entre sí; `error` conserva la firma que consumen
  // los componentes.
  const [errorEstado, setErrorEstado] = useState(null);
  const [errorFingerprint, setErrorFingerprint] = useState(null);
  const [errorAccion, setErrorAccion] = useState(null);
  const [rutaSeleccionada, setRutaSeleccionada] = useState(null);
  // Guardas síncronas: el estado de React se aplica después del handler y dos
  // toques rápidos podrían lanzar dos operaciones.
  const activandoRef = useRef(false);
  const generandoDemoRef = useRef(false);

  const error = errorAccion || errorEstado || errorFingerprint;

  const cargarFingerprint = useCallback(async () => {
    setErrorAccion(null);
    try {
      setFingerprint(await invoke("obtener_fingerprint"));
      setErrorFingerprint(null);
    } catch (e) {
      registrarErrorApp("licencia/fingerprint", String(e));
      setErrorFingerprint(t("No se pudo obtener el identificador del equipo: {err}", { err: String(e) }));
    }
  }, [t]);

  const cargarEstado = useCallback(async () => {
    setCargando(true);
    setErrorAccion(null);
    try {
      const actual = await invoke("obtener_estado_licencia");
      setEstado(actual);
      setErrorEstado(actual?.error ? tr(actual.error) : null);
      return actual;
    } catch (e) {
      registrarErrorApp("licencia/estado", String(e));
      setErrorEstado(t("Error al consultar la licencia: {err}", { err: String(e) }));
      return null;
    } finally {
      setCargando(false);
    }
  }, [t, tr]);

  useEffect(() => {
    if (!auto) return;
    cargarEstado();
    cargarFingerprint();
  }, [auto, cargarEstado, cargarFingerprint]);

  const seleccionarArchivo = useCallback(async () => {
    setErrorAccion(null);
    try {
      const seleccion = await open({
        multiple: false,
        filters: [{ name: t("Licencia"), extensions: ["lic"] }],
      });
      if (!seleccion) return null;
      const ruta = String(seleccion);
      setRutaSeleccionada(ruta);
      return ruta;
    } catch (e) {
      registrarErrorApp("licencia/seleccion", String(e));
      setErrorAccion(t("Error al seleccionar archivo: {err}", { err: String(e) }));
      return null;
    }
  }, [t]);

  const activar = useCallback(async (ruta = rutaSeleccionada) => {
    if (activandoRef.current || generandoDemoRef.current) return null;
    if (!ruta) {
      setErrorAccion(t("Selecciona un archivo .lic primero"));
      return null;
    }
    activandoRef.current = true;
    setActivando(true);
    setErrorAccion(null);
    try {
      const resultado = await invoke("activar_licencia", { ruta });
      if (resultado?.activa) {
        setEstado(resultado);
        setErrorEstado(null);
        setRutaSeleccionada(null);
      } else {
        setErrorAccion(resultado?.error ? tr(resultado.error) : t("Error desconocido al activar la licencia"));
      }
      return resultado;
    } catch (e) {
      registrarErrorApp("licencia/activar", String(e));
      setErrorAccion(t("Error al activar la licencia: {err}", { err: String(e) }));
      return null;
    } finally {
      activandoRef.current = false;
      setActivando(false);
    }
  }, [rutaSeleccionada, t, tr]);

  const generarDemo = useCallback(async () => {
    if (generandoDemoRef.current || activandoRef.current) return null;
    generandoDemoRef.current = true;
    setGenerandoDemo(true);
    setErrorAccion(null);
    try {
      const resultado = await invoke("generar_licencia_demo");
      if (resultado?.activa) {
        setEstado(resultado);
        setErrorEstado(null);
      } else {
        setErrorAccion(resultado?.error ? tr(resultado.error) : t("Error desconocido al generar la prueba"));
      }
      return resultado;
    } catch (e) {
      registrarErrorApp("licencia/demo", String(e));
      setErrorAccion(t("Error al generar la prueba: {err}", { err: String(e) }));
      return null;
    } finally {
      generandoDemoRef.current = false;
      setGenerandoDemo(false);
    }
  }, [t, tr]);

  return {
    estado,
    fingerprint,
    cargando,
    activando,
    generandoDemo,
    error,
    errorEstado,
    errorFingerprint,
    rutaSeleccionada,
    cargarEstado,
    cargarFingerprint,
    seleccionarArchivo,
    activar,
    generarDemo,
  };
}
