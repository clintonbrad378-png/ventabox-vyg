import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Download, Upload, Save, Trash2, RefreshCw, Clock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard, Badge, Input, ConfirmDialog } from "../../components/ui";
import { Table, TableHeader, TableBody, TableRow, TableHead as Th, TableCell as Td } from "../../components/ui/Table";

function formatoTamano(bytes) {
  if (!bytes) return "0 KB";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  return `${(bytes / 1024).toFixed(1)} KB`;
}

export default function BackupSection({ onRestored }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [backingUp, setBackingUp] = useState(false);
  const [restoring, setRestoring] = useState(false);

  const [config, setConfig] = useState({
    activo: false,
    intervalo_horas: 24,
    retencion: 7,
    ultimo_respaldo: null,
  });
  const [respaldos, setRespaldos] = useState([]);
  const [cargandoAuto, setCargandoAuto] = useState(true);
  const [guardandoConfig, setGuardandoConfig] = useState(false);
  const [creandoAuto, setCreandoAuto] = useState(false);
  const [porRestaurar, setPorRestaurar] = useState(null);
  const [porEliminar, setPorEliminar] = useState(null);
  const [procesando, setProcesando] = useState(false);

  const cargarAuto = useCallback(async () => {
    setCargandoAuto(true);
    try {
      const [cfg, lista] = await Promise.all([
        invoke("obtener_config_respaldo_auto"),
        invoke("listar_respaldos_auto").catch(() => []),
      ]);
      if (cfg) setConfig(cfg);
      setRespaldos(lista || []);
    } catch (e) {
      error(String(e));
    } finally {
      setCargandoAuto(false);
    }
  }, [error]);

  useEffect(() => { cargarAuto(); }, [cargarAuto]);

  async function guardarConfig() {
    setGuardandoConfig(true);
    try {
      const res = await invoke("guardar_config_respaldo_auto", {
        config: {
          activo: !!config.activo,
          intervalo_horas: parseInt(config.intervalo_horas, 10) || 24,
          retencion: parseInt(config.retencion, 10) || 7,
        },
      });
      if (res) setConfig(res);
      success(t("Configuración de respaldo guardada"));
    } catch (e) {
      error(String(e));
    } finally {
      setGuardandoConfig(false);
    }
  }

  async function crearAutoAhora() {
    setCreandoAuto(true);
    try {
      const path = await invoke("crear_respaldo_auto_ahora");
      success(t("Respaldo creado: {ruta}", { ruta: path }));
      await cargarAuto();
    } catch (e) {
      error(String(e));
    } finally {
      setCreandoAuto(false);
    }
  }

  async function ejecutarRestaurar() {
    if (!porRestaurar) return;
    setProcesando(true);
    try {
      const msg = await invoke("restaurar_respaldo_auto", { nombre: porRestaurar });
      success(msg);
      setPorRestaurar(null);
      onRestored?.();
      await cargarAuto();
    } catch (e) {
      error(String(e));
    } finally {
      setProcesando(false);
    }
  }

  async function ejecutarEliminar() {
    if (!porEliminar) return;
    setProcesando(true);
    try {
      await invoke("eliminar_respaldo_auto", { nombre: porEliminar });
      success(t("Respaldo eliminado"));
      setPorEliminar(null);
      await cargarAuto();
    } catch (e) {
      error(String(e));
    } finally {
      setProcesando(false);
    }
  }

  return (
    <>
      <SectionCard title={t("Respaldo de Base de Datos")} icon={Download}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Exporta una copia de seguridad de todos tus datos o restaura desde un archivo previo.")}
          </p>
          <div className="flex flex-wrap gap-3">
            <Button
              icon={Download}
              variant="primary"
              onClick={async () => {
                setBackingUp(true);
                try {
                  const path = await invoke("crear_respaldo");
                  success(t("Respaldo creado: {ruta}", { ruta: path }));
                } catch (e) {
                  error(String(e));
                } finally {
                  setBackingUp(false);
                }
              }}
              isLoading={backingUp}
            >
              {t("Crear Respaldo")}
            </Button>
            <Button
              icon={Upload}
              variant="danger"
              onClick={async () => {
                setRestoring(true);
                try {
                  const msg = await invoke("restaurar_respaldo");
                  success(msg);
                  onRestored?.();
                } catch (e) {
                  error(String(e));
                } finally {
                  setRestoring(false);
                }
              }}
              isLoading={restoring}
            >
              {t("Restaurar Respaldo")}
            </Button>
          </div>
          <p className="text-xs text-surface-500">
            {t("La restauración reemplazará todos los datos actuales con los del archivo seleccionado.")}
          </p>

          <div className="border-t border-surface-700 pt-4 space-y-4">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div>
                <h4 className="text-sm font-semibold text-surface-100">{t("Respaldo automático")}</h4>
                <p className="text-xs text-surface-500">
                  {t("Copia la base de datos periódicamente en esta computadora y rota las copias viejas.")}
                </p>
              </div>
              <Badge variant={config.activo ? "success" : "secondary"} size="sm">
                {config.activo ? t("Activo") : t("Inactivo")}
              </Badge>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-4 gap-3 items-end">
              <label className="flex items-center gap-2 cursor-pointer h-[42px] px-3 rounded-xl border border-surface-600 bg-surface-900/50">
                <input
                  type="checkbox"
                  checked={!!config.activo}
                  onChange={(e) => setConfig({ ...config, activo: e.target.checked })}
                  className="accent-primary-500 w-4 h-4"
                />
                <span className="text-sm text-surface-200">{t("Activar")}</span>
              </label>
              <Input
                label={t("Cada (horas)")}
                type="number"
                min="1"
                max="168"
                value={config.intervalo_horas}
                onChange={(e) => setConfig({ ...config, intervalo_horas: e.target.value })}
              />
              <Input
                label={t("Copias a conservar")}
                type="number"
                min="1"
                max="60"
                value={config.retencion}
                onChange={(e) => setConfig({ ...config, retencion: e.target.value })}
              />
              <Button variant="primary" icon={Save} onClick={guardarConfig} isLoading={guardandoConfig}>
                {t("Guardar")}
              </Button>
            </div>

            <div className="flex items-center justify-between gap-2 flex-wrap">
              <p className="text-xs text-surface-500 flex items-center gap-1">
                <Clock size={12} />
                {config.ultimo_respaldo
                  ? t("Último respaldo: {fecha}", { fecha: config.ultimo_respaldo })
                  : t("Aún no se ha creado un respaldo automático")}
              </p>
              <div className="flex gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  icon={RefreshCw}
                  onClick={cargarAuto}
                  disabled={cargandoAuto}
                >
                  {t("Actualizar")}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  icon={Download}
                  onClick={crearAutoAhora}
                  isLoading={creandoAuto}
                >
                  {t("Respaldar ahora")}
                </Button>
              </div>
            </div>

            {cargandoAuto ? (
              <p className="text-sm text-surface-500">…</p>
            ) : respaldos.length === 0 ? (
              <p className="text-sm text-surface-500">{t("Todavía no hay respaldos automáticos.")}</p>
            ) : (
              <div className="overflow-x-auto">
                <Table>
                  <TableHeader>
                    <TableRow>
                      <Th className="text-left">{t("Archivo")}</Th>
                      <Th className="text-left">{t("Fecha")}</Th>
                      <Th className="text-right">{t("Tamaño")}</Th>
                      <Th className="text-right">{t("Acciones")}</Th>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {respaldos.map((r) => (
                      <TableRow key={r.nombre}>
                        <Td className="text-surface-200 font-mono text-xs break-all">{r.nombre}</Td>
                        <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{r.modificado}</Td>
                        <Td className="text-right text-surface-300 font-mono text-xs whitespace-nowrap">{formatoTamano(r.tamano)}</Td>
                        <Td className="text-right">
                          <div className="flex justify-end gap-1">
                            <Button
                              variant="outline"
                              size="sm"
                              icon={Upload}
                              onClick={() => setPorRestaurar(r.nombre)}
                            >
                              {t("Restaurar")}
                            </Button>
                            <Button
                              variant="ghost"
                              size="sm"
                              icon={Trash2}
                              onClick={() => setPorEliminar(r.nombre)}
                              className="text-danger-500"
                              title={t("Eliminar")}
                            >
                              {""}
                            </Button>
                          </div>
                        </Td>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </div>
            )}
            <p className="text-xs text-surface-500">
              {t("Los respaldos automáticos se guardan en la carpeta de datos de la aplicación (subcarpeta backups).")}
            </p>
          </div>
        </div>
      </SectionCard>

      <ConfirmDialog
        isOpen={!!porRestaurar}
        onClose={() => { if (!procesando) setPorRestaurar(null); }}
        onConfirm={ejecutarRestaurar}
        title={t("Restaurar respaldo automático")}
        message={
          porRestaurar
            ? t("¿Restaurar el respaldo {archivo}? Se reemplazarán todos los datos actuales (se guarda una copia previa automáticamente).", { archivo: porRestaurar })
            : ""
        }
        confirmText={t("Restaurar")}
        variant="warning"
        isLoading={procesando}
      />
      <ConfirmDialog
        isOpen={!!porEliminar}
        onClose={() => { if (!procesando) setPorEliminar(null); }}
        onConfirm={ejecutarEliminar}
        title={t("Eliminar respaldo")}
        message={porEliminar ? t("¿Eliminar el archivo {archivo}? Esta acción no se puede deshacer.", { archivo: porEliminar }) : ""}
        confirmText={t("Eliminar")}
        variant="danger"
        isLoading={procesando}
      />
    </>
  );
}
