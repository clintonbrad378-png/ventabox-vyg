import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Gift, Pencil, Plus, RefreshCw, Search, Users } from "lucide-react";
import { useLang } from "../../../i18n";
import { useToast } from "../../../hooks/useToast";
import {
  Badge,
  Button,
  EmptyState,
  Input,
  Modal,
  SectionCard,
  Table,
  TableBody,
  TableHeader,
  TableRow,
  Td,
  Th,
  Textarea,
} from "../../../components/ui";
import {
  diasHastaVencimiento,
  esErrorSesionVyg,
  estadoPuntosCliente,
  etiquetaDiasRestantes,
  formatearFechaVyg,
  formatearPuntos,
} from "../utils";
import VygCanjeModal from "./VygCanjeModal";

function VygRegistrarClienteModal({ abierto, onCerrar, onRegistrado }) {
  const { t } = useLang();
  const { success, error } = useToast();
  const [telefono, setTelefono] = useState("");
  const [nombre, setNombre] = useState("");
  const [guardando, setGuardando] = useState(false);
  const [errorMsg, setErrorMsg] = useState("");

  useEffect(() => {
    if (abierto) {
      setTelefono("");
      setNombre("");
      setErrorMsg("");
    }
  }, [abierto]);

  async function guardar() {
    const tel = telefono.trim();
    const nom = nombre.trim();
    if (!tel) {
      error(t("El teléfono es obligatorio"));
      return;
    }
    if (!nom) {
      error(t("El nombre es obligatorio"));
      return;
    }
    setGuardando(true);
    setErrorMsg("");
    try {
      const res = await invoke("vyg_registrar_cliente", { telefono: tel, nombre: nom });
      success(t("Cliente registrado: {nombre}", { nombre: res?.nombre || nom }));
      if (onRegistrado) onRegistrado(res);
      onCerrar();
    } catch (e) {
      const msg = String(e?.message || e);
      setErrorMsg(msg);
      error(msg);
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal
      isOpen={abierto}
      onClose={() => { if (!guardando) onCerrar(); }}
      closeOnOverlayClick={!guardando}
      title={t("Nuevo cliente")}
      description={t("Registra al cliente con su teléfono único y su nombre.")}
      size="sm"
    >
      <div className="space-y-4">
        <Input
          label={t("Teléfono")}
          value={telefono}
          onChange={(e) => setTelefono(e.target.value)}
          disabled={guardando}
          autoFocus
        />
        <Input
          label={t("Nombre")}
          value={nombre}
          onChange={(e) => setNombre(e.target.value)}
          disabled={guardando}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !guardando) guardar();
          }}
        />
        {errorMsg && (
          <p className="text-xs text-danger-400">{errorMsg}</p>
        )}
        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>
            {t("Cancelar")}
          </Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
            {t("Registrar cliente")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

function VygCorregirPuntosModal({ cliente, onCerrar, onCorregido, onSesionInvalida }) {
  const { t } = useLang();
  const { success, error } = useToast();
  const [puntos, setPuntos] = useState("");
  const [motivo, setMotivo] = useState("");
  const [guardando, setGuardando] = useState(false);
  const [errorMsg, setErrorMsg] = useState("");

  useEffect(() => {
    if (cliente) {
      setPuntos("");
      setMotivo("");
      setErrorMsg("");
    }
  }, [cliente?.id]);

  async function guardar() {
    if (!cliente) return;
    const texto = String(puntos).trim();
    const num = Number(texto);
    if (!texto || !Number.isInteger(num) || num === 0) {
      error(t("El ajuste debe ser un número entero distinto de 0"));
      return;
    }
    const motivoLimpio = motivo.trim();
    if (!motivoLimpio) {
      error(t("El motivo es obligatorio"));
      return;
    }
    setGuardando(true);
    setErrorMsg("");
    try {
      const res = await invoke("vyg_corregir_puntos", {
        clienteId: cliente.id,
        puntos: num,
        motivo: motivoLimpio,
      });
      const ajuste = Number(res?.ajuste ?? num);
      const saldoFinal = Number(res?.saldo_final ?? 0);
      success(
        t("Puntos corregidos: {ajuste} (saldo: {saldo} puntos)", {
          ajuste: `${ajuste > 0 ? "+" : ""}${formatearPuntos(ajuste)}`,
          saldo: formatearPuntos(saldoFinal),
        })
      );
      if (onCorregido) onCorregido(res);
      onCerrar();
    } catch (e) {
      const msg = String(e?.message || e);
      if (onSesionInvalida && esErrorSesionVyg(msg)) {
        onSesionInvalida();
        return;
      }
      setErrorMsg(msg);
      error(msg);
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal
      isOpen={!!cliente}
      onClose={() => { if (!guardando) onCerrar(); }}
      closeOnOverlayClick={!guardando}
      title={t("Corregir puntos")}
      description={cliente ? `${cliente.nombre} · ${cliente.telefono}` : undefined}
      size="sm"
    >
      {cliente && (
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Corrige manualmente el saldo de puntos del cliente. Se guarda quién, cuándo, cuánto y por qué.")}
          </p>
          <div className="rounded-xl border border-surface-700 bg-surface-800/50 px-4 py-3 text-sm">
            <span className="text-surface-500">{t("Saldo actual")}: </span>
            <span className="font-bold font-mono text-surface-100">
              {formatearPuntos(cliente.saldo_puntos)} {t("puntos")}
            </span>
          </div>
          <Input
            label={t("Puntos a ajustar")}
            type="number"
            step="1"
            inputMode="numeric"
            value={puntos}
            onChange={(e) => setPuntos(e.target.value)}
            disabled={guardando}
            hint={t("Usa un número negativo para restar puntos.")}
          />
          <Textarea
            label={t("Motivo")}
            rows={2}
            value={motivo}
            onChange={(e) => setMotivo(e.target.value)}
            disabled={guardando}
          />
          {errorMsg && <p className="text-xs text-danger-400">{errorMsg}</p>}
          <div className="flex justify-end gap-3 pt-2">
            <Button variant="secondary" onClick={onCerrar} disabled={guardando}>
              {t("Cancelar")}
            </Button>
            <Button
              onClick={guardar}
              isLoading={guardando}
              disabled={guardando || !String(puntos).trim() || !motivo.trim()}
            >
              {t("Aplicar corrección")}
            </Button>
          </div>
        </div>
      )}
    </Modal>
  );
}

function VygEditarClienteModal({ cliente, onCerrar, onEditado, onSesionInvalida }) {
  const { t } = useLang();
  const { success, error } = useToast();
  const [telefono, setTelefono] = useState(cliente?.telefono || "");
  const [nombre, setNombre] = useState(cliente?.nombre || "");
  const [guardando, setGuardando] = useState(false);
  const [errorMsg, setErrorMsg] = useState("");

  useEffect(() => {
    if (cliente) {
      setTelefono(cliente.telefono || "");
      setNombre(cliente.nombre || "");
      setErrorMsg("");
    }
  }, [cliente?.id]);

  async function guardar() {
    const tel = telefono.trim();
    const nom = nombre.trim();
    if (!tel) {
      error(t("El teléfono es obligatorio"));
      return;
    }
    if (!nom) {
      error(t("El nombre es obligatorio"));
      return;
    }
    setGuardando(true);
    setErrorMsg("");
    try {
      const res = await invoke("vyg_editar_cliente", { id: cliente.id, telefono: tel, nombre: nom });
      success(t("Cliente actualizado: {nombre}", { nombre: res?.nombre || nom }));
      if (onEditado) onEditado(res);
      onCerrar();
    } catch (e) {
      const msg = String(e?.message || e);
      if (onSesionInvalida && esErrorSesionVyg(msg)) {
        onSesionInvalida();
        return;
      }
      setErrorMsg(msg);
      error(msg);
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal
      isOpen={!!cliente}
      onClose={() => { if (!guardando) onCerrar(); }}
      closeOnOverlayClick={!guardando}
      title={t("Editar cliente")}
      description={cliente ? `${cliente.nombre} · ${cliente.telefono}` : undefined}
      size="sm"
    >
      {cliente && (
        <div className="space-y-4">
          <Input
            label={t("Teléfono")}
            value={telefono}
            onChange={(e) => setTelefono(e.target.value)}
            disabled={guardando}
            autoFocus
          />
          <Input
            label={t("Nombre")}
            value={nombre}
            onChange={(e) => setNombre(e.target.value)}
            disabled={guardando}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !guardando) guardar();
            }}
          />
          {errorMsg && (
            <p className="text-xs text-danger-400">{errorMsg}</p>
          )}
          <div className="flex justify-end gap-3 pt-2">
            <Button variant="secondary" onClick={onCerrar} disabled={guardando}>
              {t("Cancelar")}
            </Button>
            <Button
              onClick={guardar}
              isLoading={guardando}
              disabled={guardando || !telefono.trim() || !nombre.trim()}
            >
              {t("Guardar")}
            </Button>
          </div>
        </div>
      )}
    </Modal>
  );

}

export default function VygClientesTab({
  clientes = [],
  cargando = false,
  error = "",
  onRecargar,
  puedeCorregir = false,
  puedeGestionarClientes = false,
  puedeCanjear = true,
  onDatosCambiados,
  onSesionInvalida,
}) {
  const { t } = useLang();
  const [busqueda, setBusqueda] = useState("");
  const [registroAbierto, setRegistroAbierto] = useState(false);
  const [clienteCanje, setClienteCanje] = useState(null);
  const [clienteCorreccion, setClienteCorreccion] = useState(null);
  const [clienteEdicion, setClienteEdicion] = useState(null);

  const filtrados = useMemo(() => {
    const q = busqueda.trim().toLowerCase();
    if (!q) return clientes;
    return clientes.filter((c) => {
      const nombre = String(c?.nombre || "").toLowerCase();
      const telefono = String(c?.telefono || "").toLowerCase();
      return nombre.includes(q) || telefono.includes(q);
    });
  }, [clientes, busqueda]);

  const abrirRegistro = () => {
    if (puedeGestionarClientes) setRegistroAbierto(true);
  };

  const refrescarTodo = () => {
    if (onDatosCambiados) onDatosCambiados();
    else if (onRecargar) onRecargar();
  };

  return (
    <>
      <SectionCard
        title={t("Clientes")}
        icon={Users}
        action={
          <div className="flex flex-wrap gap-2 justify-end">
            <Button
              variant="outline"
              size="sm"
              icon={RefreshCw}
              onClick={onRecargar}
              isLoading={cargando}
              disabled={cargando}
            >
              {t("Actualizar")}
            </Button>
            {puedeGestionarClientes && (
              <Button size="sm" icon={Plus} onClick={abrirRegistro}>
                {t("Nuevo cliente")}
              </Button>
            )}
          </div>
        }
      >
        <div className="space-y-4">
          <div className="flex flex-col sm:flex-row sm:items-center gap-3">
            <div className="flex-1">
              <Input
                value={busqueda}
                onChange={(e) => setBusqueda(e.target.value)}
                placeholder={t("Buscar por nombre o teléfono...")}
                aria-label={t("Buscar por nombre o teléfono...")}
              />
            </div>
            <p className="text-xs text-surface-500 shrink-0">
              {t("{n} cliente(s)", { n: filtrados.length })}
            </p>
          </div>

          {error && (
            <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-danger-500/30 bg-danger-500/10 px-4 py-3 text-sm text-danger-400">
              <span>{error}</span>
              <Button size="sm" variant="outline" onClick={onRecargar} disabled={cargando}>
                {t("Reintentar")}
              </Button>
            </div>
          )}

          {cargando && clientes.length === 0 ? (
            <p className="text-center text-sm text-surface-500 py-8">{t("Cargando...")}</p>
          ) : clientes.length === 0 ? (
            <EmptyState
              icon={Users}
              title={t("Aún no hay clientes")}
              message={t("Registra el primer cliente con su teléfono y nombre.")}
              action={
                puedeGestionarClientes ? (
                  <Button size="sm" icon={Plus} onClick={abrirRegistro}>
                    {t("Nuevo cliente")}
                  </Button>
                ) : undefined
              }
            />
          ) : filtrados.length === 0 ? (
            <EmptyState
              icon={Search}
              title={t("Sin resultados")}
              message={t("No hay clientes que coincidan con la búsqueda.")}
            />
          ) : (
            <Table>
              <TableHeader>
                <TableRow>
                  <Th>{t("Cliente")}</Th>
                  <Th>{t("Teléfono")}</Th>
                  <Th align="right">{t("Puntos")}</Th>
                  <Th>{t("Vencimiento")}</Th>
                  <Th>{t("Estado")}</Th>
                  <Th align="right">{t("Acciones")}</Th>
                </TableRow>
              </TableHeader>
              <TableBody>
                {filtrados.map((c) => {
                  const saldo = Number(c.saldo_puntos) || 0;
                  const estado = estadoPuntosCliente(c);
                  const vencido = estado === "vencido";
                  const dias = c.vencen_en ? diasHastaVencimiento(c.vencen_en) : null;
                  const puedeCanjearCliente = saldo >= 100 && !vencido;
                  const estadoLabel =
                    estado === "vencido"
                      ? t("Vencido")
                      : estado === "por_vencer"
                      ? t("Por vencer")
                      : estado === "sin_puntos"
                      ? t("Sin puntos")
                      : t("Vigente");
                  const estadoVariant =
                    estado === "vencido"
                      ? "danger"
                      : estado === "por_vencer"
                      ? "warning"
                      : estado === "sin_puntos"
                      ? "secondary"
                      : "success";
                  return (
                    <TableRow key={c.id}>
                      <Td>
                        <span className="font-medium text-surface-100">{c.nombre}</span>
                      </Td>
                      <Td>
                        <span className="font-mono text-surface-300">{c.telefono}</span>
                      </Td>
                      <Td align="right">
                        <span
                          className={`font-mono font-bold tabular-nums ${
                            saldo < 0 ? "text-danger-400" : "text-surface-100"
                          }`}
                        >
                          {formatearPuntos(saldo)}
                        </span>
                      </Td>
                      <Td>
                        <span className="text-surface-300">
                          {c.vencen_en ? formatearFechaVyg(c.vencen_en) : "—"}
                        </span>
                        {!vencido && dias !== null && dias >= 0 && dias <= 3 && (
                          <span className="block text-[11px] text-warning-400">
                            {etiquetaDiasRestantes(dias, t)}
                          </span>
                        )}
                      </Td>
                      <Td>
                        <Badge variant={estadoVariant} size="sm">{estadoLabel}</Badge>
                      </Td>
                      <Td align="right">
                        <div className="flex flex-col items-end gap-1">
                          <div className="flex flex-wrap items-center justify-end gap-2">
                            {puedeCanjear && (
                              <Button
                                size="sm"
                                variant="success"
                                icon={Gift}
                                disabled={!puedeCanjearCliente}
                                title={
                                  !puedeCanjearCliente
                                    ? vencido
                                      ? t("Los puntos de este cliente están vencidos.")
                                      : t("Mínimo 100 puntos")
                                    : undefined
                                }
                                onClick={() => setClienteCanje(c)}
                              >
                                {t("Canjear")}
                              </Button>
                            )}
                            {puedeCorregir && (
                              <Button
                                size="sm"
                                variant="outline"
                                icon={Pencil}
                                onClick={() => setClienteCorreccion(c)}
                              >
                                {t("Corregir puntos")}
                              </Button>
                            )}
                            {puedeGestionarClientes && (
                              <Button
                                size="sm"
                                variant="outline"
                                icon={Pencil}
                                onClick={() => setClienteEdicion(c)}
                              >
                                {t("Editar")}
                              </Button>
                            )}
                          </div>
                          {puedeCanjear && !vencido && saldo < 100 && (
                            <span className="text-[11px] text-surface-500">
                              {t("Mínimo 100 puntos")}
                            </span>
                          )}
                        </div>
                      </Td>
                    </TableRow>
                  );
                })}
              </TableBody>
            </Table>
          )}
        </div>
      </SectionCard>

      <VygRegistrarClienteModal
        abierto={registroAbierto}
        onCerrar={() => setRegistroAbierto(false)}
        onRegistrado={() => {
          if (onRecargar) onRecargar();
        }}
      />

      <VygCanjeModal
        isOpen={!!clienteCanje}
        cliente={clienteCanje}
        onClose={() => setClienteCanje(null)}
        onCanjeado={() => {
          refrescarTodo();
        }}
      />

      <VygCorregirPuntosModal
        cliente={clienteCorreccion}
        onCerrar={() => setClienteCorreccion(null)}
        onCorregido={() => {
          refrescarTodo();
        }}
        onSesionInvalida={onSesionInvalida}
      />

      <VygEditarClienteModal
        cliente={clienteEdicion}
        onCerrar={() => setClienteEdicion(null)}
        onEditado={() => {
          refrescarTodo();
        }}
        onSesionInvalida={onSesionInvalida}
      />
    </>
  );
}
