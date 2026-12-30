import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Clock,
  Gift,
  LayoutDashboard,
  RefreshCw,
  Settings,
  ShieldAlert,
  Users,
} from "lucide-react";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import {
  Button,
  EmptyState,
  PageHeader,
  SectionCard,
} from "../../components/ui";
import { useVygConfig } from "./VygConfigContext";
import { tieneMiniseccion } from "./permisos";
import { esErrorSesionVyg } from "./utils";
import VygClientesTab from "./components/VygClientesTab";
import VygPorVencerTab from "./components/VygPorVencerTab";
import VygPanelDueno from "./components/VygPanelDueno";
import VygConfigModulo from "./components/VygConfigModulo";

function VygSpinner() {
  return (
    <div className="flex justify-center py-16">
      <div className="animate-spin rounded-full h-8 w-8 border-b-2 border-primary-500" />
    </div>
  );
}

export default function VuelveYGana() {
  const { t } = useLang();
  const { usuario, autenticado } = useAuth();
  const { config, moduloActivo, cargando: cargandoConfig, recargarConfig } = useVygConfig();

  const [sesionDueno, setSesionDueno] = useState(null);
  const [verificandoSesion, setVerificandoSesion] = useState(
    () => Boolean(autenticado && usuario?.id)
  );
  const [errorSesion, setErrorSesion] = useState("");
  const [minisecciones, setMinisecciones] = useState(null);
  const [reintentoSesion, setReintentoSesion] = useState(0);
  const [tabActiva, setTabActiva] = useState("clientes");

  const [clientes, setClientes] = useState([]);
  const [cargandoClientes, setCargandoClientes] = useState(false);
  const [errorClientes, setErrorClientes] = useState("");

  const [porVencer, setPorVencer] = useState([]);
  const [cargandoPorVencer, setCargandoPorVencer] = useState(false);
  const [errorPorVencer, setErrorPorVencer] = useState("");

  // La sesión de Vuelve y gana la inicia cualquier usuario activo con acceso
  // a la página (el backend lo valida por permiso de página o gerencia).
  useEffect(() => {
    if (!autenticado || !usuario?.id) {
      setSesionDueno(null);
      setMinisecciones(null);
      setErrorSesion("");
      setVerificandoSesion(false);
      return;
    }
    let vivo = true;
    setSesionDueno(null);
    setMinisecciones(null);
    setErrorSesion("");
    setVerificandoSesion(true);
    (async () => {
      try {
        const ses = await invoke("vyg_iniciar_sesion_dueno", {
          usuarioId: usuario.id,
        });
        if (!vivo) return;
        if (!ses) {
          setSesionDueno(null);
          setMinisecciones(null);
          return;
        }
        setSesionDueno(ses);
        const mins = await invoke("vyg_obtener_minisecciones_usuario", {
          usuarioId: usuario.id,
        });
        if (!vivo) return;
        setMinisecciones(Array.isArray(mins) ? mins : []);
      } catch (e) {
        if (!vivo) return;
        setSesionDueno(null);
        setMinisecciones(null);
        setErrorSesion(String(e?.message || e));
      } finally {
        if (vivo) setVerificandoSesion(false);
      }
    })();
    return () => {
      vivo = false;
    };
  }, [autenticado, usuario?.id, reintentoSesion]);

  const manejarSesionInvalida = useCallback(() => {
    // La sesión dejó de ser válida: se limpia el estado y se reintenta
    // iniciarla para volver a leer permisos y minisecciones efectivas.
    setSesionDueno(null);
    setMinisecciones(null);
    setErrorSesion("");
    setVerificandoSesion(true);
    setReintentoSesion((n) => n + 1);
  }, []);

  const cargarClientes = useCallback(async () => {
    if (!tieneMiniseccion(minisecciones, "clientes")) return;
    setCargandoClientes(true);
    setErrorClientes("");
    try {
      const lista = await invoke("vyg_listar_clientes", {});
      setClientes(Array.isArray(lista) ? lista : []);
    } catch (e) {
      const msg = String(e?.message || e);
      if (esErrorSesionVyg(msg)) {
        setErrorClientes("");
        manejarSesionInvalida();
        return;
      }
      setErrorClientes(msg);
    } finally {
      setCargandoClientes(false);
    }
  }, [minisecciones, manejarSesionInvalida]);

  const cargarPorVencer = useCallback(async () => {
    if (!tieneMiniseccion(minisecciones, "por_vencer")) return;
    setCargandoPorVencer(true);
    setErrorPorVencer("");
    try {
      const lista = await invoke("vyg_listar_clientes_por_vencer", {});
      setPorVencer(Array.isArray(lista) ? lista : []);
    } catch (e) {
      const msg = String(e?.message || e);
      if (esErrorSesionVyg(msg)) {
        setErrorPorVencer("");
        manejarSesionInvalida();
        return;
      }
      setErrorPorVencer(msg);
    } finally {
      setCargandoPorVencer(false);
    }
  }, [minisecciones, manejarSesionInvalida]);

  const recargarOperativos = useCallback(() => {
    if (tieneMiniseccion(minisecciones, "clientes")) cargarClientes();
    if (tieneMiniseccion(minisecciones, "por_vencer")) cargarPorVencer();
  }, [minisecciones, cargarClientes, cargarPorVencer]);

  const tieneClientes = tieneMiniseccion(minisecciones, "clientes");
  const tienePorVencer = tieneMiniseccion(minisecciones, "por_vencer");
  const tienePanel = tieneMiniseccion(minisecciones, "panel");

  const puedeOperar =
    autenticado &&
    moduloActivo &&
    !verificandoSesion &&
    !!sesionDueno &&
    Array.isArray(minisecciones);

  useEffect(() => {
    const cargarC = puedeOperar && tieneClientes;
    const cargarP = puedeOperar && tienePorVencer;
    if (!cargarC) {
      setClientes([]);
      setErrorClientes("");
    }
    if (!cargarP) {
      setPorVencer([]);
      setErrorPorVencer("");
    }
    if (cargarC) cargarClientes();
    if (cargarP) cargarPorVencer();
  }, [puedeOperar, tieneClientes, tienePorVencer, cargarClientes, cargarPorVencer]);

  useEffect(() => {
    if (!Array.isArray(minisecciones)) return;
    const disponibles = [];
    if (tieneMiniseccion(minisecciones, "clientes")) disponibles.push("clientes");
    if (tieneMiniseccion(minisecciones, "por_vencer")) disponibles.push("porVencer");
    if (tieneMiniseccion(minisecciones, "panel")) disponibles.push("panel");
    if (disponibles.length === 0) {
      if (tabActiva !== null) setTabActiva(null);
      return;
    }
    if (!disponibles.includes(tabActiva)) {
      setTabActiva(disponibles[0]);
    }
  }, [minisecciones, tabActiva]);

  const titulo = String(config?.nombre || "").trim() || t("Vuelve y gana");

  const tabs = [];
  if (tieneClientes) {
    tabs.push({ key: "clientes", label: "Clientes", icon: Users });
  }
  if (tienePorVencer) {
    tabs.push({ key: "porVencer", label: "Por vencer", icon: Clock });
  }
  if (tienePanel) {
    tabs.push({ key: "panel", label: "Panel del dueño", icon: LayoutDashboard });
  }

  const estadoSinAcceso = (mensaje) => (
    <SectionCard title={t("Sin acceso")} icon={ShieldAlert}>
      <EmptyState
        icon={ShieldAlert}
        title={t("Sin acceso")}
        message={mensaje}
      />
    </SectionCard>
  );

  let contenido = null;

  if (!autenticado) {
    contenido = estadoSinAcceso(t("No tienes acceso a Vuelve y gana."));
  } else if (verificandoSesion) {
    contenido = <VygSpinner />;
  } else if (errorSesion || !sesionDueno) {
    contenido = estadoSinAcceso(errorSesion || t("No tienes acceso a Vuelve y gana."));
  } else if (!Array.isArray(minisecciones)) {
    contenido = <VygSpinner />;
  } else if (cargandoConfig && !config) {
    contenido = <VygSpinner />;
  } else if (!moduloActivo) {
    if (tienePanel) {
      contenido = (
        <div className="space-y-4">
          <div className="rounded-2xl border border-warning-500/30 bg-warning-500/10 px-4 py-4 flex items-start gap-3">
            <AlertTriangle className="w-5 h-5 text-warning-400 shrink-0 mt-0.5" />
            <div className="min-w-0">
              <p className="text-sm font-semibold text-warning-300">{t("Módulo desactivado")}</p>
              <p className="text-xs text-surface-400 mt-1">
                {t("El módulo está desactivado. Actívalo para usar clientes, canjes y el panel.")}
              </p>
            </div>
          </div>
          {config ? (
            <VygConfigModulo config={config} onSesionInvalida={manejarSesionInvalida} />
          ) : (
            <SectionCard title={t("Configuración del módulo")} icon={Settings}>
              <div className="text-center space-y-4 py-6">
                <p className="text-sm text-surface-400">
                  {t("No se pudo cargar la configuración del módulo.")}
                </p>
                <Button
                  variant="outline"
                  icon={RefreshCw}
                  onClick={recargarConfig}
                  isLoading={cargandoConfig}
                  disabled={cargandoConfig}
                >
                  {t("Reintentar")}
                </Button>
              </div>
            </SectionCard>
          )}
        </div>
      );
    } else {
      contenido = (
        <SectionCard title={t("Módulo desactivado")} icon={AlertTriangle}>
          <EmptyState
            icon={AlertTriangle}
            title={t("Módulo desactivado")}
            message={t("El módulo está desactivado. Actívalo para usar clientes, canjes y el panel.")}
          />
        </SectionCard>
      );
    }
  } else if (tabs.length === 0) {
    contenido = (
      <SectionCard title={titulo} icon={Gift}>
        <EmptyState
          icon={ShieldAlert}
          title={t("Sin acceso")}
          message={t("No hay minisecciones disponibles.")}
        />
      </SectionCard>
    );
  } else {
    contenido = (
      <div className="space-y-4">
        <div className="flex gap-2 overflow-x-auto pb-2 shrink-0 border-b border-surface-700">
          {tabs.map((tab) => (
            <Button
              key={tab.key}
              variant={tabActiva === tab.key ? "primary" : "ghost"}
              size="sm"
              icon={tab.icon}
              onClick={() => setTabActiva(tab.key)}
              className="whitespace-nowrap"
            >
              {t(tab.label)}
              {tab.key === "porVencer" && porVencer.length > 0 && (
                <span className="ml-1 inline-flex items-center justify-center min-w-5 h-5 px-1.5 rounded-full bg-warning-500/20 text-warning-400 text-[11px] font-bold">
                  {porVencer.length}
                </span>
              )}
            </Button>
          ))}
        </div>

        {tabActiva === "clientes" && tieneClientes && (
          <VygClientesTab
            clientes={clientes}
            cargando={cargandoClientes}
            error={errorClientes}
            onRecargar={cargarClientes}
            puedeCorregir={tienePanel}
            puedeGestionarClientes={tienePanel}
            puedeCanjear={tieneClientes}
            onDatosCambiados={recargarOperativos}
            onSesionInvalida={manejarSesionInvalida}
          />
        )}

        {tabActiva === "porVencer" && tienePorVencer && (
          <VygPorVencerTab
            clientes={porVencer}
            cargando={cargandoPorVencer}
            error={errorPorVencer}
            onRecargar={cargarPorVencer}
          />
        )}

        {tabActiva === "panel" && tienePanel && (
          <VygPanelDueno
            sesionDueno={sesionDueno}
            onPorVencerActualizado={setPorVencer}
            onSesionInvalida={manejarSesionInvalida}
          />
        )}
      </div>
    );
  }

  return (
    <div className="space-y-6">
      <PageHeader
        icon={Gift}
        title={titulo}
        subtitle={t("Puntos por compras, premios y avisos de vencimiento")}
      />
      {contenido}
    </div>
  );
}
