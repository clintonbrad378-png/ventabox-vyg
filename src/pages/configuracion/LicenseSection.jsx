import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { KeyRound, RefreshCw, FlaskConical, Fingerprint, Copy, QrCode, AlertCircle } from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard, Badge } from "../../components/ui";
import { registrarErrorApp } from "../../utils/errorLog";

function diasTexto(dias, t) {
  if (dias === null || dias === undefined) return "—";
  if (dias === 0) return t("Vence hoy");
  if (dias === 1) return t("1 día");
  return t("{n} días", { n: dias });
}

export default function LicenseSection() {
  const { t } = useLang();
  const { success, error, warning, info } = useToast();
  const [estado, setEstado] = useState(null);
  const [estadoCajas, setEstadoCajas] = useState(null);
  const [cargando, setCargando] = useState(true);
  const [renovando, setRenovando] = useState(false);
  const [generandoDemo, setGenerandoDemo] = useState(false);
  const [fingerprint, setFingerprint] = useState("");
  const [erroresRecientes, setErroresRecientes] = useState([]);

  // Cupo de cajas de la licencia. Solo tiene sentido con licencia activa: si
  // está vencida o es inválida el comando falla y se deja en null sin avisar.
  const consultarCajas = useCallback(async () => {
    try {
      const cajas = await invoke("estado_cajas");
      setEstadoCajas(cajas);
      return cajas;
    } catch {
      setEstadoCajas(null);
      return null;
    }
  }, []);

  const cargarErrores = useCallback(async () => {
    // Registro persistente de errores (errores.log): se muestra para que
    // cualquier rechazo quede visible también desde la propia app.
    try {
      setErroresRecientes(await invoke("obtener_errores_recientes", { limite: 15 }));
    } catch {
      setErroresRecientes([]);
    }
  }, []);

  const cargar = useCallback(async () => {
    try {
      const estadoActual = await invoke("obtener_estado_licencia");
      setEstado(estadoActual);
      if (estadoActual?.activa) {
        await consultarCajas();
      } else {
        setEstadoCajas(null);
      }
    } catch (e) {
      registrarErrorApp("licencia-config", String(e));
      error(String(e));
      setEstadoCajas(null);
    } finally {
      setCargando(false);
    }
    await cargarErrores();
  }, [error, consultarCajas, cargarErrores]);

  useEffect(() => {
    cargar();
  }, [cargar]);

  useEffect(() => {
    invoke("obtener_fingerprint")
      .then((fp) => setFingerprint(fp))
      .catch(() => {});
  }, []);

  const handleRenovar = async () => {
    setRenovando(true);
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: t("Licencia"), extensions: ["lic"] }],
      });
      if (!selected) return;

      const resultado = await invoke("activar_licencia", { ruta: selected });
      if (resultado.activa) {
        success(t("Licencia renovada. Vence el {fecha}.", { fecha: resultado.expira }));
        setEstado(resultado);
        // Reconsulta el cupo: si la licencia nueva tiene menos cajas, avisar
        // cuántas quedaron bloqueadas (sus datos no se borran).
        const cajas = await consultarCajas();
        if (cajas?.legacy) {
          info(t("Licencia legacy activada: sin límite de cajas."));
        } else if ((cajas?.bloqueadas_licencia || 0) > 0) {
          warning(
            t("Quedaron {n} caja(s) bloqueada(s) por el cupo de cajas de la licencia. Sus datos se conservan: elige «Mantener activa» en «Puntos de venta por WiFi» o solicita una licencia con más cajas extra.", { n: cajas.bloqueadas_licencia }),
            8000
          );
        }
        // El cupo ya se reconsultó arriba; solo faltan los errores recientes.
        cargarErrores();
      } else {
        error(resultado.error || t("Error desconocido al activar la licencia"));
      }
    } catch (e) {
      registrarErrorApp("licencia-config", String(e));
      error(t("Error al seleccionar archivo: {err}", { err: String(e) }));
    } finally {
      setRenovando(false);
    }
  };

  const handleDemo = async () => {
    setGenerandoDemo(true);
    try {
      const resultado = await invoke("generar_licencia_demo");
      if (resultado.activa) {
        success(t("Prueba activada por 7 días. Vence el {fecha}.", { fecha: resultado.expira }));
        setEstado(resultado);
        const cajas = await consultarCajas();
        if ((cajas?.bloqueadas_licencia || 0) > 0) {
          warning(
            t("La prueba es Plan Básico con 0 cajas extra: quedaron {n} caja(s) bloqueada(s) por cupo. Sus datos se conservan: elige «Mantener activa» en «Puntos de venta por WiFi» o solicita una licencia con más cajas extra.", { n: cajas.bloqueadas_licencia }),
            8000
          );
        }
        // El cupo ya se reconsultó arriba; solo faltan los errores recientes.
        cargarErrores();
      } else {
        error(resultado.error || t("Error desconocido al generar la prueba"));
      }
    } catch (e) {
      registrarErrorApp("licencia-config/demo", String(e));
      error(t("Error al generar la prueba: {err}", { err: String(e) }));
    } finally {
      setGenerandoDemo(false);
    }
  };

  const activa = !!estado?.activa;
  const esDemo = !!estado?.es_demo;
  const mostrarDemo = !cargando && !!estado?.demo_disponible && !(activa && !esDemo);

  return (
    <SectionCard
      title={t("Licencia")}
      icon={KeyRound}
      action={
        activa ? (
          <Badge variant={esDemo ? "warning" : "success"}>
            {esDemo ? t("Prueba") : t("Activa")}
          </Badge>
        ) : (
          <Badge variant="danger">{t("Sin licencia")}</Badge>
        )
      }
    >
      {cargando || !estado ? (
        <div className="flex items-center gap-2 text-sm text-surface-400">
          <div className="animate-spin rounded-full h-4 w-4 border-b-2 border-primary-500" />
          {t("Cargando estado de la licencia...")}
        </div>
      ) : (
        <div className="space-y-4">
          {activa && (
            <div className="flex items-end gap-2">
              <span className="text-4xl font-bold text-surface-50">
                {estado.dias_restantes ?? "—"}
              </span>
              <span className="text-sm text-surface-400 pb-1.5">
                {diasTexto(estado.dias_restantes, t)} {t("restantes")}
              </span>
            </div>
          )}

          <dl className="grid grid-cols-2 gap-3 text-sm">
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Cliente")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5 truncate">
                {estado.cliente ?? "—"}
              </dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Tipo")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">
                {esDemo ? t("Prueba 7 días") : t("Completa")}
              </dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3 col-span-2">
              <dt className="text-xs text-surface-500">{t("Plan")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">
                {esDemo ? t("Prueba") : estado.es_pro ? t("Plan Pro") : t("Plan Básico")}
                {estadoCajas && (
                  <div className="mt-1 space-y-0.5 text-xs font-normal text-surface-400">
                    {estadoCajas.legacy ? (
                      <p>{t("Cajas: sin límite (licencia legacy)")}</p>
                    ) : (
                      <>
                        <p>
                          {t("Cajas extra: {n} · Total: {total} cajas (PC + {m} móvil(es))", {
                            n: estadoCajas.cajas_extra ?? 0,
                            total: estadoCajas.total_permitido ?? 0,
                            m: estadoCajas.moviles_permitidos ?? 0,
                          })}
                        </p>
                        <p>
                          {t("Usadas: {u} · Disponibles: {d} · Bloqueadas por licencia: {b}", {
                            u: estadoCajas.usadas,
                            d: estadoCajas.disponibles ?? 0,
                            b: estadoCajas.bloqueadas_licencia,
                          })}
                        </p>
                      </>
                    )}
                  </div>
                )}
                <p className="mt-1 text-[11px] font-normal text-surface-500">
                  {esDemo
                    ? t("La prueba usa el Plan Básico con 0 cajas extra (PC + 1 móvil). Las cajas extra aplican al Plan Básico y al Plan Pro.")
                    : t("Las cajas extra de la licencia aplican al Plan Básico y al Plan Pro.")}
                </p>
              </dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Emitida")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">{estado.emitida ?? "—"}</dd>
            </div>
            <div className="bg-surface-800/50 rounded-lg p-3">
              <dt className="text-xs text-surface-500">{t("Vence")}</dt>
              <dd className="text-surface-100 font-medium mt-0.5">{estado.expira ?? "—"}</dd>
            </div>
          </dl>

          {(estadoCajas?.bloqueadas_licencia || 0) > 0 && (
            <div className="rounded-lg border border-warning-500/30 bg-warning-500/5 p-3 text-sm text-warning-500">
              {t(
                "Hay {n} caja(s) bloqueada(s) por el límite de cajas de la licencia. No se borraron sus datos ni su historial. Puedes elegir cuál mantener activa en «Puntos de venta por WiFi» o solicitar una licencia con mayor cajas_extra (o una nueva licencia) para reactivarlas.",
                { n: estadoCajas.bloqueadas_licencia }
              )}
            </div>
          )}

          {estado.error && !activa && (
            <p className="text-xs text-danger-400">{estado.error}</p>
          )}

          <div className="rounded-lg bg-surface-800/50 p-3">
            <p className="flex items-center gap-1.5 text-xs font-medium text-surface-300">
              <AlertCircle className="h-3.5 w-3.5" />
              {t("Errores registrados en este equipo")}
            </p>
            {erroresRecientes.length > 0 ? (
              <ul className="mt-2 space-y-1">
                {erroresRecientes.map((linea, i) => (
                  <li key={i} className="break-all font-mono text-[11px] leading-snug text-danger-400/90">
                    {linea}
                  </li>
                ))}
              </ul>
            ) : (
              <p className="mt-1 text-xs text-surface-500">{t("Sin errores registrados")}</p>
            )}
            <p className="mt-2 text-[11px] text-surface-500">
              {t("Los errores se guardan automáticamente en el registro de la aplicación (errores.log).")}
            </p>
          </div>

          <div className="flex items-start gap-3 p-3 bg-surface-800/50 rounded-lg">
            <Fingerprint className="w-5 h-5 text-surface-400 mt-0.5 shrink-0" />
            <div className="min-w-0">
              <p className="text-sm font-medium text-surface-300">{t("Identificador del equipo")}</p>
              <p className="text-xs font-mono text-surface-500 break-all mt-1 select-all">
                {fingerprint || t("No disponible")}
              </p>
              <p className="text-xs text-surface-500 mt-2">
                {t("Envía este identificador al desarrollador para generar tu licencia.")}
              </p>
            </div>
          </div>

          {fingerprint && (
            <div className="flex flex-col items-center gap-3 p-4 bg-surface-800/30 rounded-lg border border-surface-700/50">
              <QrCode className="w-5 h-5 text-surface-400" />
              <div className="bg-white p-2 rounded-lg">
                <QRCodeCanvas value={fingerprint} size={160} level="M" />
              </div>
              <p className="text-xs text-surface-500 text-center">
                {t("Escanea este código QR desde tu celular para copiar el identificador")}
              </p>
              <button
                onClick={() => {
                  navigator.clipboard.writeText(fingerprint).then(() => {
                    const btn = document.getElementById("copy-fp-settings-btn");
                    if (btn) {
                      btn.textContent = t("Copiado!");
                      setTimeout(() => { btn.textContent = t("Copiar identificador"); }, 2000);
                    }
                  }).catch(() => {});
                }}
                id="copy-fp-settings-btn"
                className="flex items-center gap-2 px-4 py-2 bg-surface-800 hover:bg-surface-700 text-surface-300 hover:text-surface-100 text-sm font-medium rounded-lg transition-colors border border-surface-600"
              >
                <Copy className="w-4 h-4" />
                {t("Copiar identificador")}
              </button>
            </div>
          )}

          <div className="flex flex-wrap gap-3">
            <Button
              icon={RefreshCw}
              variant="primary"
              onClick={handleRenovar}
              isLoading={renovando}
            >
              {activa ? t("Renovar licencia") : t("Cargar licencia")}
            </Button>
            {mostrarDemo && (
              <Button
                icon={FlaskConical}
                variant="secondary"
                onClick={handleDemo}
                isLoading={generandoDemo}
              >
                {t("Activar prueba 7 días")}
              </Button>
            )}
          </div>

          <p className="text-xs text-surface-500">
            {mostrarDemo
              ? t("La prueba es automática, dura 7 días y solo puede usarse una vez por equipo. Para renovar, carga el archivo .lic que te envíe el desarrollador: reemplaza la vigencia anterior.")
              : t("Para renovar, carga el archivo .lic que te envíe el desarrollador: reemplaza la vigencia anterior.")}
          </p>
        </div>
      )}
    </SectionCard>
  );
}
