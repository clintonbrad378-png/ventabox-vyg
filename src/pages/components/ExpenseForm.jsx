import { useState, useEffect, useCallback } from "react";
import { X, Calendar, CreditCard, Banknote, Repeat } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { useLang } from "../../i18n";
import { Button, Input, Select, Modal } from "../../components/ui";
import { a2 } from "../../utils/numbers";

const CATEGORIAS = [
  { value: "transporte", label: "Transporte", icon: "🚌" },
  { value: "salarios", label: "Salarios", icon: "💰" },
  { value: "impuestos", label: "Impuestos", icon: "📋" },
  { value: "alquiler", label: "Alquiler", icon: "🏠" },
  { value: "servicios", label: "Servicios", icon: "⚡" },
  { value: "marketing", label: "Marketing", icon: "📢" },
  { value: "otros", label: "Otros", icon: "📦" },
];

export default function ExpenseForm({
  isOpen,
  onClose,
  onSubmit,
  initialData = null,
  loading = false,
}) {
  const { t } = useLang();
  const [tipo, setTipo] = useState("one_time");
  const [categoria, setCategoria] = useState("otros");
  const [descripcion, setDescripcion] = useState("");
  const [monto, setMonto] = useState("");
  const [fecha, setFecha] = useState("");
  const [fechaFin, setFechaFin] = useState("");
  const [frecuencia, setFrecuencia] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (isOpen) {
      if (initialData) {
        setTipo(initialData.tipo);
        setCategoria(initialData.categoria);
        setDescripcion(initialData.descripcion || "");
        setMonto(initialData.monto.toFixed(2));
        setFecha(initialData.fecha.split(" ")[0]);
        setFechaFin(initialData.fecha_fin || "");
        setFrecuencia(initialData.frecuencia || "");
      } else {
        setTipo("one_time");
        setCategoria("otros");
        setDescripcion("");
        setMonto("");
        setFecha(new Date().toISOString().split("T")[0]);
        setFechaFin("");
        setFrecuencia("");
      }
      setError("");
    }
  }, [isOpen, initialData]);

  const handleSubmit = useCallback(async (e) => {
    e.preventDefault();
    setError("");

    const montoNum = parseFloat(monto);
    if (!monto || isNaN(montoNum) || montoNum <= 0) {
      setError(t("El monto debe ser mayor a 0"));
      return;
    }
    if (!fecha) {
      setError(t("La fecha es obligatoria"));
      return;
    }
    if (tipo === "recurring" && !frecuencia) {
      setError(t("Los gastos recurrentes requieren frecuencia"));
      return;
    }

    try {
      await onSubmit({
        tipo,
        categoria,
        descripcion,
        monto: montoNum,
        fecha,
        fecha_fin: fechaFin || null,
        frecuencia: tipo === "recurring" ? frecuencia : null,
      });
      onClose();
    } catch (err) {
      setError(String(err));
    }
  }, [tipo, categoria, descripcion, monto, fecha, fechaFin, frecuencia, onSubmit, onClose, t]);

  const hoy = new Date().toISOString().split("T")[0];

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title={initialData ? t("Editar Gasto") : t("Nuevo Gasto")}
      size="md"
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <div className="grid grid-cols-2 gap-4">
          <div>
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Tipo")}</label>
            <Select
              value={tipo}
              onChange={(e) => setTipo(e.target.value)}
              options={[
                { value: "one_time", label: t("Gasto Puntual") },
                { value: "recurring", label: t("Gasto Recurrente") },
              ]}
              className="w-full"
            />
          </div>
          <div>
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Categoría")}</label>
            <Select
              value={categoria}
              onChange={(e) => setCategoria(e.target.value)}
              options={CATEGORIAS.map(c => ({ value: c.value, label: `${c.icon} ${t(c.label)}` }))}
              className="w-full"
            />
          </div>
        </div>

        <div>
          <label className="block text-xs font-medium text-surface-400 mb-1">{t("Descripción")}</label>
          <Input
            value={descripcion}
            onChange={(e) => setDescripcion(e.target.value)}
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
              value={monto}
              onChange={(e) => setMonto(e.target.value)}
              placeholder="0.00"
              inputMode="decimal"
            />
          </div>
          <div>
            <label className="block text-xs font-medium text-surface-400 mb-1">{t("Fecha")}</label>
            <Input
              type="date"
              value={fecha}
              onChange={(e) => setFecha(e.target.value)}
              max={hoy}
            />
          </div>
        </div>

        {tipo === "recurring" && (
          <div className="grid grid-cols-2 gap-4 border-t border-surface-700 pt-4">
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Frecuencia")}</label>
              <Select
                value={frecuencia}
                onChange={(e) => setFrecuencia(e.target.value)}
                options={[
                  { value: "monthly", label: t("Mensual") },
                  { value: "quarterly", label: t("Trimestral") },
                  { value: "yearly", label: t("Anual") },
                ]}
                className="w-full"
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-surface-400 mb-1">{t("Fecha Fin (opcional)")}</label>
              <Input
                type="date"
                value={fechaFin}
                onChange={(e) => setFechaFin(e.target.value)}
                min={fecha}
              />
            </div>
          </div>
        )}

        {error && (
          <div className="text-sm text-danger-500 bg-danger-500/10 p-3 rounded-lg">
            {error}
          </div>
        )}

        <div className="flex justify-end gap-3 pt-4 border-t border-surface-700">
          <Button variant="secondary" type="button" onClick={onClose} disabled={loading}>
            {t("Cancelar")}
          </Button>
          <Button variant="primary" type="submit" isLoading={loading}>
            {initialData ? t("Guardar Cambios") : t("Crear Gasto")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}