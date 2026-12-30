import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Gift } from "lucide-react";
import { useLang } from "../../../i18n";
import { useToast } from "../../../hooks/useToast";
import { useAuth } from "../../../context/AuthContext";
import { Button, Modal } from "../../../components/ui";
import {
  diasHastaVencimiento,
  etiquetaDiasRestantes,
  estaVencido,
  formatearCup,
  formatearFechaVyg,
  formatearPuntos,
  generarSolicitudId,
} from "../utils";

const JUSTIFICACION_MERMA_INICIAL = "Concurso Vuelve y Gana";

// Modal de canje reutilizable (también se usa en Ventas).
// Props:
//   isOpen, onClose, cliente (ClienteVyg), onCanjeado(resultado)
// Genera un `solicitudId` único por intento: no cambia al reintentar un error
// de validación; solo se renueva tras éxito o al cerrar/reabrir el modal.
export function VygCanjeModal({ isOpen, onClose, cliente, onCanjeado }) {
  const { t } = useLang();
  const { success, error: toastError } = useToast();
  const { usuario } = useAuth();

  const [premios, setPremios] = useState([]);
  const [cargandoPremios, setCargandoPremios] = useState(false);
  const [errorPremios, setErrorPremios] = useState("");
  const [seleccionado, setSeleccionado] = useState(null);
  const [enviando, setEnviando] = useState(false);
  const [errorCanje, setErrorCanje] = useState("");
  const solicitudIdRef = useRef(null);
  const [productos, setProductos] = useState([]);
  const [mermaProductoId, setMermaProductoId] = useState("");
  const [mermaCantidad, setMermaCantidad] = useState("");
  const [mermaTipoOrigen, setMermaTipoOrigen] = useState("general");
  const [mermaJustificacion, setMermaJustificacion] = useState(
    JUSTIFICACION_MERMA_INICIAL
  );

  const clienteId = cliente?.id ?? null;
  // Si no se pasa `isOpen`, el modal se muestra mientras haya cliente.
  // Así se puede reutilizar desde Ventas con solo `cliente` y `onCanjeado`.
  const abierto = isOpen === undefined ? !!cliente : !!isOpen;

  useEffect(() => {
    if (!abierto || clienteId === null) {
      solicitudIdRef.current = null;
      setSeleccionado(null);
      setErrorCanje("");
      setCargandoPremios(false);
      setMermaProductoId("");
      setMermaCantidad("");
      setMermaTipoOrigen("general");
      setMermaJustificacion(JUSTIFICACION_MERMA_INICIAL);
      return;
    }
    solicitudIdRef.current = generarSolicitudId();
    setSeleccionado(null);
    setErrorCanje("");
    setErrorPremios("");
    setPremios([]);
    setMermaProductoId("");
    setMermaCantidad("");
    setMermaTipoOrigen("general");
    setMermaJustificacion(JUSTIFICACION_MERMA_INICIAL);

    let vivo = true;
    setCargandoPremios(true);
    (async () => {
      try {
        const lista = await invoke("vyg_listar_premios");
        if (vivo) {
          setPremios(
            Array.isArray(lista) ? lista.filter((p) => p && p.activo) : []
          );
        }
      } catch (e) {
        if (vivo) setErrorPremios(String(e?.message || e));
      } finally {
        if (vivo) setCargandoPremios(false);
      }
    })();
    return () => {
      vivo = false;
    };
  }, [abierto, clienteId]);

  useEffect(() => {
    if (!abierto) return;
    let vivo = true;
    (async () => {
      try {
        const lista = await invoke("listar_productos");
        if (vivo) setProductos(Array.isArray(lista) ? lista : []);
      } catch (e) {
        if (vivo) setProductos([]);
      }
    })();
    return () => {
      vivo = false;
    };
  }, [abierto]);

  if (!cliente) return null;

  const saldo = Number(cliente.saldo_puntos) || 0;
  const vencido = cliente.vencen_en ? estaVencido(cliente.vencen_en) : false;
  const dias = cliente.vencen_en ? diasHastaVencimiento(cliente.vencen_en) : null;
  const elegibles = premios.filter((p) => Number(p.puntos) >= 100 && Number(p.puntos) <= saldo);
  const seleccion = premios.find((p) => p.id === seleccionado) || null;
  const mermaCompleta = mermaProductoId && Number(mermaCantidad) > 0 && mermaJustificacion.trim();
  const puedeConfirmar = !enviando && !!seleccion && !vencido && saldo >= 100 && mermaCompleta;

  async function confirmar() {
    if (!puedeConfirmar || !seleccion) return;
    if (!solicitudIdRef.current) solicitudIdRef.current = generarSolicitudId();
    const solicitudId = solicitudIdRef.current;
    setEnviando(true);
    setErrorCanje("");
    try {
      const res = await invoke("vyg_canjear", {
        clienteId: cliente.id,
        premioId: seleccion.id,
        solicitudId,
        usuario: usuario?.nombre || "sistema",
        mermaProductoId: Number(mermaProductoId) || null,
        mermaCantidad: Number(mermaCantidad) || null,
        mermaTipoOrigen: mermaTipoOrigen || null,
        mermaJustificacion: mermaJustificacion.trim() || null,
      });
      success(
        t("Canje registrado: {premio}. Saldo final: {saldo} puntos", {
          premio: res?.premio_nombre || seleccion.nombre,
          saldo: formatearPuntos(res?.saldo_final ?? 0),
        })
      );
      solicitudIdRef.current = generarSolicitudId();
      setSeleccionado(null);
      setMermaProductoId("");
      setMermaCantidad("");
      setMermaTipoOrigen("general");
      setMermaJustificacion(JUSTIFICACION_MERMA_INICIAL);
      if (onCanjeado) onCanjeado(res);
      if (onClose) onClose();
    } catch (e) {
      const msg = String(e?.message || e);
      setErrorCanje(msg);
      toastError(msg);
    } finally {
      setEnviando(false);
    }
  }

  const cerrar = () => {
    if (!enviando && onClose) onClose();
  };

  return (
    <Modal
      isOpen={abierto}
      onClose={cerrar}
      closeOnOverlayClick={!enviando}
      title={t("Canjear premio")}
      description={`${cliente.nombre} · ${cliente.telefono}`}
      size="md"
    >
      <div className="space-y-4">
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-3">
            <p className="text-xs text-surface-500">{t("Saldo disponible")}</p>
            <p className="text-2xl font-bold font-mono text-surface-50 tabular-nums">
              {formatearPuntos(saldo)}{" "}
              <span className="text-sm font-medium text-surface-400">{t("puntos")}</span>
            </p>
          </div>
          <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-3">
            <p className="text-xs text-surface-500">{t("Vencimiento")}</p>
            <p className="text-sm font-medium text-surface-100">
              {cliente.vencen_en ? formatearFechaVyg(cliente.vencen_en) : "—"}
            </p>
            {dias !== null && !vencido && dias >= 0 && dias <= 3 && (
              <p className="text-xs text-warning-400 mt-0.5">
                {etiquetaDiasRestantes(dias, t)}
              </p>
            )}
          </div>
        </div>

        {vencido && (
          <div className="rounded-xl border border-danger-500/30 bg-danger-500/10 px-4 py-3 text-xs text-danger-400">
            {t("Los puntos de este cliente están vencidos.")}
          </div>
        )}

        {!vencido && saldo < 100 && (
          <div className="rounded-xl border border-warning-500/30 bg-warning-500/10 px-4 py-3 text-xs text-warning-400">
            {t("Mínimo 100 puntos para canjear.")}
          </div>
        )}

        <div>
          <p className="text-xs font-medium text-surface-300 mb-1.5">
            {t("Premios disponibles")}
          </p>

          {cargandoPremios ? (
            <p className="text-sm text-surface-500 py-4 text-center">{t("Cargando...")}</p>
          ) : errorPremios ? (
            <div className="rounded-xl border border-danger-500/30 bg-danger-500/10 p-3 text-xs text-danger-400">
              {errorPremios}
            </div>
          ) : premios.length === 0 ? (
            <p className="text-sm text-surface-500 py-4 text-center flex items-center justify-center gap-2">
              <Gift size={16} /> {t("No hay premios activos.")}
            </p>
          ) : (
            <div className="space-y-2">
              {elegibles.length === 0 && (
                <p className="text-xs text-surface-500">
                  {t("No hay premios que puedas canjear con tu saldo actual.")}
                </p>
              )}
              {premios.map((p) => {
                const puntosPremio = Number(p.puntos) || 0;
                const elegible = puntosPremio >= 100 && puntosPremio <= saldo && !vencido;
                const activo = seleccionado === p.id;
                return (
                  <button
                    key={p.id}
                    type="button"
                    disabled={!elegible || enviando}
                    onClick={() => setSeleccionado(p.id)}
                    className={`w-full flex items-center justify-between gap-3 px-4 py-3 rounded-xl border text-left transition-colors ${
                      activo
                        ? "border-primary-500 bg-primary-500/10"
                        : "border-surface-700 bg-surface-800/40 hover:border-surface-500"
                    } ${!elegible ? "opacity-50 cursor-not-allowed" : ""}`}
                  >
                    <span className="min-w-0">
                      <span className="block text-sm font-semibold text-surface-100 truncate">
                        {p.nombre}
                      </span>
                      <span className="block text-xs text-surface-500">
                        {t("Costo máximo: {monto}", { monto: formatearCup(p.costo_maximo) })}
                      </span>
                    </span>
                    <span className="text-right shrink-0">
                      <span className="block text-sm font-bold font-mono text-primary-400">
                        {formatearPuntos(puntosPremio)} {t("puntos")}
                      </span>
                      {!elegible && (
                        <span className="block text-[11px] text-surface-500">
                          {t("Saldo insuficiente")}
                        </span>
                      )}
                    </span>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div className="rounded-xl border border-surface-700 bg-surface-800/50 p-4 space-y-3">
          <p className="text-xs font-medium text-surface-300 mb-1.5">
            {t("Merma de producto")}
          </p>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="text-xs font-medium text-surface-300 block mb-1.5">
                {t("Producto")}
              </label>
              <select
                value={mermaProductoId}
                onChange={(e) => setMermaProductoId(e.target.value)}
                className="w-full rounded-xl border bg-surface-900/50 text-surface-50 transition-all duration-150 px-4 py-2.5 text-sm border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20 disabled:opacity-50 disabled:cursor-not-allowed"
                disabled={enviando}
              >
                <option value="">{t("Seleccionar producto")}</option>
                {productos.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.nombre} (${(p.precio_unitario ?? 0).toFixed(2)})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="text-xs font-medium text-surface-300 block mb-1.5">
                {t("Cantidad")}
              </label>
              <input
                type="number"
                inputMode="decimal"
                min="0"
                step="0.01"
                value={mermaCantidad}
                onChange={(e) => setMermaCantidad(e.target.value)}
                className="w-full rounded-xl border bg-surface-900/50 text-surface-50 transition-all duration-150 px-4 py-2.5 text-sm border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20 disabled:opacity-50 disabled:cursor-not-allowed"
                placeholder={t("Cantidad")}
                disabled={enviando}
              />
            </div>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="text-xs font-medium text-surface-300 block mb-1.5">
                {t("Tipo de origen")}
              </label>
              <select
                value={mermaTipoOrigen}
                onChange={(e) => setMermaTipoOrigen(e.target.value)}
                className="w-full rounded-xl border bg-surface-900/50 text-surface-50 transition-all duration-150 px-4 py-2.5 text-sm border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20 disabled:opacity-50 disabled:cursor-not-allowed"
                disabled={enviando}
              >
                <option value="general">{t("General")}</option>
                <option value="tienda">{t("Tienda")}</option>
              </select>
            </div>
          </div>
          <div>
            <label className="text-xs font-medium text-surface-300 block mb-1.5">
              {t("Justificación")}
            </label>
            <textarea
              rows={2}
              value={mermaJustificacion}
              onChange={(e) => setMermaJustificacion(e.target.value)}
              className="w-full rounded-xl border bg-surface-900/50 text-surface-50 transition-all duration-150 px-4 py-2.5 text-sm border-surface-600 hover:border-surface-500 focus:border-primary-500 focus:ring-2 focus:ring-primary-500/20 disabled:opacity-50 disabled:cursor-not-allowed"
              placeholder={t("Motivo del concurso")}
              disabled={enviando}
            />
          </div>
          {seleccion && !vencido && saldo >= 100 && !mermaCompleta && (
            <p className="text-xs text-warning-400">
              {t("Completa la merma para canjear")}
            </p>
          )}
        </div>

        {errorCanje && (
          <div className="rounded-xl border border-danger-500/30 bg-danger-500/10 p-3 text-xs text-danger-400">
            {errorCanje}
          </div>
        )}

        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={cerrar} disabled={enviando}>
            {t("Cancelar")}
          </Button>
          <Button
            onClick={confirmar}
            isLoading={enviando}
            disabled={!puedeConfirmar}
          >
            {t("Canjear")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

export default VygCanjeModal;
