import { useState, useEffect, useCallback } from "react";
import { Plus, RefreshCw, Trash2, Edit, Calendar, AlertCircle } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, Input, Select, Modal, Badge, ConfirmDialog } from "../../components/ui";
import { fmt2 } from "../../utils/numbers";

const CATEGORIAS = [
  { value: "transporte", label: "Transporte", icon: "🚌" },
  { value: "salarios", label: "Salarios", icon: "💰" },
  { value: "impuestos", label: "Impuestos", icon: "📋" },
  { value: "alquiler", label: "Alquiler", icon: "🏠" },
  { value: "servicios", label: "Servicios", icon: "⚡" },
  { value: "marketing", label: "Marketing", icon: "📢" },
  { value: "otros", label: "Otros", icon: "📦" },
];

const FRECUENCIAS = [
  { value: "monthly", label: "Mensual" },
  { value: "quarterly", label: "Trimestral" },
  { value: "yearly", label: "Anual" },
];

export default function RecurringExpenses({
  onRefresh,
  refreshKey = 0,
}) {
  const { success, error } = useToast();
  const { t } = useLang();
  const [recurring, setRecurring] = useState([]);
  const [loading, setLoading] = useState(true);
  const [generating, setGenerating] = useState(false);
  const [showForm, setShowForm] = useState(false);
  const [editing, setEditing] = useState(null);
  const [deletingId, setDeletingId] = useState(null);
  const [mesGenerar, setMesGenerar] = useState(new Date().toISOString().split("T")[0].slice(0, 7));
  const [formData, setFormData] = useState({
    categoria: "otros",
    descripcion: "",
    monto: "",
    fecha: new Date().toISOString().split("T")[0],
    fecha_fin: "",
    frecuencia: "monthly",
  });

  useEffect(() => {
    cargarRecurrentes();
  }, [refreshKey]);

  const cargarRecurrentes = useCallback(async () => {
    setLoading(true);
    try {
      const data = await invoke("obtener_gastos_recurrentes_activos");
      setRecurring(data);
    } catch (err) {
      error(String(err));
    } finally {
      setLoading(false);
    }
  }, [error]);

  const handleSubmit = async (e) => {
    e.preventDefault();
    const montoNum = parseFloat(formData.monto);
    if (!formData.monto || isNaN(montoNum) || montoNum <= 0) {
      error(t("El monto debe ser mayor a 0"));
      return;
    }
    if (!formData.frecuencia) {
      error(t("La frecuencia es obligatoria"));
      return;
    }

    try {
      if (editing) {
        await invoke("editar_gasto", {
          id: editing.id,
          input: {
            ...formData,
            monto: montoNum,
            tipo: "recurring",
            fecha_fin: formData.fecha_fin || null,
          },
        });
        success(t("Gasto recurrente actualizado"));
      } else {
        await invoke("crear_gasto", {
          input: {
            ...formData,
            monto: montoNum,
            tipo: "recurring",
            fecha_fin: formData.fecha_fin || null,
          },
        });
        success(t("Gasto recurrente creado"));
      }
      setShowForm(false);
      setEditing(null);
      resetForm();
      cargarRecurrentes();
    } catch (err) {
      error(String(err));
    }
  };

  const handleGenerate = async () => {
    if (generating) return;
    setGenerating(true);
    try {
      const res = await invoke("generar_gastos_recurrentes_mes", { mes: mesGenerar });
      success(res);
      onRefresh?.();
    } catch (err) {
      error(String(err));
    } finally {
      setGenerating(false);
    }
  };

  const handleDelete = async (id) => {
    try {
      await invoke("eliminar_gasto", { id });
      success(t("Gasto recurrente eliminado"));
      cargarRecurrentes();
    } catch (err) {
      error(String(err));
    } finally {
      setDeletingId(null);
    }
  };

  const startEdit = (expense) => {
    setEditing(expense);
    setFormData({
      categoria: expense.categoria,
      descripcion: expense.descripcion || "",
      monto: expense.monto.toFixed(2),
      fecha: expense.fecha.split(" ")[0],
      fecha_fin: expense.fecha_fin || "",
      frecuencia: expense.frecuencia || "monthly",
    });
    setShowForm(true);
  };

  const resetForm = () => {
    setFormData({
      categoria: "otros",
      descripcion: "",
      monto: "",
      fecha: new Date().toISOString().split("T")[0],
      fecha_fin: "",
      frecuencia: "monthly",
    });
  };

  useEffect(() => {
    if (showForm && !editing) {
      resetForm();
    }
  }, [showForm, editing]);

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h3 className="text-lg font-bold text-surface-50 flex items-center gap-2">
            <Calendar className="w-5 h-5 text-warning-500" />
            {t("Gastos Recurrentes")}
          </h3>
          <p className="text-surface-500 text-sm mt-1">{t("Plantillas de gastos que se generan automáticamente cada período")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={RefreshCw} onClick={cargarRecurrentes} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="primary" icon={Plus} onClick={() => { setEditing(null); setShowForm(true); }}>
            {t("Nuevo Recurrente")}
          </Button>
        </div>
      </div>

      <div className="bg-surface-800/50 rounded-xl p-4 border border-surface-700">
        <div className="flex flex-col sm:flex-row gap-4 items-end">
          <div className="flex-1">
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Generar mes")}</label>
            <Input
              type="month"
              value={mesGenerar}
              onChange={(e) => setMesGenerar(e.target.value)}
            />
          </div>
          <Button
            variant="primary"
            icon={RefreshCw}
            onClick={handleGenerate}
            disabled={generating}
            className="w-full sm:w-auto"
            isLoading={generating}
          >
            {generating ? t("Generando...") : t("Generar Mes")}
          </Button>
        </div>
        <p className="text-xs text-surface-500 mt-2">{t("Esto creará gastos puntuales para el mes seleccionado basados en las plantillas recurrentes activas")}</p>
      </div>

      <div className="rounded-xl border border-surface-700 bg-surface-800/50 overflow-hidden">
        {loading ? (
          <div className="p-8 space-y-4">
            {[1,2,3].map(i => (
              <div key={i} className="animate-pulse h-16 bg-surface-900/50 rounded-lg border border-surface-700" />
            ))}
          </div>
        ) : recurring.length === 0 ? (
          <div className="text-center py-12">
            <AlertCircle className="w-12 h-12 text-surface-600 mx-auto mb-3 opacity-50" />
            <p className="text-surface-500">{t("No hay gastos recurrentes configurados")}</p>
            <p className="text-surface-600 text-sm mt-1">{t("Crea uno nuevo para automatizar tus gastos fijos mensuales")}</p>
          </div>
        ) : (
          <div className="divide-y divide-surface-700">
            {recurring.map((expense) => (
              <div key={expense.id} className="p-4 flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
                <div className="flex items-center gap-4 flex-1 min-w-0">
                  <div className="w-10 h-10 rounded-xl bg-warning-500/10 flex items-center justify-center text-warning-500 text-xl flex-shrink-0">
                    {CATEGORIAS.find(c => c.value === expense.categoria)?.icon || "📦"}
                  </div>
                  <div className="min-w-0">
                    <p className="font-medium text-surface-50 truncate capitalize">{t(CATEGORIAS.find(c => c.value === expense.categoria)?.label || expense.categoria)}</p>
                    <p className="text-sm text-surface-400 truncate">{expense.descripcion || t("Sin descripción")}</p>
                    <div className="flex items-center gap-3 mt-1 text-xs text-surface-500">
                      <span className="flex items-center gap-1">
                        <Calendar size={12} /> {expense.frecuencia === "monthly" ? t("Mensual") : expense.frecuencia === "quarterly" ? t("Trimestral") : t("Anual")}
                      </span>
                      <span className="flex items-center gap-1">
                        {t("Desde:")} {expense.fecha.split(" ")[0]}
                      </span>
                      {expense.fecha_fin && (
                        <span className="flex items-center gap-1 text-danger-500">
                          <AlertCircle size={12} /> {t("Hasta:")} {expense.fecha_fin}
                        </span>
                      )}
                      <Badge variant={expense.incluir_en_calculo === 1 ? "success" : "secondary"} size="sm">
                        {expense.incluir_en_calculo === 1 ? t("Incluido en cálculo") : t("Excluido")}
                      </Badge>
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-2">
                  <div className="text-right">
                    <p className="font-bold text-primary-500 font-mono">${fmt2(expense.monto)}</p>
                    <p className="text-xs text-surface-500">{t("por período")}</p>
                  </div>
                  <div className="flex items-center gap-1">
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => startEdit(expense)}
                      aria-label={t("Editar")}
                      className="text-surface-500 hover:text-primary-500"
                    >
                      <Edit size={14} />
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => setDeletingId(expense.id)}
                      aria-label={t("Eliminar")}
                      className="text-danger-500 hover:text-danger-400"
                    >
                      <Trash2 size={14} />
                    </Button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      <Modal
        isOpen={showForm}
        onClose={() => { setShowForm(false); setEditing(null); resetForm(); }}
        title={editing ? t("Editar Gasto Recurrente") : t("Nuevo Gasto Recurrente")}
        size="md"
      >
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Categoría")}</label>
              <Select
                value={formData.categoria}
                onChange={(e) => setFormData(prev => ({ ...prev, categoria: e.target.value }))}
                options={CATEGORIAS.map(c => ({ value: c.value, label: `${c.icon} ${t(c.label)}` }))}
                className="w-full"
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Frecuencia")}</label>
              <Select
                value={formData.frecuencia}
                onChange={(e) => setFormData(prev => ({ ...prev, frecuencia: e.target.value }))}
                options={FRECUENCIAS.map(f => ({ value: f.value, label: t(f.label) }))}
                className="w-full"
              />
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Descripción")}</label>
            <Input
              value={formData.descripcion}
              onChange={(e) => setFormData(prev => ({ ...prev, descripcion: e.target.value }))}
              placeholder={t("Opcional")}
            />
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Monto")}</label>
              <Input
                type="number"
                step="0.01"
                min="0.01"
                value={formData.monto}
                onChange={(e) => setFormData(prev => ({ ...prev, monto: e.target.value }))}
                placeholder="0.00"
                inputMode="decimal"
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Fecha Inicio")}</label>
              <Input
                type="date"
                value={formData.fecha}
                onChange={(e) => setFormData(prev => ({ ...prev, fecha: e.target.value }))}
              />
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Fecha Fin (opcional)")}</label>
            <Input
              type="date"
              value={formData.fecha_fin}
              onChange={(e) => setFormData(prev => ({ ...prev, fecha_fin: e.target.value }))}
              min={formData.fecha}
            />
          </div>

          <div className="flex justify-end gap-3 pt-4 border-t border-surface-700">
            <Button variant="secondary" type="button" onClick={() => { setShowForm(false); setEditing(null); resetForm(); }}>
              {t("Cancelar")}
            </Button>
            <Button variant="primary" type="submit" isLoading={loading}>
              {editing ? t("Guardar Cambios") : t("Crear Recurrente")}
            </Button>
          </div>
        </form>
      </Modal>

      <ConfirmDialog
        isOpen={!!deletingId}
        onClose={() => setDeletingId(null)}
        onConfirm={() => handleDelete(deletingId)}
        title={t("¿Eliminar gasto recurrente?")}
        message={t("Esta acción no se puede deshacer. Los gastos ya generados para meses pasados no se verán afectados.")}
        confirmText={t("Eliminar")}
        variant="danger"
      />
    </div>
  );
}