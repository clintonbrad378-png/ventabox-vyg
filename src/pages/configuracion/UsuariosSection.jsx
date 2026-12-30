import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ShieldCheck, Users, Plus, Pencil, Trash2, KeyRound, Eye, EyeOff,
  X, Lock, ChevronRight, ChevronLeft, ChevronsRight, ChevronsLeft,
} from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import {
  Button, Input, SectionCard, Badge, Modal, ConfirmDialog,
  Table, TableHeader, TableBody, TableRow, Th, Td,
} from "../../components/ui";
import { GRUPOS_SECCIONES, TODAS_LAS_SECCIONES } from "../../utils/permisos";
import { MINISECCIONES_VYG } from "../../features/vuelve-y-gana/permisos";

function PinFields({ pin, setPin, confirm, setConfirm, show, setShow, t, opcional }) {
  return (
    <>
      <Input
        label={opcional ? t("PIN (opcional, mínimo 4 caracteres)") : t("PIN (mínimo 4 caracteres)")}
        type={show ? "text" : "password"}
        value={pin}
        onChange={(e) => setPin(e.target.value)}
        placeholder={opcional ? t("Vacío = entrar sin PIN") : t("Ej: 1234")}
      />
      <Input
        label={t("Confirmar PIN")}
        type={show ? "text" : "password"}
        value={confirm}
        onChange={(e) => setConfirm(e.target.value)}
        placeholder={t("Repite el PIN")}
      />
      <Button variant="ghost" size="sm" icon={show ? EyeOff : Eye} onClick={() => setShow(!show)} className="text-surface-500">
        {show ? t("Ocultar") : t("Mostrar")}
      </Button>
    </>
  );
}

// Lista dual: el gerente pasa secciones de Disponibles a Permitidas y viceversa.
function ListaDual({ permitidas, setPermitidas, deshabilitada }) {
  const { t } = useLang();
  const set = new Set(permitidas);

  function agregar(key) {
    if (!set.has(key)) setPermitidas([...permitidas, key]);
  }
  function quitar(key) {
    setPermitidas(permitidas.filter((s) => s !== key));
  }

  const colDisponibles = GRUPOS_SECCIONES.map((g) => ({
    ...g,
    items: g.secciones.filter((s) => !set.has(s.key)),
  })).filter((g) => g.items.length > 0);
  const colPermitidas = GRUPOS_SECCIONES.map((g) => ({
    ...g,
    items: g.secciones.filter((s) => set.has(s.key)),
  })).filter((g) => g.items.length > 0);

  const panel = "rounded-xl border border-surface-700 bg-surface-900/50 p-3 min-h-[220px]";
  const fila = "flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg text-sm hover:bg-surface-800 transition-colors";

  return (
    <div className={deshabilitada ? "opacity-60 pointer-events-none" : ""}>
      <div className="flex gap-2 mb-3">
        <Button
          variant="ghost" size="sm" icon={ChevronsRight}
          disabled={deshabilitada || permitidas.length >= TODAS_LAS_SECCIONES.length}
          onClick={() => setPermitidas([...TODAS_LAS_SECCIONES])}
        >
          {t("Todas")}
        </Button>
        <Button
          variant="ghost" size="sm" icon={ChevronsLeft}
          disabled={deshabilitada || permitidas.length === 0}
          onClick={() => setPermitidas([])}
        >
          {t("Ninguna")}
        </Button>
        <span className="ml-auto text-xs text-surface-500 self-center">
          {t("{n} permitidas", { n: permitidas.length })}
        </span>
      </div>
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        <div>
          <p className="text-xs font-semibold text-surface-400 mb-1.5">{t("Secciones disponibles")}</p>
          <div className={panel}>
            {colDisponibles.length === 0 && (
              <p className="text-xs text-surface-500 text-center py-6">{t("Todo permitido")}</p>
            )}
            {colDisponibles.map((g) => (
              <div key={g.key} className="mb-2 last:mb-0">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-surface-500 px-2.5 pt-1">{t(g.label)}</p>
                {g.items.map((s) => (
                  <div key={s.key} className={fila}>
                    <span className="text-surface-300">{t(s.label)}</span>
                    <button
                      type="button"
                      onClick={() => agregar(s.key)}
                      className="p-1 rounded-md text-primary-400 hover:bg-primary-500/15"
                      aria-label={t("Permitir {sec}", { sec: s.label })}
                      title={t("Permitir")}
                    >
                      <ChevronRight size={16} />
                    </button>
                  </div>
                ))}
              </div>
            ))}
          </div>
        </div>
        <div>
          <p className="text-xs font-semibold text-primary-400 mb-1.5">{t("Secciones permitidas")}</p>
          <div className={`${panel} border-primary-500/30`}>
            {colPermitidas.length === 0 && (
              <p className="text-xs text-surface-500 text-center py-6">{t("Sin acceso: pasa secciones desde la izquierda")}</p>
            )}
            {colPermitidas.map((g) => (
              <div key={g.key} className="mb-2 last:mb-0">
                <p className="text-[11px] font-semibold uppercase tracking-wide text-surface-500 px-2.5 pt-1">{t(g.label)}</p>
                {g.items.map((s) => (
                  <div key={s.key} className={fila}>
                    <button
                      type="button"
                      onClick={() => quitar(s.key)}
                      className="p-1 rounded-md text-surface-500 hover:text-danger-400 hover:bg-danger-500/10"
                      aria-label={t("Quitar {sec}", { sec: s.label })}
                      title={t("Quitar")}
                    >
                      <ChevronLeft size={16} />
                    </button>
                    <span className="text-surface-100 flex-1 text-right">{t(s.label)}</span>
                  </div>
                ))}
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function UsuarioModal({ abierto, onCerrar, onGuardado, editando }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [nombre, setNombre] = useState("");
  const [esGerente, setEsGerente] = useState(false);
  const [activo, setActivo] = useState(true);
  const [permitidas, setPermitidas] = useState([]);
  const [minisecciones, setMinisecciones] = useState(["clientes"]);
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [show, setShow] = useState(false);
  const [quitarPin, setQuitarPin] = useState(false);
  const [guardando, setGuardando] = useState(false);
  const [cargandoPermisos, setCargandoPermisos] = useState(false);

  useEffect(() => {
    if (!abierto) return;
    let vivo = true;
    setNombre(editando?.nombre || "");
    setEsGerente(editando ? !!editando.es_gerente : false);
    setActivo(editando ? !!editando.activo : true);
    setPin("");
    setConfirm("");
    setShow(false);
    setQuitarPin(false);
    if (editando) {
      setPermitidas([]);
      setMinisecciones([]);
      setCargandoPermisos(true);
      Promise.allSettled([
        invoke("obtener_permisos_usuario", { usuarioId: editando.id }),
        invoke("vyg_obtener_minisecciones_usuario", { usuarioId: editando.id }),
      ]).then(([resPermisos, resMinisecciones]) => {
        if (!vivo) return;
        const secciones =
          resPermisos.status === "fulfilled" && Array.isArray(resPermisos.value)
            ? resPermisos.value
            : [];
        setPermitidas(secciones);
        if (
          resMinisecciones.status === "fulfilled" &&
          Array.isArray(resMinisecciones.value)
        ) {
          setMinisecciones(resMinisecciones.value);
        } else {
          setMinisecciones(secciones.includes("vuelve-y-gana") ? ["clientes"] : []);
        }
        setCargandoPermisos(false);
      });
    } else {
      setCargandoPermisos(false);
      setPermitidas(["ventas", "ventas-credito", "mi-caja"]);
      setMinisecciones(["clientes"]);
    }
    return () => {
      vivo = false;
    };
  }, [abierto, editando]);

  function toggleEsGerente() {
    const siguiente = !esGerente;
    if (!siguiente && editando?.es_gerente) {
      // Al degradar un gerente existente se limpian sus permisos para que
      // el dueño asigne explícitamente secciones y minisecciones.
      setPermitidas([]);
      setMinisecciones([]);
    }
    setEsGerente(siguiente);
  }

  function actualizarPermitidas(nuevas) {
    if (cargandoPermisos) return;
    const lista = Array.isArray(nuevas) ? nuevas : [];
    setPermitidas(lista);
    if (lista.includes("vuelve-y-gana")) {
      setMinisecciones((prev) =>
        Array.isArray(prev) && prev.length > 0 ? prev : ["clientes"]
      );
    } else {
      setMinisecciones([]);
    }
  }

  function toggleMiniseccion(clave) {
    if (cargandoPermisos) return;
    setMinisecciones((prev) => {
      const actuales = Array.isArray(prev) ? prev : [];
      if (actuales.includes(clave)) {
        return actuales.filter((k) => k !== clave);
      }
      const siguiente = new Set([...actuales, clave]);
      return MINISECCIONES_VYG.filter((m) => siguiente.has(m.key)).map((m) => m.key);
    });
  }

  async function refrescarSesionSiSoyYo(id) {
    if (auth.usuario?.id !== id) return;
    try {
      const accesos = await invoke("obtener_accesos_usuario", { id });
      const lista = await invoke("listar_usuarios");
      const yo = (lista || []).find((u) => u.id === id);
      auth.iniciarSesion(accesos, yo?.tiene_pin || false);
    } catch {
      auth.cerrarSesion();
    }
  }

  async function guardar() {
    if (nombre.trim().length < 2) {
      error(t("El nombre debe tener al menos 2 caracteres"));
      return;
    }
    const quierePin = pin.trim().length > 0;
    if (quierePin && pin.trim().length < 4) {
      error(t("El PIN debe tener al menos 4 caracteres"));
      return;
    }
    if (quierePin && pin !== confirm) {
      error(t("Los PIN no coinciden"));
      return;
    }
    if (!esGerente && permitidas.length === 0) {
      error(t("Pasa al menos una sección a Permitidas (o márcalo como gerente)"));
      return;
    }
    if (!esGerente && permitidas.includes("vuelve-y-gana") && minisecciones.length === 0) {
      error(t("Selecciona al menos una minisección de Vuelve y gana"));
      return;
    }
    setGuardando(true);
    try {
      if (editando) {
        await invoke("editar_usuario", {
          id: editando.id, nombre: nombre.trim(), activo, esGerente,
        });
        if (quierePin || quitarPin) {
          const tiene = await invoke("establecer_pin_usuario", {
            id: editando.id, pin: quierePin ? pin.trim() : null,
          });
          if (auth.usuario?.id === editando.id) auth.setUsuarioTienePin(tiene);
        }
        if (!esGerente) {
          await invoke("guardar_permisos_usuario", { usuarioId: editando.id, secciones: permitidas });
          await invoke("vyg_guardar_minisecciones_usuario", {
            usuarioId: editando.id,
            minisecciones: permitidas.includes("vuelve-y-gana") ? minisecciones : [],
          });
        }
        await refrescarSesionSiSoyYo(editando.id);
        success(t("Usuario actualizado"));
      } else {
        const id = await invoke("crear_usuario", {
          nombre: nombre.trim(),
          pin: quierePin ? pin.trim() : null,
          esGerente,
        });
        if (!esGerente) {
          await invoke("guardar_permisos_usuario", { usuarioId: id, secciones: permitidas });
          await invoke("vyg_guardar_minisecciones_usuario", {
            usuarioId: id,
            minisecciones: permitidas.includes("vuelve-y-gana") ? minisecciones : [],
          });
        }
        success(t("Usuario creado"));
      }
      onGuardado();
      onCerrar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGuardando(false);
    }
  }

  return (
    <Modal
      isOpen={abierto}
      onClose={onCerrar}
      title={editando ? t("Editar usuario") : t("Nuevo usuario")}
      size="lg"
    >
      <div className="space-y-4">
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <Input
            label={t("Nombre")}
            value={nombre}
            onChange={(e) => setNombre(e.target.value)}
            placeholder={t("Ej: María (caja 1)")}
          />
          <div className="flex flex-col justify-end gap-2 pb-1">
            <label className="flex items-center gap-3 cursor-pointer">
              <button
                type="button"
                role="switch"
                aria-checked={esGerente}
                disabled={cargandoPermisos}
                onClick={toggleEsGerente}
                className={`w-10 h-6 rounded-full transition-colors flex-shrink-0 disabled:opacity-60 ${esGerente ? "bg-primary-500" : "bg-surface-600"}`}
              >
                <span className={`block w-4 h-4 m-1 rounded-full bg-white transition-transform ${esGerente ? "translate-x-4" : ""}`} />
              </button>
              <span className="text-sm text-surface-200">{t("Es gerente (acceso total)")}</span>
            </label>
            {editando && (
              <label className="flex items-center gap-3 cursor-pointer">
                <button
                  type="button"
                  role="switch"
                  aria-checked={activo}
                  onClick={() => setActivo(!activo)}
                  className={`w-10 h-6 rounded-full transition-colors flex-shrink-0 ${activo ? "bg-primary-500" : "bg-surface-600"}`}
                >
                  <span className={`block w-4 h-4 m-1 rounded-full bg-white transition-transform ${activo ? "translate-x-4" : ""}`} />
                </button>
                <span className="text-sm text-surface-200">{activo ? t("Usuario activo") : t("Usuario desactivado")}</span>
              </label>
            )}
          </div>
        </div>

        <div className="border-t border-surface-700 pt-4 space-y-3">
          <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
            <KeyRound size={16} className="text-primary-500" />
            {t("Secciones permitidas a este usuario")}
          </h4>
          {esGerente ? (
            <p className="text-xs text-surface-400 flex items-center gap-1.5 rounded-lg bg-primary-500/10 border border-primary-500/20 px-3 py-2">
              <ShieldCheck size={14} className="text-primary-400 flex-shrink-0" />
              {t("Los gerentes siempre tienen acceso total a todas las secciones.")}
            </p>
          ) : (
            <>
              <ListaDual permitidas={permitidas} setPermitidas={actualizarPermitidas} deshabilitada={cargandoPermisos} />
              {permitidas.includes("vuelve-y-gana") && (
                <div className="rounded-xl border border-surface-700 bg-surface-900/50 p-3 space-y-1">
                  <p className="text-xs font-semibold text-surface-400 mb-1.5">
                    {t("Minisecciones de Vuelve y gana")}
                  </p>
                  {MINISECCIONES_VYG.map((m) => {
                    const activa = minisecciones.includes(m.key);
                    return (
                      <label
                        key={m.key}
                        className="flex items-start gap-3 cursor-pointer rounded-lg px-2.5 py-1.5 hover:bg-surface-800 transition-colors"
                      >
                        <button
                          type="button"
                          role="switch"
                          aria-checked={activa}
                          disabled={cargandoPermisos}
                          onClick={() => toggleMiniseccion(m.key)}
                          className={`mt-0.5 w-10 h-6 rounded-full transition-colors flex-shrink-0 disabled:opacity-60 ${activa ? "bg-primary-500" : "bg-surface-600"}`}
                        >
                          <span className={`block w-4 h-4 m-1 rounded-full bg-white transition-transform ${activa ? "translate-x-4" : ""}`} />
                        </button>
                        <span className="min-w-0">
                          <span className="block text-sm text-surface-100">{t(m.label)}</span>
                          <span className="block text-xs text-surface-500">{t(m.descripcion)}</span>
                        </span>
                      </label>
                    );
                  })}
                </div>
              )}
            </>
          )}
        </div>

        <div className="border-t border-surface-700 pt-4 space-y-4">
          <h4 className="text-sm font-medium text-surface-200 flex items-center gap-2">
            <KeyRound size={16} className="text-primary-500" />
            {editando ? t("Cambiar PIN") : t("PIN de acceso")}
          </h4>
          {editando && editando.tiene_pin && !quitarPin && (
            <Button variant="ghost" size="sm" icon={X} onClick={() => { setQuitarPin(true); setPin(""); setConfirm(""); }} className="text-warning-400">
              {t("Quitar PIN actual (entrará sin PIN)")}
            </Button>
          )}
          {!(editando && quitarPin) && (
            <PinFields pin={pin} setPin={setPin} confirm={confirm} setConfirm={setConfirm} show={show} setShow={setShow} t={t} opcional={!editando} />
          )}
          {editando && quitarPin && (
            <p className="text-xs text-warning-400">{t("Se quitará el PIN al guardar.")}</p>
          )}
        </div>
        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando || cargandoPermisos}>
            {editando ? t("Guardar cambios") : t("Crear usuario")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

export default function UsuariosSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [usuarios, setUsuarios] = useState([]);
  const [cargando, setCargando] = useState(true);
  const [modalAbierto, setModalAbierto] = useState(false);
  const [editando, setEditando] = useState(null);
  const [aEliminar, setAEliminar] = useState(null);
  const [eliminando, setEliminando] = useState(false);

  const cargar = useCallback(async () => {
    setCargando(true);
    try {
      const u = await invoke("listar_usuarios");
      setUsuarios(u || []);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargando(false);
    }
  }, [error]);

  useEffect(() => { cargar(); }, [cargar]);

  async function confirmarEliminar() {
    if (!aEliminar) return;
    setEliminando(true);
    try {
      await invoke("eliminar_usuario", { id: aEliminar.id });
      if (auth.usuario?.id === aEliminar.id) auth.cerrarSesion();
      success(t("Usuario eliminado"));
      setAEliminar(null);
      cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setEliminando(false);
    }
  }

  if (!auth.esGerente) return null;

  return (
    <SectionCard
      title={t("Control de Acceso")}
      icon={ShieldCheck}
      action={
        <Button size="sm" icon={Plus} onClick={() => { setEditando(null); setModalAbierto(true); }}>
          {t("Nuevo usuario")}
        </Button>
      }
    >
      <div className="space-y-4">
        <p className="text-sm text-surface-400 flex items-center gap-2">
          <Users size={16} className="text-primary-500" />
          {t("Cada usuario entra con su nombre y PIN. Pasa las secciones que puede usar a la lista de Permitidas.")}
        </p>
        <Table>
          <TableHeader>
            <TableRow>
              <Th className="text-left">{t("Usuario")}</Th>
              <Th className="text-left">{t("Acceso")}</Th>
              <Th className="text-left">{t("PIN")}</Th>
              <Th className="text-left">{t("Estado")}</Th>
              <Th className="text-right">{t("Acción")}</Th>
            </TableRow>
          </TableHeader>
          <TableBody>
            {cargando ? (
              <TableRow>
                <Td colSpan={5} className="py-8 text-center text-surface-500">{t("Cargando...")}</Td>
              </TableRow>
            ) : usuarios.length === 0 ? (
              <TableRow>
                <Td colSpan={5} className="py-8 text-center text-surface-500">{t("No hay usuarios")}</Td>
              </TableRow>
            ) : usuarios.map((u) => (
              <TableRow key={u.id} className={u.activo ? "" : "opacity-50"}>
                <Td>
                  <div className="flex items-center gap-2">
                    <span className="w-7 h-7 rounded-full bg-primary-500/15 text-primary-400 flex items-center justify-center font-bold text-sm flex-shrink-0">
                      {(u.nombre || "?").trim().charAt(0).toUpperCase()}
                    </span>
                    <span className="text-surface-100 text-sm font-medium">
                      {u.nombre}
                      {auth.usuario?.id === u.id && <span className="text-surface-500 text-xs"> ({t("tú")})</span>}
                    </span>
                  </div>
                </Td>
                <Td>
                  {u.es_gerente
                    ? <Badge variant="primary" size="sm" className="flex items-center gap-1 w-fit"><Lock size={11} /> {t("Gerente")}</Badge>
                    : <Badge variant="secondary" size="sm">{t("{n} secciones", { n: u.num_secciones })}</Badge>}
                </Td>
                <Td>
                  {u.tiene_pin
                    ? <span className="inline-flex items-center gap-1 text-xs text-success-400"><Lock size={12} />{t("Sí")}</span>
                    : <span className="text-xs text-surface-500">{t("No")}</span>}
                </Td>
                <Td>
                  <Badge variant={u.activo ? "success" : "secondary"} size="sm">
                    {u.activo ? t("Activo") : t("Inactivo")}
                  </Badge>
                </Td>
                <Td className="text-right whitespace-nowrap">
                  <Button
                    variant="ghost" size="sm" icon={Pencil} aria-label={t("Editar")}
                    onClick={() => { setEditando(u); setModalAbierto(true); }}
                  />
                  <Button
                    variant="ghost" size="sm" icon={Trash2} aria-label={t("Eliminar")}
                    className="text-danger-500 hover:bg-danger-500/10"
                    onClick={() => setAEliminar(u)}
                  />
                </Td>
              </TableRow>
            ))}
          </TableBody>
        </Table>

        <UsuarioModal
          abierto={modalAbierto}
          onCerrar={() => { setModalAbierto(false); setEditando(null); }}
          onGuardado={cargar}
          editando={editando}
        />

        <ConfirmDialog
          isOpen={!!aEliminar}
          onClose={() => setAEliminar(null)}
          onConfirm={confirmarEliminar}
          title={t("Eliminar usuario")}
          message={aEliminar ? t("¿Eliminar al usuario \"{nombre}\"? Esta acción no se puede deshacer.", { nombre: aEliminar.nombre }) : ""}
          confirmText={t("Sí, eliminar")}
          variant="danger"
          isLoading={eliminando}
        />
      </div>
    </SectionCard>
  );
}
