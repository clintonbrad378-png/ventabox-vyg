import { Modal } from "./Modal";
import { Button } from "./Button";
import { AlertTriangle, AlertCircle, HelpCircle } from "lucide-react";
import { useLang } from "../../i18n";

const variantConfig = {
  danger: { icon: AlertCircle, iconColor: "text-danger-500", bg: "bg-danger-500/10", border: "border-danger-500/20", btn: "danger" },
  warning: { icon: AlertTriangle, iconColor: "text-warning-500", bg: "bg-warning-500/10", border: "border-warning-500/20", btn: "warning" },
  info: { icon: HelpCircle, iconColor: "text-primary-500", bg: "bg-primary-500/10", border: "border-primary-500/20", btn: "primary" },
};

export function ConfirmDialog({
  isOpen,
  onClose,
  onConfirm,
  title,
  message,
  confirmText,
  cancelText,
  variant = "danger",
  isLoading = false,
  icon: CustomIcon,
}) {
  const { t } = useLang();
  const { icon: DefaultIcon, iconColor, bg, border, btn } = variantConfig[variant];
  const Icon = CustomIcon || DefaultIcon;
  const confirmLabel = confirmText ?? t("Confirmar");
  const cancelLabel = cancelText ?? t("Cancelar");

  return (
    <Modal 
      isOpen={isOpen} 
      onClose={() => { if (!isLoading) onClose(); }} 
      title={title} 
      size="sm"
      closeOnOverlayClick={!isLoading}
      className={border}
    >
      <div className="space-y-4">
        <div className={`flex gap-4 p-4 rounded-xl ${bg} border ${border}`}>
          <div className={`flex-shrink-0 ${iconColor}`}>
            <Icon className="w-6 h-6" />
          </div>
          <p className="text-surface-300 text-sm flex-1">{message}</p>
        </div>
        
        <div className="flex justify-end gap-3">
          <Button
            variant="secondary"
            onClick={onClose}
            disabled={isLoading}
          >
            {cancelLabel}
          </Button>
          <Button
            variant={btn}
            onClick={onConfirm}
            isLoading={isLoading}
          >
            {confirmLabel}
          </Button>
        </div>
      </div>
    </Modal>
  );
}