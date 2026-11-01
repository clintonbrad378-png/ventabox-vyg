import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Printer, Lock, Wifi, Zap, Bluetooth, Trash2, Search, Image as ImageIcon, Eye } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Select, SectionCard } from "../../components/ui";
import { applyDocumentPage, setTicketWidth } from "../../utils/print";
import { esAndroid, restablecerCacheImpresora } from "../../utils/ticketPrint";

// Las utilidades de aqui espejan el builder ESC/POS del Rust
// (src-tauri/src/commands/escpos.rs) para que la previsualizacion
// muestre exactamente lo que la impresora termica va a imprimir.
const CANDIDATOS_ANCHO = [80, 58];

function truncar(s, n) {
  const limpio = (s || "").replace(/[\u00c0-\u016f]/g, m => (
    { "á":"a","é":"e","í":"i","ó":"o","ú":"u","ñ":"n","Á":"A","É":"E","Í":"I","Ó":"O","Ú":"U","Ñ":"N" }[m] || m
  ));
  let out = limpio.slice(0, n);
  while (out.length < n) out += " ";
  return out;
}

function centrada(s, cols) {
  const t = String(s || "");
  if (t.length >= cols) return [t];
  const pad = Math.floor((cols - t.length) / 2);
  return [" ".repeat(pad) + t];
}

function dos(izq, der, cols) {
  const dL = String(der || "").length;
  const maxIzq = Math.max(0, cols - dL - 1);
  const i = truncar(izq || "", maxIzq).trimEnd();
  const pad = maxIzq - i.length + 1;
  return i + " ".repeat(pad) + der;
}

function cantFmt(n) {
  const v = Number(n) || 0;
  return Math.abs(v - Math.round(v)) < 1e-9 ? v.toFixed(0) : v.toFixed(2);
}

const EJEMPLO = {
  id: 42,
  fecha: "01/11/2026 10:30",
  dependiente: "Ana",
  items: [
    { nombre: "Gaseosa de cola 500 ml", cantidad: 2, precio_unitario: 1.5, subtotal: 3.0 },
    { nombre: "Pan salado de queso", cantidad: 1, precio_unitario: 0.6, subtotal: 0.6 },
    { nombre: "Snack de mani 100 g", cantidad: 3, precio_unitario: 0.4, subtotal: 1.2 },
  ],
  total: 4.8,
  modo_pago: "mixto",
  monto_transferencia: 2.0,
  monto_efectivo: 2.8,
  efectivo_recibido: 3.0,
  cambio: 0.2,
};

// lineas(): espejo fiel de construir_ticket() en Rust
function lineasTicket(p, cols) {
  const L = [];
  const $ = (texto, estilo) => L.push({ texto, estilo });
  const sep = () => L.push({ texto: "-".repeat(cols), estilo: "normal" });
  const vacia = () => L.push({ texto: "", estilo: "normal" });
  const d2 = (iz, de) => L.push({ texto: dos(iz, de, cols), estilo: "normal" });

  L.push({ estilo: "logo" }); // marcador: el logo va renderizado encima
  centrada(p.negocio || "VentaBox Inventario", cols).forEach(t => $(t, "bold"));
  if (p.fecha) centrada(p.fecha, cols).forEach(t => $(t, "normal"));
  centrada(p.id ? `VENTA #${p.id}` : "COMPROBANTE", cols).forEach(t => $(t, "normal"));
  if ((p.dependiente || "").trim()) d2("Atendido por:", truncar(p.dependiente, 20).trimEnd());
  vacia(); sep();
  for (const it of p.items || []) {
    L.push({ texto: truncar(it.nombre, cols).trimEnd(), estilo: "normal" });
    d2(`${cantFmt(it.cantidad)} x $${Number(it.precio_unitario || 0).toFixed(2)}`, `$${Number(it.subtotal || 0).toFixed(2)}`);
  }
  sep();
  // La linea doble (como en Rust) se maqueta a la mitad de columnas ya que
  // GS ! duplica el ancho de cada caracter impreso.
  L.push({
    texto: dos("TOTAL", `$${Number(p.total || 0).toFixed(2)}`, Math.max(10, Math.floor(cols / 2))),
    estilo: "doble",
  });
  if (p.modo_pago === "mixto") d2("Pago", "MIXTO");
  if ((p.efectivo_recibido || 0) > 0) d2("Recibido", `$${Number(p.efectivo_recibido).toFixed(2)}`);
  if ((p.monto_transferencia || 0) > 0) d2("Transferencia", `$${p.monto_transferencia.toFixed(2)}`);
  if ((p.monto_efectivo || 0) > 0) d2("Efectivo", `$${p.monto_efectivo.toFixed(2)}`);
  if ((p.cambio || 0) >= 0) d2("CAMBIO", `$${Number(p.cambio).toFixed(2)}`);
  vacia();
  centrada("Gracias por su compra", cols).forEach(t => $(t, "normal"));
  vacia(); vacia(); vacia();
  return L;
}

function mimeDeBase64(b64) {
  if (b64.startsWith("iVBOR")) return "image/png";
  if (b64.startsWith("/9j/")) return "image/jpeg";
  return "image/png";
}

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
  const [logo, setLogo] = useState(null);
  const [negocio, setNegocio] = useState("VentaBox Inventario");
  const esGerente = auth.modo === "gerente";
  const cols = width === 58 ? 32 : 48;

  useEffect(() => {
    invoke("get_print_width").then(w => setWidth(w)).catch(() => setWidth(80));
    invoke("get_ticket_printer").then(c => {
      setIp(c?.ip || "");
      setPuerto(c?.port ? String(c.port) : "9100");
      setBt(c?.bt || null);
      setBtNombre(c?.bt_nombre || null);
    }).catch(() => {});
    invoke("get_ticket_logo").then(l => l && l.trim().length > 0 && setLogo(l)).catch(() => {});
    invoke("get_business_name").then(n => n && setNegocio(n)).catch(() => {});
  }, []);

  // El ancho se guarda automaticamente al cambiarlo: ya no hace falta
  // pulsar Guardar y no se pierde al cambiar de seccion.
  async function cambiarAncho(row) {
    const num = Number(row);
    setWidth(num);
    try {
      await invoke("set_print_width", { width: num });
      setTicketWidth(num);
      applyDocumentPage();
      success(`${t("Ancho de papel guardado")}: ${num}mm — ${colsDe(num)} ${t("caracteres de ancho")}`);
    } catch (e) {
      error(String(e));
    }
  }

  function colsDe(n) { return Number(n) === 58 ? 32 : 48; }

  async function elegirLogo(e) {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 2_000_000) {
      error(t("El logo no puede superar los 2 MB"));
      return;
    }
    const reader = new FileReader();
    reader.onloadend = async () => {
      try {
        await invoke("set_ticket_logo", { logo: reader.result });
        setLogo(reader.result);
        success(t("Logo del ticket guardado"));
      } catch (err) {
        error(String(err));
      }
    };
    reader.readAsDataURL(file);
  }

  async function quitarLogo() {
    try {
      await invoke("set_ticket_logo", { logo: null });
      setLogo(null);
      success(t("Logo del ticket quitado"));
    } catch (e) {
      error(String(e));
    }
  }

  async function guardar() {
    setSaving(true);
    try {
      const ipLimpia = ip.trim();
      const puertoNum = Number(puerto);
      await invoke("set_ticket_printer", {
        ip: ipLimpia || null,
        port: Number.isFinite(puertoNum) && puertoNum > 0 ? Math.floor(puertoNum) : null,
      });
      restablecerCacheImpresora();
      success(t("Impresora WiFi guardada"));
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

  const lineas = lineasTicket({ ...EJEMPLO, negocio }, cols);
  const logoData = logo ? `data:${mimeDeBase64(logo.slice(0, 12))};base64,${logo}` : null;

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
            onChange={(e) => cambiarAncho(e.target.value)}
            options={CANDIDATOS_ANCHO.map(n => ({
              value: String(n),
              label: `${n}mm — ${n === 58 ? t("(portátil)") : t("(estándar)")} — ${colsDe(n)} ${t("caracteres de ancho")}`,
            }))}
            className="flex-1"
            disabled={!esGerente}
          />
        </div>

        <PreviewTicket lineas={lineas} logoData={logoData} width={width} t={t} />

        <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-3 space-y-3">
          <div className="flex items-center gap-2">
            <ImageIcon size={16} className="text-primary-500" />
            <p className="text-sm font-semibold text-surface-50">{t("Logo del ticket")}</p>
          </div>
          <p className="text-xs text-surface-400">
            {t("Se imprime arriba del nombre del negocio con temperatura térmica (dithering). PNG o JPG, la impresora lo ajusta al ancho del papel.")}
          </p>
          {esGerente && (
            <div className="flex flex-wrap items-center gap-2">
              <label className="inline-block">
                <input type="file" accept="image/png,image/jpeg" className="hidden" onChange={elegirLogo} />
                <span className="inline-flex items-center gap-2 rounded-lg border border-surface-600 px-3 py-2 text-sm text-surface-50 bg-surface-800 hover:bg-surface-700 cursor-pointer">
                  <ImageIcon size={16} />
                  {logo ? t("Cambiar logo") : t("Agregar logo")}
                </span>
              </label>
              {logo && (
                <Button onClick={quitarLogo} icon={Trash2} variant="outline" size="sm" className="text-danger-500 hover:bg-danger-500/10">
                  {t("Quitar logo")}
                </Button>
              )}
              <Button onClick={probar} isLoading={probando} disabled={probando || (!bt && !ip.trim())} icon={Zap} variant="outline" size="sm">
                {probando ? t("Probando...") : t("Probar impresora")}
              </Button>
            </div>
          )}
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
              {t("Guardar impresora WiFi")}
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

function PreviewTicket({ lineas, logoData, width, t }) {
  return (
    <div className="rounded-xl border border-primary-500/30 bg-primary-500/5 p-3 space-y-2">
      <div className="flex items-center gap-2">
        <Eye size={16} className="text-primary-500" />
        <p className="text-sm font-semibold text-surface-50">{t("Previsualización del ticket")}</p>
      </div>
      <p className="text-xs text-surface-400">
        {t("Así sale el ticket en tu impresora: con 58 o 80 mm y con el logo del negocio.")}
      </p>
      <div className="mx-auto max-w-[280px] bg-white text-black rounded-md shadow px-3 py-2 font-mono leading-[1.5]">
        {logoData && (
          <img
            src={logoData}
            alt="logo"
            className="h-16 mx-auto mb-1"
            style={{ filter: "grayscale(1) contrast(1.6) brightness(1.05)" }}
          />
        )}
        {lineas.map((l, i) => (
          l.estilo === "logo" ? null : (
            <div
              key={i}
              className={
                "whitespace-pre text-[12px]" +
                (l.estilo === "doble" ? " text-[17px] font-bold tracking-[0.08em]" : "") +
                (l.estilo === "bold" ? " font-bold text-[13px]" : "")
              }
            >
              {l.texto}
            </div>
          )
        ))}
      </div>
      <p className="text-center text-xs text-surface-500">
        {t("caracteres de ancho")}: {width === 58 ? 32 : 48} — {width}mm
      </p>
    </div>
  );
}
