import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { FileSpreadsheet, Upload, AlertCircle, CheckCircle2 } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../../i18n";
import { Button, SectionCard } from "../../components/ui";

export default function ImportSection() {
  const { success, error } = useToast();
  const { t, tr } = useLang();
  const [importDestino, setImportDestino] = useState("general");
  const [archivo, setArchivo] = useState(null);
  const [importando, setImportando] = useState(false);
  const [resultado, setResultado] = useState(null);

  async function handleSeleccionarArchivo() {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          { name: t("Archivos de productos"), extensions: ["csv", "xlsx", "xls", "ods"] },
        ],
      });
      if (selected) {
        setArchivo(selected);
        setResultado(null);
      }
    } catch (e) {
      error(t("Error al seleccionar archivo: {err}", { err: String(e) }));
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
        success(t("{n} producto(s) importado(s) correctamente", { n: res.imported }));
      } else {
        success(t("{n} producto(s) importado(s) con {m} error(es)", { n: res.imported, m: res.errors.length }));
      }
    } catch (e) {
      error(String(e));
      setResultado({ imported: 0, errors: [String(e)] });
    } finally {
      setImportando(false);
    }
  }

  function pluralImported(n) {
    return t("{n} producto(s) importado(s)", { n });
  }

  function pluralErrors(m) {
    return m > 0 ? `, ${t("{m} error(es)", { m })}` : "";
  }

  return (
    <SectionCard title={t("Importar Productos")} icon={FileSpreadsheet}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Importa productos desde un archivo CSV o Excel. Las columnas deben incluir:")}
        </p>
        <div className="rounded-xl bg-surface-800/50 border border-surface-700 p-3 text-xs text-surface-400 space-y-1">
          <p><span className="text-primary-400 font-medium">nombre</span> — {t("Nombre del producto")} <span className="text-danger-500">*</span></p>
          <p><span className="text-primary-400 font-medium">precio_unitario</span> — {t("Precio de costo")} <span className="text-danger-500">*</span></p>
          <p><span className="text-primary-400 font-medium">precio_venta</span> — {t("Precio de venta (requerido para Tienda)")}</p>
          <p><span className="text-surface-300 font-medium">categoria</span> — {t("Categoría (opcional)")}</p>
          <p><span className="text-surface-300 font-medium">unidad_medida</span> — {t("Unidad (opcional, default \"Unidades\")")}</p>
          <p><span className="text-surface-300 font-medium">cantidad</span> — {t("Stock inicial (opcional, default 0)")}</p>
          <p><span className="text-surface-300 font-medium">stock_minimo</span> — {t("Stock mínimo (opcional, default 0)")}</p>
        </div>

        <div className="flex gap-3 items-end">
          <div className="flex-1">
            <label className="block text-xs font-medium text-surface-300 mb-1">{t("Destino")}</label>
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
                <span className="text-sm text-surface-200">{t("Inventario General")}</span>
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
                <span className="text-sm text-surface-200">{t("Inventario Tienda")}</span>
              </label>
            </div>
          </div>
          <Button
            variant="outline"
            icon={Upload}
            onClick={handleSeleccionarArchivo}
            disabled={importando}
          >
            {t("Seleccionar Archivo")}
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
              {importando ? t("Importando...") : t("Importar")}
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
                {pluralImported(resultado.imported)}
                {pluralErrors(resultado.errors.length)}
              </span>
            </div>
            {resultado.errors.length > 0 && (
              <div className="max-h-32 overflow-y-auto space-y-0.5 mt-1">
                {resultado.errors.map((err, idx) => (
                  <p key={idx} className="text-xs text-danger-400/80">⚠ {tr(err)}</p>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </SectionCard>
  );
}