import { useState } from "react";
import { ChevronDown } from "lucide-react";

// Tarjeta desplegable: agrupa un bloque dentro de una sección
// (p. ej. todo lo del negocio principal separado del resto).
export default function CollapsibleSection({
  title,
  icon: Icon,
  badge = null,
  defaultOpen = true,
  storageKey = null,
  action = null,
  onToggle = null,
  className = "",
  contentClassName = "p-6",
  children,
}) {
  const [open, setOpen] = useState(() => {
    if (!storageKey) return defaultOpen;
    try {
      const guardado = localStorage.getItem(storageKey);
      if (guardado === "1") return true;
      if (guardado === "0") return false;
    } catch { /* sin almacenamiento */ }
    return defaultOpen;
  });

  const alternar = () => {
    const nuevo = !open;
    setOpen(nuevo);
    if (storageKey) {
      try { localStorage.setItem(storageKey, nuevo ? "1" : "0"); } catch { /* sin almacenamiento */ }
    }
    onToggle?.(nuevo);
  };

  return (
    <div className={`rounded-2xl bg-surface-800/50 border border-surface-700 shadow-sm ${className}`}>
      <div className="flex items-center justify-between px-6 py-4 gap-3">
        <button
          type="button"
          onClick={alternar}
          className="flex items-center gap-2 min-w-0 flex-1 text-left"
          aria-expanded={open}
        >
          {Icon && <Icon className="w-5 h-5 text-primary-500 shrink-0" />}
          {title && <h3 className="text-sm font-semibold text-surface-100 truncate">{title}</h3>}
          {badge}
          <ChevronDown
            size={16}
            className={`text-surface-500 shrink-0 transition-transform ${open ? "rotate-180" : ""}`}
          />
        </button>
        {action}
      </div>
      {open && (
        <div className={`${contentClassName} pt-0`}>
          {children}
        </div>
      )}
    </div>
  );
}
