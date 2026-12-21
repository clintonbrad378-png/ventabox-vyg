import { Printer } from "lucide-react";
import { Button, Modal } from "../../components/ui";
import { useLang } from "../../i18n";

// Comprobante legible en pantalla. La impresión térmica/Bluetooth llega en la
// Fase 4: el botón queda visible pero deshabilitado, sin window.print.
export default function ComprobanteModal({
  isOpen,
  onClose,
  titulo = null,
  negocio = "",
  folio = "",
  children,
}) {
  const { t } = useLang();
  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title={titulo || t("Comprobante de Venta")}
      size="md"
    >
      <div className="mb-4 text-center">
        <h2 className="text-lg font-bold text-surface-50">
          {negocio || t("VentaBox Inventario")}
        </h2>
        {folio && <p className="mt-1 font-bold text-primary-500">{folio}</p>}
      </div>

      {children}

      <div className="mt-5 space-y-2 border-t border-surface-700 pt-4">
        <Button variant="primary" icon={Printer} disabled fullWidth>
          {t("Imprimir")}
        </Button>
        <p className="text-center text-[11px] text-surface-500">
          {t("Disponible en la Fase 4 (impresión Bluetooth)")}
        </p>
        <Button variant="secondary" onClick={onClose} fullWidth>
          {t("Cerrar")}
        </Button>
      </div>
    </Modal>
  );
}
