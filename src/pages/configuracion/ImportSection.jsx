import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { FileSpreadsheet, Upload, AlertCircle, CheckCircle2 } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { Button, SectionCard } from "../../components/ui";

export default function ImportSection() {
  const { success, error } = useToast();
  const [importDestino, setImportDestino] = useState("general");
  const [archivo, setArchivo] = useState(null);
  const [importando, setImportando] = useState(false);
  const [resultado, setResultado] = useState(null);

  async function handleSeleccionarArchivo() {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          { name: "Archivos de productos", extensions: ["csv", "xlsx", "xls", "ods"] },
        ],
      });
      if (selected) {
        setArchivo(selected);
        setResultado(null);
      }
    } catch (e) {
      error("Error al seleccionar archivo: " + e);
    }
  }

  async function handleImportar() {
    if (!archivo) return;
    setImportando(true);
    setResultado(null);
    try {
      const res = await invoke("importar_productos", { ruta: archivo, destino: importDestino });
      setResultado(res);
      if (res.errors.length === 0) {
        success(`${res.imported} producto${res.imported !== 1 ? "s" : ""} importado${res.imported !== 1 ? "s" : ""} correctamente`);
      } else {
        success(`${res.imported} producto${res.imported !== 1 ? "s" : ""} importado${res.imported !== 1 ? "s" : ""} con ${res.errors.length} error${res.errors.length !== 1 ? "es" : ""}`);
      }
    } catch (e) {
      error(String(e));
      setResultado({ imported: 0, errors: [String(e)] });
    } finally {
      setImportando(false);
    }
  }

  return (
    <SectionCard title="Importar Productos" icon={FileSpreadsheet}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          Importa productos desde un archivo CSV o Excel. Las columnas deben incluir:
        </p>
        <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-3 text-xs text-surface-400 space-y-1">
          <p><span className="text-primary-400 font-medium">nombre</span> — Nombre del producto <span className="text-danger-500">*</span></p>
          <p><span className="text-primary-400 font-medium">precio_unitario</span> — Precio de costo <span className="text-danger-500">*</span></p>
          <p><span className="text-primary-400 font-medium">precio_venta</span> — Precio de venta <span className="text-warning-500">(requerido para Tienda)</span></p>
          <p><span className="text-surface-300 font-medium">categoria</span> — Categoría (opcional)</p>
          <p><span className="text-surface-300 font-medium">unidad_medida</span> — Unidad (opcional, default "Unidades")</p>
          <p><span className="text-surface-300 font-medium">cantidad</span> — Stock inicial (opcional, default 0)</p>
          <p><span className="text-surface-300 font-medium">stock_minimo</span> — Stock mínimo (opcional, default 0)</p>
        </div>

        <div className="flex gap-3 items-end">
          <div className="flex-1">
            <label className="block text-xs font-medium text-surface-300 mb-1">Destino</label>
            <div className="flex gap-4">
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="radio"
                  name="importDestino"
                  value="general"
                  checked={importDestino === "general"}
                  onChange={() => setImportDestino("general")}
                  className="accent-primary-500"
                />
                <span className="text-sm text-surface-200">Inventario General</span>
              </label>
              <label className="flex items-center gap-2 cursor-pointer">
                <input
                  type="radio"
                  name="importDestino"
                  value="tienda"
                  checked={importDestino === "tienda"}
                  onChange={() => setImportDestino("tienda")}
                  className="accent-primary-500"
                />
                <span className="text-sm text-surface-200">Inventario Tienda</span>
              </label>
            </div>
          </div>
          <Button
            variant="outline"
            icon={Upload}
            onClick={handleSeleccionarArchivo}
            disabled={importando}
          >
            Seleccionar Archivo
          </Button>
        </div>

        {archivo && (
          <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-3 text-sm text-surface-300 flex items-center justify-between">
            <div className="flex items-center gap-2 min-w-0">
              <FileSpreadsheet size={16} className="text-primary-500 shrink-0" />
              <span className="truncate">{archivo}</span>
            </div>
            <Button
              size="sm"
              onClick={handleImportar}
              isLoading={importando}
              disabled={importando}
            >
              {importando ? "Importando..." : "Importar"}
            </Button>
          </div>
        )}

        {resultado && (
          <div className={`rounded-xl p-3 text-sm border ${
            resultado.imported > 0 && resultado.errors.length === 0
              ? "bg-success-500/10 border-success-500/20 text-success-400"
              : resultado.imported > 0
              ? "bg-warning-500/10 border-warning-500/20 text-warning-400"
              : "bg-danger-500/10 border-danger-500/20 text-danger-400"
          }`}>
            <div className="flex items-center gap-2 mb-1">
              {resultado.errors.length === 0
                ? <CheckCircle2 size={16} className="shrink-0" />
                : <AlertCircle size={16} className="shrink-0" />
              }
              <span className="font-medium">
                {resultado.imported} producto{resultado.imported !== 1 ? "s" : ""} importado{resultado.imported !== 1 ? "s" : ""}
                {resultado.errors.length > 0 && `, ${resultado.errors.length} error${resultado.errors.length !== 1 ? "es" : ""}`}
              </span>
            </div>
            {resultado.errors.length > 0 && (
              <div className="max-h-32 overflow-y-auto space-y-0.5 mt-1">
                {resultado.errors.map((err, idx) => (
                  <p key={idx} className="text-xs text-danger-400/80">⚠ {err}</p>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </SectionCard>
  );
}