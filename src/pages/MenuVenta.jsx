import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Printer, RefreshCw } from "lucide-react";
import { useLang, localeLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { Button, Modal } from "../components/ui";
import { applyDocumentPage } from "../utils/print";

export default function MenuVenta() {
  const { t, lang } = useLang();
  const [items, setItems] = useState([]);
  const [loading, setLoading] = useState(true);
  const [showPreview, setShowPreview] = useState(false);
  const [printing, setPrinting] = useState(false);

  const cargar = useCallback(async () => {
    setLoading(true);
    try {
      setItems(await invoke("listar_inventario_tienda"));
    } catch (e) {
      console.error(e);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { cargar(); }, [cargar]);

  const handlePrint = () => {
    setPrinting(true);
    setTimeout(() => {
      // Hoja grande (A4): formulario de papel para llenar a mano.
      applyDocumentPage();
      window.print();
      setPrinting(false);
    }, 100);
  };

  function printPreview() {
    setShowPreview(true);
  }

  return (
    <div className="space-y-6 h-[calc(100vh-120px)] flex flex-col">
      <div className="flex items-center justify-between gap-4 shrink-0">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight">{t("Menú Venta")}</h2>
          <p className="text-surface-500 text-sm mt-1">{t("Formulario imprimible para registro de ventas")}</p>
        </div>
        <div className="flex gap-2">
          <Button variant="outline" icon={RefreshCw} onClick={cargar} disabled={loading}>
            {t("Actualizar")}
          </Button>
          <Button variant="primary" icon={Printer} onClick={printPreview} disabled={loading}>
            {t("Imprimir")}
          </Button>
        </div>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto">
        {loading ? (
          <div className="animate-pulse space-y-3">
            {[1,2,3,4,5].map(i => (
              <div key={i} className="h-12 bg-surface-800 rounded-xl" />
            ))}
          </div>
        ) : items.length === 0 ? (
          <div className="text-center py-12 text-surface-500">
            <Printer className="w-14 h-14 mx-auto mb-3 opacity-50" />
            <p>{t("No hay productos en la tienda")}</p>
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead>
                <tr className="border-b border-surface-700">
                  <th className="text-left py-3 px-4 text-surface-400 font-medium">{t("Producto")}</th>
                  <th className="text-right py-3 px-4 text-surface-400 font-medium">{t("Cant. Actual")}</th>
                  <th className="text-center py-3 px-4 text-surface-400 font-medium">{t("Entrante")}</th>
                  <th className="text-right py-3 px-4 text-surface-400 font-medium">{t("Precio Venta")}</th>
                  <th className="text-center py-3 px-4 text-surface-400 font-medium">{t("Cant. Vendida")}</th>
                  <th className="text-right py-3 px-4 text-surface-400 font-medium">{t("Subtotal")}</th>
                </tr>
              </thead>
              <tbody>
                {items.map((item) => (
                  <tr key={item.id} className="border-b border-surface-700/50">
                    <td className="py-3 px-4 text-surface-50 font-medium">{item.nombre}</td>
                    <td className="py-3 px-4 text-right text-surface-300 font-mono">{fmt2(item.cantidad)} <span className="text-surface-500 text-xs">{item.unidad_medida}</span></td>
                    <td className="py-3 px-4 text-center text-surface-600">________</td>
                    <td className="py-3 px-4 text-right text-primary-500 font-mono font-semibold">${item.precio_venta.toFixed(2)}</td>
                    <td className="py-3 px-4 text-center text-surface-600">________</td>
                    <td className="py-3 px-4 text-right text-surface-600">________</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr className="border-t-2 border-surface-700 font-bold text-surface-50">
                  <td colSpan={4} className="py-4 px-4 text-right text-lg">{t("Total")}</td>
                  <td className="py-4 px-4 text-center text-surface-600">________</td>
                  <td className="py-4 px-4 text-right text-surface-600">________</td>
                </tr>
              </tfoot>
            </table>
          </div>
        )}
      </div>

      <Modal
        isOpen={showPreview}
        onClose={() => setShowPreview(false)}
        title={t("Vista previa - Menú Venta")}
        size="xl"
      >
        <div className="print-area">
          <div className="mb-6 text-center">
            <h2 className="text-2xl font-bold text-surface-50">{t("Menú Venta")}</h2>
            <p className="text-surface-400 text-sm mt-1">{t("Formulario de registro de ventas — {fecha}", { fecha: new Date().toLocaleDateString(localeLang(lang)) })}</p>
          </div>
          <table className="w-full text-sm">
            <thead>
              <tr className="border-b border-surface-700">
                <th className="text-left py-3 text-surface-400 font-medium">{t("Producto")}</th>
                <th className="text-right py-3 text-surface-400 font-medium">{t("Cant. Actual")}</th>
                <th className="text-center py-3 text-surface-400 font-medium">{t("Entrante")}</th>
                <th className="text-right py-3 text-surface-400 font-medium">{t("Precio Venta")}</th>
                <th className="text-center py-3 text-surface-400 font-medium">{t("Cant. Vendida")}</th>
                <th className="text-right py-3 text-surface-400 font-medium">{t("Subtotal")}</th>
              </tr>
            </thead>
            <tbody>
              {items.map((item) => (
                <tr key={item.id} className="border-b border-surface-700/50">
                  <td className="py-3 text-surface-50">{item.nombre}</td>
                  <td className="py-3 text-right text-surface-300 font-mono">{fmt2(item.cantidad)} <span className="text-surface-500 text-xs">{item.unidad_medida}</span></td>
                  <td className="py-3 text-center text-surface-600">________</td>
                  <td className="py-3 text-right text-primary-500 font-mono font-semibold">${item.precio_venta.toFixed(2)}</td>
                  <td className="py-3 text-center text-surface-600">________</td>
                  <td className="py-3 text-right text-surface-600">________</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr className="border-t-2 border-surface-700 font-bold text-surface-50">
                <td colSpan={4} className="py-4 text-right text-lg">{t("Total")}</td>
                <td className="py-4 text-center text-surface-600">________</td>
                <td className="py-4 text-right text-surface-600">________</td>
              </tr>
            </tfoot>
          </table>
        </div>
        <div className="flex justify-end gap-3 mt-6 pt-4 border-t border-surface-700">
          <Button variant="secondary" onClick={() => setShowPreview(false)}>{t("Cerrar")}</Button>
          <Button variant="primary" icon={Printer} onClick={handlePrint} isLoading={printing}>
            {printing ? t("Preparando...") : t("Imprimir")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
