import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  AlertTriangle,
  Clock,
  Gift,
  LayoutDashboard,
  RefreshCw,
  Settings,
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
  const { usuario, esGerente, autenticado } = useAuth();
  const { config, moduloActivo, cargando: cargandoConfig, recargarConfig } = useVygConfig();

  const [sesionDueno, setSesionDueno] = useState(null);
  const [verificandoSesion, setVerificandoSesion] = useState(
    () => Boolean(esGerente && autenticado)
  );
  const [tabActiva, setTabActiva] = useState("clientes");

  const [clientes, setClientes] = useState([]);
  const [cargandoClientes, setCargandoClientes] = useState(false);
  const [errorClientes, setErrorClientes] = useState("");

  const [porVencer, setPorVencer] = useState([]);
  const [cargandoPorVencer, setCargandoPorVencer] = useState(false);
  const [errorPorVencer, setErrorPorVencer] = useState("");

  // Los gerentes inician sesión de dueño automáticamente al entrar; los no
  // gerentes nunca tienen sesión de dueño.
  useEffect(() => {
    if (!esGerente || !autenticado || !usuario?.id) {
      setSesionDueno(null);
      setVerificandoSesion(false);
      return;
    }
    let vivo = true;
    setVerificandoSesion(true);
    (async () => {
      try {
        const ses = await invoke("vyg_iniciar_sesion_dueno", {
          usuarioId: usuario.id,
        });
        if (!vivo) return;
        setSesionDueno(ses || null);
      } catch (_) {
        if (vivo) setSesionDueno(null);
      } finally {
        if (vivo) setVerificandoSesion(false);
      }
    })();
    return () => {
      vivo = false;
    };
  }, [esGerente, autenticado, usuario?.id]);

  const manejarSesionInvalida = useCallback(() => {
    setSesionDueno(null);
    setTabActiva("clientes");
  }, []);

  const cargarClientes = useCallback(async () => {
    setCargandoClientes(true);
    setErrorClientes("");
    try {
      const lista = await invoke("vyg_listar_clientes", {});
      setClientes(Array.isArray(lista) ? lista : []);
    } catch (e) {
      setErrorClientes(String(e?.message || e));
    } finally {
      setCargandoClientes(false);
    }
  }, []);

  const cargarPorVencer = useCallback(async () => {
    setCargandoPorVencer(true);
    setErrorPorVencer("");
    try {
      const lista = await invoke("vyg_listar_clientes_por_vencer", {});
      setPorVencer(Array.isArray(lista) ? lista : []);
    } catch (e) {
      setErrorPorVencer(String(e?.message || e));
    } finally {
      setCargandoPorVencer(false);
    }
  }, []);

  const recargarOperativos = useCallback(() => {
    cargarClientes();
    if (esGerente) cargarPorVencer();
  }, [esGerente, cargarClientes, cargarPorVencer]);

  const puedeOperar = autenticado && moduloActivo && !verificandoSesion;

  useEffect(() => {
    if (!puedeOperar) {
      setClientes([]);
      setPorVencer([]);
      setErrorClientes("");
      setErrorPorVencer("");
      return;
    }
    cargarClientes();
    if (esGerente) {
      cargarPorVencer();
    } else {
      setPorVencer([]);
      setErrorPorVencer("");
    }
  }, [puedeOperar, esGerente, cargarClientes, cargarPorVencer]);

  useEffect(() => {
    const tabValida =
      tabActiva === "clientes" ||
      (tabActiva === "porVencer" && esGerente) ||
      (tabActiva === "panel" && esGerente && sesionDueno);
    if (!tabValida) {
      setTabActiva("clientes");
    }
  }, [esGerente, sesionDueno, tabActiva]);

  const titulo = String(config?.nombre || "").trim() || t("Vuelve y gana");

  const tabs = [{ key: "clientes", label: "Clientes", icon: Users }];
  if (esGerente) {
    tabs.push({ key: "porVencer", label: "Por vencer", icon: Clock });
  }
  if (esGerente && sesionDueno) {
    tabs.push({ key: "panel", label: "Panel del dueño", icon: LayoutDashboard });
  }

  let contenido = null;

  if (esGerente && verificandoSesion) {
    contenido = <VygSpinner />;
  } else if (cargandoConfig && !config) {
    contenido = <VygSpinner />;
  } else if (!moduloActivo) {
    if (esGerente) {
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

        {tabActiva === "clientes" && (
          <VygClientesTab
            clientes={clientes}
            cargando={cargandoClientes}
            error={errorClientes}
            onRecargar={cargarClientes}
            puedeCorregir={esGerente && !!sesionDueno}
            onDatosCambiados={recargarOperativos}
            onSesionInvalida={manejarSesionInvalida}
          />
        )}

        {tabActiva === "porVencer" && (
          <VygPorVencerTab
            clientes={porVencer}
            cargando={cargandoPorVencer}
            error={errorPorVencer}
            onRecargar={cargarPorVencer}
          />
        )}

        {tabActiva === "panel" && esGerente && sesionDueno && (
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
