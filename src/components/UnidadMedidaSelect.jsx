import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, X } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { Button, Input, Select } from "./ui";

// Unidades que se ofrecían antes de existir el catálogo en la base.
const UNIDADES_POR_DEFECTO = ["Unidades", "KG", "Libras", "G", "Litros"];
const OPCION_NUEVA = "__nueva_unidad__";

/**
 * Selector de unidad de medida con catálogo configurable.
 *
 * - Carga `listar_unidades_medida` al montar; si el comando falla, degrada a
 *   las unidades por defecto para no bloquear el formulario.
 * - Ofrece «＋ Nueva unidad…»: despliega un input que llama a `crear_unidad_medida`,
 *   refresca la lista y selecciona la unidad recién creada.
 * - Si `value` no está en el catálogo (producto con unidad personalizada), se
 *   agrega a las opciones para no perder el valor actual.
 *
 * Props: value, onChange(nombre), label?, className?, disabled?
 */
export default function UnidadMedidaSelect({
  value,
  onChange,
  label,
  className = "",
  disabled = false,
}) {
  const { error } = useToast();
  const { t } = useLang();
  const [unidades, setUnidades] = useState([]);
  const [cargando, setCargando] = useState(true);
  const [mostrarNueva, setMostrarNueva] = useState(false);
  const [nueva, setNueva] = useState("");
  const [creando, setCreando] = useState(false);
  // Hubo al menos una carga exitosa (aunque el catálogo haya venido vacío):
  // desde entonces un fallo de refresco ya no debe usar los valores por defecto.
  const cargadoOk = useRef(false);

  const cargar = useCallback(async () => {
    setCargando(true);
    try {
      const lista = await invoke("listar_unidades_medida");
      // Un catálogo vacío es un estado válido: no se resucitan las unidades
      // por defecto (podrían haber sido borradas a propósito).
      cargadoOk.current = true;
      setUnidades((lista || []).map((u) => u.nombre).filter(Boolean));
    } catch {
      // Fallo de carga o de un refresco: conserva lo ya cargado y usa el
      // fallback solo si nunca hubo una carga exitosa.
      if (!cargadoOk.current) {
        setUnidades((prev) => (prev.length ? prev : UNIDADES_POR_DEFECTO));
      }
    } finally {
      setCargando(false);
    }
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  // Un producto puede conservar una unidad que ya no esté en el catálogo.
  const opciones = value && !unidades.includes(value) ? [value, ...unidades] : unidades;

  async function crearUnidad() {
    const nombre = nueva.trim();
    if (!nombre || creando) return;
    setCreando(true);
    try {
      const creada = await invoke("crear_unidad_medida", { nombre });
      onChange(creada.nombre);
      setNueva("");
      setMostrarNueva(false);
      await cargar();
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCreando(false);
    }
  }

  return (
    <div className={className}>
      <Select
        label={label ?? t("Unidad de Medida")}
        value={value ?? ""}
        disabled={disabled || cargando}
        // Con value vacío (producto legado sin unidad) el select mostraría la
        // primera unidad del catálogo aunque el estado siga en "": el
        // placeholder hace que lo mostrado coincida con el estado.
        placeholder={!value ? t("Sin unidad") : undefined}
        onChange={(e) => {
          const v = e.target.value;
          if (v === OPCION_NUEVA) {
            setMostrarNueva(true);
            return;
          }
          onChange(v);
        }}
        options={[
          ...opciones.map((u) => ({ value: u, label: u })),
          { value: OPCION_NUEVA, label: t("＋ Nueva unidad…") },
        ]}
      />
      {mostrarNueva && (
        <div className="mt-2 flex items-end gap-2">
          <Input
            label={t("Nueva unidad de medida")}
            value={nueva}
            onChange={(e) => setNueva(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                crearUnidad();
              } else if (e.key === "Escape") {
                // Solo cancela la creación; sin esto el listener nativo del
                // Modal también cerraría el modal de producto completo.
                e.preventDefault();
                e.stopPropagation();
                setMostrarNueva(false);
                setNueva("");
              }
            }}
            placeholder={t("Ej: Mililitros")}
            autoFocus
            disabled={creando}
          />
          <Button
            type="button"
            icon={Check}
            onClick={crearUnidad}
            isLoading={creando}
            disabled={!nueva.trim()}
          >
            {t("Crear")}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon"
            aria-label={t("Cancelar")}
            onClick={() => { setMostrarNueva(false); setNueva(""); }}
            disabled={creando}
          >
            <X size={16} />
          </Button>
        </div>
      )}
    </div>
  );
}
