import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Users, Plus, RefreshCw, Pencil, Trash2, Banknote, CalendarDays, Store } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { fechaLocal, mesLocal } from "../utils/date";
import {
  Button, Input, Select, SectionCard, Badge, Modal, ConfirmDialog,
  Table, TableHeader, TableBody, TableRow, Th, Td, KpiCard,
} from "../components/ui";

const FRECUENCIAS = [
  { value: "monthly", label: "Mensual" },
  { value: "quarterly", label: "Trimestral" },
  { value: "yearly", label: "Anual" },
];

function mesActual() {
  return mesLocal();
}

function rangoMes(mes) {
  const [y, m] = mes.split("-").map(Number);
  const ultimo = new Date(y, m, 0).getDate();
  return { desde: `${mes}-01`, hasta: `${mes}-${String(ultimo).padStart(2, "0")}` };
}

function EmpleadoModal({ abierto, onCerrar, onGuardado, editando, negocios }) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [nombre, setNombre] = useState("");
  const [puesto, setPuesto] = useState("");
  const [salario, setSalario] = useState("");
  const [frecuencia, setFrecuencia] = useState("monthly");
  const [fechaIngreso, setFechaIngreso] = useState("");
  const [negocioId, setNegocioId] = useState("");
  const [guardando, setGuardando] = useState(false);

  useEffect(() => {
    if (abierto) {
      setNombre(editando?.nombre || "");
      setPuesto(editando?.puesto || "");
      setSalario(editando ? String(editando.salario) : "");
      setFrecuencia(editando?.frecuencia || "monthly");
      setFechaIngreso(editando?.fecha_ingreso || fechaLocal());
      setNegocioId(editando?.negocio_id ? String(editando.negocio_id) : "");
    }
  }, [abierto, editando]);

  async function guardar() {
    const sal = parseFloat(salario);
    if (nombre.trim().length < 2) {
      error(t("El nombre debe tener al menos 2 caracteres"));
      return;
    }
    if (!salario || isNaN(sal) || sal <= 0) {
      error(t("El salario debe ser mayor a 0"));
      return;
    }
    setGuardando(true);
    try {
      const input = {
        nombre: nombre.trim(),
        puesto: puesto.trim() || null,
        salario: sal,
        frecuencia,
        fecha_ingreso: fechaIngreso || null,
        negocio_id: negocioId ? parseInt(negocioId) : null,
      };
      if (editando) {
        await invoke("editar_empleado", { id: editando.id, input });
        success(t("Empleado actualizado"));
      } else {
        await invoke("crear_empleado", { input });
        success(t("Empleado creado"));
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
    <Modal isOpen={abierto} onClose={onCerrar} title={editando ? t("Editar empleado") : t("Nuevo empleado")} size="sm">
      <div className="space-y-4">
        <Input label={t("Nombre")} value={nombre} onChange={(e) => setNombre(e.target.value)} placeholder={t("Ej: María López")} />
        <div className="grid grid-cols-2 gap-4">
          <Input label={t("Puesto (opcional)")} value={puesto} onChange={(e) => setPuesto(e.target.value)} placeholder={t("Ej: Cajera")} />
          <Input label={t("Salario")} type="number" step="0.01" min="0.01" value={salario} onChange={(e) => setSalario(e.target.value)} placeholder="0.00" inputMode="decimal" />
        </div>
        <div className="grid grid-cols-2 gap-4">
          <Select label={t("Frecuencia de pago")} value={frecuencia} onChange={(e) => setFrecuencia(e.target.value)} options={FRECUENCIAS.map((f) => ({ value: f.value, label: t(f.label) }))} />
          <Input label={t("Fecha de ingreso")} type="date" value={fechaIngreso} onChange={(e) => setFechaIngreso(e.target.value)} />
        </div>
        <Select
          label={t("Lugar de trabajo")}
          value={negocioId}
          onChange={(e) => setNegocioId(e.target.value)}
          options={[
            { value: "", label: t("Negocio principal") },
            ...(negocios || []).map((n) => ({ value: String(n.id), label: n.nombre })),
          ]}
        />
        <div className="flex justify-end gap-3 pt-2">
          <Button variant="secondary" onClick={onCerrar} disabled={guardando}>{t("Cancelar")}</Button>
          <Button onClick={guardar} isLoading={guardando} disabled={guardando}>
            {editando ? t("Guardar cambios") : t("Crear empleado")}
          </Button>
        </div>
      </div>
    </Modal>
  );
}

export default function Empleados() {
  const { success, error } = useToast();
  const { t } = useLang();
  const [empleados, setEmpleados] = useState([]);
  const [negocios, setNegocios] = useState([]);
  const [salarios, setSalarios] = useState([]);
  const [resumen, setResumen] = useState(null);
  const [mes, setMes] = useState(mesActual());
  const [loading, setLoading] = useState(true);
  const [generando, setGenerando] = useState(false);
  const [modalAbierto, setModalAbierto] = useState(false);
  const [editando, setEditando] = useState(null);
  const [aEliminar, setAEliminar] = useState(null);
  const [eliminando, setEliminando] = useState(false);
  const [showGenerar, setShowGenerar] = useState(false);

  const cargar = useCallback(async (mesSel = mes) => {
    setLoading(true);
    try {
      const { desde, hasta } = rangoMes(mesSel);
      const [emp, neg, sal, res] = await Promise.all([
        invoke("listar_empleados", { soloActivos: false }),
        invoke("listar_negocios").catch(() => []),
        invoke("listar_salarios_periodo", { desde, hasta, negocioId: null }),
        invoke("resumen_salarios", { desde, hasta, negocioId: null }),
      ]);
      setEmpleados(emp || []);
      setNegocios((neg || []).filter((n) => !n.bloqueado));
      setSalarios(sal || []);
      setResumen(res);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, [error, mes]);

  useEffect(() => { cargar(); }, [cargar]);

  const activos = empleados.filter((e) => e.activo);
  const nominaMensual = activos
    .filter((e) => e.frecuencia === "monthly")
    .reduce((acc, e) => acc + (e.salario || 0), 0);

  async function handleGenerar() {
    setGenerando(true);
    try {
      const res = await invoke("generar_salarios_mes", { mes });
      success(res);
      setShowGenerar(false);
      cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setGenerando(false);
    }
  }

  async function confirmarEliminar() {
    if (!aEliminar) return;
    setEliminando(true);
    try {
      await invoke("eliminar_empleado", { id: aEliminar.id });
      success(t("Empleado eliminado"));
      setAEliminar(null);
      cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setEliminando(false);
    }
  }

  const freqLabel = (f) => t(FRECUENCIAS.find((x) => x.value === f)?.label || f);

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Users size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Empleados")}
          </h2>
          <p className="text-surface-500 text-sm mt-1">{t("Plantilla, salarios y generación mensual del gasto")}</p>
        </div>
        <div className="flex gap-2 flex-wrap">
          <Button variant="outline" icon={RefreshCw} onClick={() => cargar()} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="secondary" icon={Banknote} onClick={() => setShowGenerar(true)} disabled={loading}>
            {t("Generar salarios")}
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => { setEditando(null); setModalAbierto(true); }}>
            {t("Nuevo empleado")}
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <KpiCard icon={Banknote} label={t("Salarios generados ({mes})", { mes })} value={loading ? "…" : `$${fmt2(resumen?.total || 0)}`} sub={t("{n} empleado(s)", { n: resumen?.num_empleados || 0 })} />
        <KpiCard icon={Users} label={t("Empleados activos")} value={loading ? "…" : String(activos.length)} sub={t("Nómina mensual: ${monto}", { monto: fmt2(nominaMensual) })} />
        <KpiCard icon={CalendarDays} label={t("Mes")} value={mes} sub={t("Cambia el mes para ver su resumen")} />
      </div>

      <div className="flex items-center gap-3">
        <Input type="month" value={mes} onChange={(e) => { if (e.target.value) { setMes(e.target.value); } }} className="w-48" />
        <span className="text-xs text-surface-500">{t("El resumen y la tabla corresponden al mes seleccionado.")}</span>
      </div>

      <SectionCard title={t("Plantilla")} icon={Users}>
        {loading ? (
          <p className="text-sm text-surface-500">{t("Cargando...")}</p>
        ) : empleados.length === 0 ? (
          <p className="text-sm text-surface-500">{t("No hay empleados. Crea el primero con \"Nuevo empleado\".")}</p>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3">
            {empleados.map((e) => (
              <div key={e.id} className={`rounded-xl border p-4 space-y-2 ${e.activo ? "border-surface-700 bg-surface-900/50" : "border-surface-800 opacity-50"}`}>
                <div className="flex items-start justify-between gap-2">
                  <div className="flex items-center gap-2 min-w-0">
                    <span className="w-8 h-8 rounded-full bg-primary-500/15 text-primary-400 flex items-center justify-center font-bold flex-shrink-0">
                      {(e.nombre || "?").trim().charAt(0).toUpperCase()}
                    </span>
                    <div className="min-w-0">
                      <p className="text-sm font-semibold text-surface-100 truncate">{e.nombre}</p>
                      <p className="text-xs text-surface-500 truncate">{e.puesto || t("Sin puesto")}</p>
                    </div>
                  </div>
                  <Badge variant={e.activo ? "success" : "secondary"} size="sm">{e.activo ? t("Activo") : t("Inactivo")}</Badge>
                </div>
                <div className="flex items-center justify-between text-sm">
                  <span className="text-surface-400">${fmt2(e.salario)} <span className="text-xs">/ {freqLabel(e.frecuencia)}</span></span>
                </div>
                <p className="text-xs text-surface-500 flex items-center gap-1">
                  <Store size={12} /> {e.negocio_nombre || t("Negocio principal")}
                </p>
                <div className="flex justify-end gap-1 pt-1">
                  <Button variant="ghost" size="sm" icon={Pencil} aria-label={t("Editar")} onClick={() => { setEditando(e); setModalAbierto(true); }} />
                  {e.activo && (
                    <Button variant="ghost" size="sm" icon={Trash2} aria-label={t("Eliminar")} className="text-danger-500 hover:bg-danger-500/10" onClick={() => setAEliminar(e)} />
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </SectionCard>

      <SectionCard title={t("Salarios del mes")} icon={Banknote}>
        <Table>
          <TableHeader>
            <TableRow>
              <Th className="text-left">{t("Fecha")}</Th>
              <Th className="text-left">{t("Empleado")}</Th>
              <Th className="text-right">{t("Monto")}</Th>
            </TableRow>
          </TableHeader>
          <TableBody>
            {salarios.length === 0 ? (
              <TableRow>
                <Td colSpan={3} className="py-8 text-center text-surface-500">
                  {t("Sin salarios en este mes. Usa \"Generar salarios\" para crearlos.")}
                </Td>
              </TableRow>
            ) : salarios.map((s) => (
              <TableRow key={s.id}>
                <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{s.fecha}</Td>
                <Td className="text-surface-200">{s.empleado_nombre || t("Sin asignar")}</Td>
                <Td className="text-right font-mono text-surface-100">${fmt2(s.monto)}</Td>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </SectionCard>

      <EmpleadoModal
        abierto={modalAbierto}
        onCerrar={() => { setModalAbierto(false); setEditando(null); }}
        onGuardado={() => cargar()}
        editando={editando}
        negocios={negocios}
      />

      <ConfirmDialog
        isOpen={showGenerar}
        onClose={() => setShowGenerar(false)}
        onConfirm={handleGenerar}
        title={t("Generar salarios")}
        message={t("¿Generar los salarios de {mes} para los empleados activos? Los ya generados no se duplican.", { mes })}
        confirmText={t("Sí, generar")}
        variant="info"
        isLoading={generando}
      />

      <ConfirmDialog
        isOpen={!!aEliminar}
        onClose={() => setAEliminar(null)}
        onConfirm={confirmarEliminar}
        title={t("Eliminar empleado")}
        message={aEliminar ? t("¿Dar de baja a \"{nombre}\"? Se conserva su historial de salarios.", { nombre: aEliminar.nombre }) : ""}
        confirmText={t("Sí, dar de baja")}
        variant="danger"
        isLoading={eliminando}
      />
    </div>
  );
}
