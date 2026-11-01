import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Printer, Lock, Wifi, Zap, Bluetooth, Trash2, Search } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Select, SectionCard } from "../../components/ui";
import { applyDocumentPage, setTicketWidth } from "../../utils/print";
import { esAndroid, restablecerCacheImpresora } from "../../utils/ticketPrint";

export default function PrintSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const [width, setWidth] = useState(80);
  const [ip, setIp] = useState("");
  const [puerto, setPuerto] = useState("9100");
  const [bt, setBt] = useState(null);
  const [btNombre, setBtNombre] = useState(null);
  const [encontrados, setEncontrados] = useState(null);
  const [seleccionado, setSeleccionado] = useState("");
  const [buscando, setBuscando] = useState(false);
  const [saving, setSaving] = useState(false);
  const [probando, setProbando] = useState(false);
  const esGerente = auth.modo === "gerente";

  useEffect(() => {
    invoke("get_print_width").then(w => setWidth(w)).catch(() => setWidth(80));
    invoke("get_ticket_printer").then(c => {
      setIp(c?.ip || "");
      setPuerto(c?.port ? String(c.port) : "9100");
      setBt(c?.bt || null);
      setBtNombre(c?.bt_nombre || null);
    }).catch(() => {});
  }, []);

  async function guardar() {
    setSaving(true);
    try {
      await invoke("set_print_width", { width });
      setTicketWidth(width);
      applyDocumentPage();
      const ipLimpia = ip.trim();
      const puertoNum = Number(puerto);
      await invoke("set_ticket_printer", {
        ip: ipLimpia || null,
        port: Number.isFinite(puertoNum) && puertoNum > 0 ? Math.floor(puertoNum) : null,
      });
      restablecerCacheImpresora();
      success(t("Configuración de impresión guardada (ancho y impresora WiFi)"));
    } catch (e) {
      error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function buscarBt() {
    setBuscando(true);
    try {
      const lista = await invoke("ble_listar_impresoras");
      setEncontrados(lista || []);
      if (!lista || lista.length === 0) {
        error(t("No hay impresoras emparejadas. Empareja la impresora en los ajustes Bluetooth del teléfono y vuelve a buscar."));
      }
    } catch (e) {
      error(String(e));
    } finally {
      setBuscando(false);
    }
  }

  async function usarBt(dir, nombre) {
    try {
      await invoke("set_ticket_printer_bt", { direccion: dir, nombre });
      setBt(dir);
      setBtNombre(nombre);
      restablecerCacheImpresora();
      success(t("Impresora Bluetooth guardada"));
    } catch (e) {
      error(String(e));
    }
  }

  async function quitarBt() {
    try {
      await invoke("set_ticket_printer_bt", { direccion: null, nombre: null });
      setBt(null);
      setBtNombre(null);
      restablecerCacheImpresora();
      success(t("Impresora Bluetooth quitada"));
    } catch (e) {
      error(String(e));
    }
  }

  async function probar() {
    setProbando(true);
    try {
      await invoke("probar_impresora_escpos");
      success(t("Ticket de prueba enviado a la impresora"));
    } catch (e) {
      error(String(e));
    } finally {
      setProbando(false);
    }
  }

  const opcionesBt = (encontrados || []).map(d => ({
    value: d.address,
    label: `${d.nombre} — ${d.address}`,
  }));

  return (
    <SectionCard title={t("Impresión de Tickets")} icon={Printer}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t("Configura el ancho del papel para la impresora térmica de tickets (solo comprobantes de venta). Los inventarios, reportes e historial se imprimen en hoja grande (A4).")}
        </p>
        <div className="flex items-end gap-3">
          <Select
            label={t("Ancho del papel")}
            value={String(width)}
            onChange={(e) => setWidth(Number(e.target.value))}
            options={[
              { value: "80", label: "80mm — " + t("(estándar)") },
              { value: "58", label: "58mm — " + t("(portátil)") },
            ]}
            className="flex-1"
            disabled={!esGerente}
          />
        </div>

        {esAndroid() && (
          <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-3 space-y-3">
            <div className="flex items-center gap-2">
              <Bluetooth size={16} className="text-primary-500" />
              <p className="text-sm font-semibold text-surface-50">{t("Impresora Bluetooth (Android)")}</p>
            </div>
            {bt ? (
              <div className="bg-surface-900/60 rounded-lg p-3 text-sm space-y-1">
                <p><span className="text-surface-400">{t("Impresora guardada:")}</span> <span className="text-surface-50 font-medium">{btNombre || bt}</span></p>
                <p className="text-xs font-mono text-surface-500">{bt}</p>
              </div>
            ) : (
              <p className="text-xs text-surface-400">
                {t("Empareja la impresora en los ajustes Bluetooth del teléfono y búscala aquí. El ticket saldrá con un toque, sin apps externas.")}
              </p>
            )}
            {esGerente && (
              <div className="flex flex-wrap gap-2">
                <Button onClick={buscarBt} isLoading={buscando} disabled={buscando} icon={Search} variant="outline" size="sm">
                  {buscando ? t("Buscando...") : t("Buscar impresoras emparejadas")}
                </Button>
                {bt && (
                  <Button onClick={quitarBt} icon={Trash2} variant="outline" size="sm" className="text-danger-500 hover:bg-danger-500/10">
                    {t("Quitar impresora Bluetooth")}
                  </Button>
                )}
              </div>
            )}
            {esGerente && encontrados !== null && opcionesBt.length === 0 && (
              <p className="text-xs text-warning-400">
                {t("No se encontraron dispositivos emparejados. Empareja la impresora en los ajustes Bluetooth del teléfono y vuelve a buscar.")}
              </p>
            )}
            {esGerente && opcionesBt.length > 0 && (
              <Select
                label={t("Elegir impresora")}
                value={seleccionado}
                onChange={(e) => setSeleccionado(e.target.value)}
                options={[{ value: "", label: t("—") }, ...opcionesBt]}
              />
            )}
            {esGerente && opcionesBt.length > 0 && seleccionado && (
              <Button
                size="sm"
                onClick={() => {
                  const d = (encontrados || []).find(x => x.address === seleccionado);
                  usarBt(seleccionado, d?.nombre);
                }}
              >
                {t("Usar esta impresora")}
              </Button>
            )}
          </div>
        )}

        <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-3 space-y-3">
          <div className="flex items-center gap-2">
            <Wifi size={16} className="text-primary-500" />
            <p className="text-sm font-semibold text-surface-50">{t("Impresora WiFi (ESC/POS)")}</p>
          </div>
          <p className="text-xs text-surface-400">
            {t("Pon la IP de la impresora térmica (mismo router que este dispositivo) para imprimir tickets directo, también desde Android. Déjala vacía para usar el diálogo de impresión del sistema en PC.")}
          </p>
          <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
            <div className="col-span-2 sm:col-span-1">
              <label className="text-xs text-surface-400 block mb-1">{t("IP de la impresora")}</label>
              <input
                type="text"
                inputMode="numeric"
                value={ip}
                onChange={(e) => setIp(e.target.value)}
                placeholder={t("Ej: 192.168.1.100")}
                disabled={!esGerente}
                className="w-full bg-surface-800 border border-surface-600 rounded-lg px-3 py-2 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500 disabled:opacity-50"
              />
            </div>
            <div>
              <label className="text-xs text-surface-400 block mb-1">{t("Puerto")}</label>
              <input
                type="number"
                inputMode="numeric"
                min="1"
                max="65535"
                value={puerto}
                onChange={(e) => setPuerto(e.target.value)}
                placeholder="9100"
                disabled={!esGerente}
                className="w-full bg-surface-800 border border-surface-600 rounded-lg px-3 py-2 text-sm text-surface-50 font-mono focus:outline-none focus:ring-2 focus:ring-primary-500 disabled:opacity-50"
              />
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          {esGerente && (
            <Button onClick={guardar} isLoading={saving} disabled={saving}>
              {t("Guardar")}
            </Button>
          )}
          {esGerente && (
            <Button onClick={probar} isLoading={probando} disabled={probando || (!bt && !ip.trim())} icon={Zap} variant="outline" size="sm">
              {probando ? t("Probando...") : t("Probar impresora")}
            </Button>
          )}
          {!esGerente && (
            <p className="text-xs text-surface-500 flex items-center gap-1">
              <Lock size={12} /> {t("Solo el gerente puede modificar este valor")}
            </p>
          )}
        </div>
      </div>
    </SectionCard>
  );
}
