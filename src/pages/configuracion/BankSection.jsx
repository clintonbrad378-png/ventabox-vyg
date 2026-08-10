import { useState, useEffect } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Smartphone, Lock, QrCode, Trash2, Image, Upload } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Input, SectionCard, Modal } from "../../components/ui";

export default function BankSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [tarjetaCodigo, setTarjetaCodigo] = useState("");
  const [transferenciaLimite, setTransferenciaLimite] = useState(1500);
  const [savingTransfer, setSavingTransfer] = useState(false);
  const [showPinModal, setShowPinModal] = useState(false);
  const [pinInput, setPinInput] = useState("");
  const [qrImagePath, setQrImagePath] = useState(null);
  const [qrPreviewUrl, setQrPreviewUrl] = useState(null);

  useEffect(() => {
    invoke("get_tarjeta_codigo").then(v => { if (v) setTarjetaCodigo(v); }).catch(() => {});
    invoke("get_transferencia_limite").then(v => setTransferenciaLimite(v)).catch(() => {});
    invoke("get_qr_image").then(path => {
      if (path) {
        setQrImagePath(path);
        setQrPreviewUrl(convertFileSrc(path));
      }
    }).catch(() => {});
  }, []);

  async function handleUploadQr() {
    try {
      const selected = await open({
        multiple: false,
        filters: [{ name: t("Imágenes"), extensions: ["png", "jpg", "jpeg", "gif", "webp"] }],
      });
      if (selected) {
        const savedPath = await invoke("save_qr_image", { sourcePath: selected });
        setQrImagePath(savedPath);
        setQrPreviewUrl(convertFileSrc(savedPath));
        success(t("Imagen QR guardada correctamente"));
      }
    } catch (e) {
      error(t("Error al subir imagen: {error}", { error: String(e) }));
    }
  }

  async function handleDeleteQr() {
    try {
      await invoke("delete_qr_image");
      setQrImagePath(null);
      setQrPreviewUrl(null);
      success(t("Imagen QR eliminada"));
    } catch (e) {
      error(t("Error al eliminar imagen: {error}", { error: String(e) }));
    }
  }

  async function saveTransferConfig() {
    try {
      await invoke("set_tarjeta_codigo", { codigo: tarjetaCodigo.trim() });
      await invoke("set_transferencia_limite", { limite: transferenciaLimite });
      success(t("Configuración de transferencia guardada"));
      setShowPinModal(false);
      setPinInput("");
    } catch (e) {
      error(String(e));
    }
  }

  async function handlePinConfirm() {
    if (!pinInput) return;
    try {
      // Si no hay contraseña configurada no existe PIN que verificar.
      if (auth.tienePassword) {
        const ok = await invoke("verify_password", { password: pinInput });
        if (!ok) {
          error(t("PIN incorrecto"));
          setPinInput("");
          return;
        }
      }
      await saveTransferConfig();
    } catch (e) {
      error(String(e));
    }
  }

  return (
    <>
      <SectionCard title={t("Transferencia Bancaria")} icon={Smartphone}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Configura los datos para cobros por transferencia bancaria (pago mixto).")}
          </p>
          <div className="flex gap-6">
            <div className="flex-1 space-y-4">
              <Input
                label={t("Número de tarjeta")}
                value={tarjetaCodigo}
                onChange={(e) => setTarjetaCodigo(e.target.value)}
                placeholder={t("Ej: 1234 5678 9012 3456")}
                disabled={auth.modo !== "gerente"}
              />
              <Input
                label={t("Límite de transferencia (MN)")}
                type="number"
                value={transferenciaLimite}
                onChange={(e) => setTransferenciaLimite(Number(e.target.value))}
                disabled={auth.modo !== "gerente"}
              />
              {auth.modo === "gerente" && (
                <Button
                  onClick={() => {
                    if (auth.tienePassword) {
                      setShowPinModal(true);
                    } else {
                      saveTransferConfig();
                    }
                  }}
                  isLoading={savingTransfer}
                  icon={QrCode}
                  disabled={!tarjetaCodigo.trim()}
                >
                  {t("Guardar configuración")}
                </Button>
              )}
              {auth.modo !== "gerente" && (
                <p className="text-xs text-surface-500 flex items-center gap-1">
                  <Lock size={12} /> {t("Solo el gerente puede modificar estos valores")}
                </p>
              )}
            </div>
            <div className="flex flex-col items-center gap-3">
              {qrPreviewUrl ? (
                <div className="flex flex-col items-center gap-2 p-3 rounded-xl bg-white">
                  <img src={qrPreviewUrl} alt={t("QR de tarjeta")} className="w-[140px] h-[140px] object-contain rounded" />
                  {auth.modo === "gerente" && (
                    <Button variant="ghost" size="sm" leftIcon={Trash2} onClick={handleDeleteQr} className="text-danger-500 hover:text-danger-400">
                      {t("Eliminar")}
                    </Button>
                  )}
                </div>
              ) : (
                <div className="flex flex-col items-center gap-2 p-4 rounded-xl bg-surface-800/50 border border-surface-700">
                  <Image size={48} className="text-surface-600" />
                  <p className="text-xs text-surface-500 text-center">{t("No hay imagen QR cargada")}</p>
                </div>
              )}
              {auth.modo === "gerente" && (
                <Button variant="outline" size="sm" leftIcon={Upload} onClick={handleUploadQr}>
                  {qrPreviewUrl ? t("Cambiar imagen QR") : t("Subir imagen QR")}
                </Button>
              )}
            </div>
          </div>
        </div>
      </SectionCard>

      <Modal
        isOpen={showPinModal}
        onClose={() => { setShowPinModal(false); setPinInput(""); }}
        title={t("Confirmar con contraseña de gerente")}
        size="sm"
      >
        <div className="space-y-4">
          <Input
            type="password"
            value={pinInput}
            onChange={(e) => setPinInput(e.target.value)}
            placeholder={t("Ingresa tu PIN de gerente")}
            autoFocus
          />
          <div className="flex justify-end gap-3">
            <Button variant="secondary" onClick={() => { setShowPinModal(false); setPinInput(""); }}>
              {t("Cancelar")}
            </Button>
            <Button onClick={handlePinConfirm} disabled={!pinInput}>
              {t("Confirmar")}
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
