import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Smartphone,
  Wifi,
  Monitor,
  Play,
  Square,
  RefreshCcw,
  Search,
  Send,
  QrCode,
  CheckCircle2,
  XCircle,
} from "lucide-react";
import { QRCodeCanvas } from "qrcode.react";
import { useToast } from "@hooks/useToast";
import { useDevice } from "@hooks/useResponsive";
import { useLang } from "../../i18n";
import { Badge, Button, Input, SectionCard } from "../../components/ui";
import WifiAutoControls from "./WifiAutoControls";

function Monospace({ children, className = "" }) {
  return (
    <span className={`font-mono text-surface-100 bg-surface-900/70 px-2 py-0.5 rounded-lg ${className}`}>
      {children}
    </span>
  );
}

function resumenSincro(r, t) {
  const partes = [];
  if (r.ambito === "negocio" && r.negocio) {
    partes.push(t("Inventario del negocio «{negocio}»", { negocio: r.negocio }));
  }
  if (r.ventas_enviadas > 0 || r.ventas_fallidas > 0) {
    partes.push(`${r.ventas_enviadas} venta(s) enviada(s)${r.ventas_fallidas ? `, ${r.ventas_fallidas} con error` : ""}`);
  }
  if (r.productos_creados > 0) partes.push(`${r.productos_creados} producto(s) nuevo(s)`);
  if (r.productos_actualizados > 0) partes.push(`${r.productos_actualizados} actualizado(s)`);
  if (r.productos_reactivados > 0) partes.push(`${r.productos_reactivados} reactivado(s)`);
  if (r.productos_desactivados > 0) partes.push(`${r.productos_desactivados} desactivado(s)`);
  if (r.stock_actualizado > 0) partes.push(`${r.stock_actualizado} stock(s) ajustado(s)`);
  if (r.limite_transferencia != null) partes.push(`Límite de transferencia: ${r.limite_transferencia}`);
  return partes.join(" · ") || "Sin cambios pendientes";
}

export default function WifiSection() {
  const { success, error, info } = useToast();
  const { t } = useLang();
  const { esMovil } = useDevice();

  const [modo, setModo] = useState(null);
  const [servidor, setServidor] = useState({ activo: false, puerto: 0, pin: "", ips: [] });
  const [iniciando, setIniciando] = useState(false);

  const [destino, setDestino] = useState({ ip: "", puerto: "14551", pin: "" });
  const [guardado, setGuardado] = useState(null);
  const [probando, setProbando] = useState(false);
  const [probarResultado, setProbarResultado] = useState(null);
  const [enviando, setEnviando] = useState(false);
  const [resultadoEnvio, setResultadoEnvio] = useState(null);
  const [pendientes, setPendientes] = useState(null);
  const [sincronizando, setSincronizando] = useState(false);
  const [resultadoSincro, setResultadoSincro] = useState(null);
  const [errorSincro, setErrorSincro] = useState(null);
  const [buscandoPC, setBuscandoPC] = useState(false);
  const [encontrados, setEncontrados] = useState([]);
  const [dispositivos, setDispositivos] = useState([]);

  useEffect(() => {
    setModo(esMovil ? "enviar" : "recibir");
  }, [esMovil]);

  const refrescarServidor = useCallback(() => {
    invoke("lan_servidor_estado")
      .then(setServidor)
      .catch(() => {});
  }, []);

  const refrescarPendientes = useCallback(() => {
    invoke("lan_ventas_pendientes")
      .then(setPendientes)
      .catch(() => {});
  }, []);

  const refrescarDispositivos = useCallback(() => {
    invoke("lan_dispositivos_conectados")
      .then(setDispositivos)
      .catch(() => {});
  }, []);

  useEffect(() => {
    invoke("lan_obtener_servidor")
      .then((g) => {
        if (g) {
          setGuardado(g);
          setDestino({ ip: g.ip, puerto: String(g.puerto), pin: g.pin });
        }
      })
      .catch(() => {});
    refrescarServidor();
    refrescarPendientes();
    refrescarDispositivos();
    // El motor automático de Rust (y el servidor) anuncian los dispositivos
    // conectados con eventos; basta refrescar al recibirse.
    const quitar = listen("lan-dispositivo-conectado", refrescarDispositivos);
    return () => {
      quitar.then((fn) => fn()).catch(() => {});
    };
  }, [refrescarServidor, refrescarPendientes, refrescarDispositivos]);

  async function iniciarServidor() {
    setIniciando(true);
    try {
      const estado = await invoke("lan_servidor_iniciar");
      setServidor(estado);
      success(t("Servidor de transferencia activo"));
    } catch (e) {
      error(String(e));
    } finally {
      setIniciando(false);
    }
  }

  async function detenerServidor() {
    try {
      await invoke("lan_servidor_detener");
      refrescarServidor();
      success(t("Servidor de transferencia detenido"));
    } catch (e) {
      error(String(e));
    }
  }

  async function probar() {
    setProbando(true);
    setProbarResultado(null);
    try {
      const destinoLimpio = {
        ip: destino.ip.trim(),
        puerto: Number(destino.puerto),
        pin: destino.pin.trim(),
      };
      const r = await invoke("lan_probar_conexion", { destino: destinoLimpio });
      setProbarResultado({ ok: true, negocio: r.negocio });
    } catch (e) {
      setProbarResultado({ ok: false, mensaje: String(e) });
    } finally {
      setProbando(false);
    }
  }

  async function guardar() {
    try {
      const destinoLimpio = {
        ip: destino.ip.trim(),
        puerto: Number(destino.puerto),
        pin: destino.pin.trim(),
      };
      await invoke("lan_guardar_servidor", { destino: destinoLimpio });
      setGuardado(destinoLimpio);
      success(t("Servidor guardado: la próxima vez se cargará solo"));
    } catch (e) {
      error(String(e));
    }
  }

  // Sonda UDP por la red buscando la computadora con el servidor abierto;
  // sirve en ambos modos (en el teléfono ahorra transcribir IP/PIN a mano).
  async function buscarPC() {
    setBuscandoPC(true);
    setEncontrados([]);
    try {
      const lista = await invoke("lan_descubrir_servidor", { duracionMs: 2500 });
      setEncontrados(lista || []);
      if (!lista || lista.length === 0) {
        info(t("No se encontró ninguna computadora con el servidor abierto en esta red"));
      }
    } catch (e) {
      error(String(e));
    } finally {
      setBuscandoPC(false);
    }
  }

  async function usarEncontrado(serv) {
    const objetivo = { ip: serv.ip, puerto: serv.puerto, pin: serv.pin };
    setDestino({ ip: serv.ip, puerto: String(serv.puerto), pin: serv.pin });
    try {
      await invoke("lan_guardar_servidor", { destino: objetivo });
      setGuardado(objetivo);
      success(t("Destino guardado: {ip} · {negocio}", { ip: serv.ip, negocio: serv.negocio }));
    } catch (e) {
      error(String(e));
    }
  }

  async function enviar() {
    setEnviando(true);
    setResultadoEnvio(null);
    try {
      const destinoLimpio = {
        ip: destino.ip.trim(),
        puerto: Number(destino.puerto),
        pin: destino.pin.trim(),
      };
      const r = await invoke("lan_enviar_ventas", { destino: destinoLimpio });
      setResultadoEnvio(r);
      if (r.fallidas === 0 && r.enviadas >= 0) {
        success(t("Envío completado: {n} venta(s) nueva(s) recibida(s)", { n: r.enviadas }));
      }
      refrescarPendientes();
      // Tras el envío, baja automáticamente los cambios del gerente: precios,
      // productos, stock y configuración de la computadora.
      await sincronizar(destinoLimpio);
    } catch (e) {
      error(String(e));
    } finally {
      setEnviando(false);
    }
  }

  async function sincronizar(destinoLimpio = null) {
    setSincronizando(true);
    setErrorSincro(null);
    try {
      const d = destinoLimpio ?? {
        ip: destino.ip.trim(),
        puerto: Number(destino.puerto),
        pin: destino.pin.trim(),
      };
      const r = await invoke("lan_sincronizar_catalogo", { destino: d });
      setResultadoSincro(r);
      success(t("Sincronización con la computadora: {resumen}", { resumen: resumenSincro(r, t) }));
      refrescarPendientes();
    } catch (e) {
      setErrorSincro(String(e));
      setResultadoSincro(null);
    } finally {
      setSincronizando(false);
    }
  }

  const codigoQr = servidor.activo && servidor.ips.length > 0
    ? `ventabox-wifi|${servidor.ips[0]}|${servidor.puerto}|${servidor.pin}`
    : null;

  return (
    <SectionCard title={t("Ventas por WiFi (turno móvil)")} icon={Wifi}>
      <div className="space-y-4">
        <p className="text-sm text-surface-400">
          {t(
            "Los dependientes venden desde el teléfono; al terminar el turno, activa el punto de acceso WiFi del teléfono y conecta la computadora a esa red; desde esta misma app en la computadora se reciben las ventas (se descuenta el stock, se suma a la caja y queda en el historial). La sincronización ahora es en ambos sentidos: los cambios que el gerente haga en la computadora (productos nuevos o editados, precios, stock de la tienda o del negocio asignado y límite de transferencia) se bajan al teléfono con «Sincronizar con la computadora» y de manera automática después de cada envío."
          )}
        </p>

        <div className="flex gap-2">
          <Button
            variant={modo === "recibir" ? "primary" : "secondary"}
            size="sm"
            icon={Monitor}
            onClick={() => setModo("recibir")}
          >
            {t("Recibir en computadora")}
          </Button>
          <Button
            variant={modo === "enviar" ? "primary" : "secondary"}
            size="sm"
            icon={Smartphone}
            onClick={() => setModo("enviar")}
          >
            {t("Enviar desde teléfono")}
          </Button>
        </div>

        {modo === "recibir" && (
          <div className="space-y-4">
            <ol className="text-sm text-surface-400 list-decimal list-inside space-y-1">
              <li>{t("Activa el punto de acceso WiFi del teléfono (en Android: Ajustes → Red e Internet → Zona Wi-Fi / Punto de acceso móvil).")}</li>
              <li>{t("Conecta esta computadora a la red WiFi del teléfono.")}</li>
              <li>{t("Inicia el servidor aquí abajo y en el teléfono abre «Enviar desde teléfono» con la IP, el puerto y el PIN de esta pantalla.")}</li>
            </ol>

            <div className="flex flex-wrap gap-2">
              {!servidor.activo ? (
                <Button icon={Play} onClick={iniciarServidor} isLoading={iniciando} disabled={iniciando}>
                  {t("Iniciar servidor de transferencia")}
                </Button>
              ) : (
                <Button variant="danger" icon={Square} onClick={detenerServidor}>
                  {t("Detener servidor")}
                </Button>
              )}
              <Button variant="ghost" icon={RefreshCcw} size="sm" onClick={refrescarServidor}>
                {t("Actualizar")}
              </Button>
            </div>

            {servidor.activo ? (
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-3">
                <div className="grid gap-2 text-sm">
                  <div>
                    <span className="text-surface-500">{t("IP")}: </span>
                    {servidor.ips.length > 0
                      ? servidor.ips.map((ip) => <Monospace key={ip}>{ip}</Monospace>)
                      : <span className="text-surface-500">{t("sin red conectada")}</span>}
                    {servidor.ips.length > 1 && (
                      <p className="text-xs text-surface-500 mt-1">
                        {t("Si hay varias IPs, usa la de la red del teléfono (la primera de la lista).")}
                      </p>
                    )}
                  </div>
                  <div>
                    <span className="text-surface-500">{t("Puerto")}: </span>
                    <Monospace>{servidor.puerto}</Monospace>
                  </div>
                  <div>
                    <span className="text-surface-500">{t("PIN de sesión")}: </span>
                    <Monospace className="text-lg tracking-widest">{servidor.pin}</Monospace>
                  </div>
                </div>
                {codigoQr && (
                  <div className="flex items-center gap-3">
                    <div className="bg-white p-2 rounded-lg">
                      <QRCodeCanvas value={codigoQr} size={96} />
                    </div>
                    <p className="text-xs text-surface-500 flex items-start gap-2">
                      <QrCode size={40} className="text-surface-600" />
                      {t("Código de conexión: puede escanearse con cualquier lector de códigos para transcribirlo al teléfono.")}
                    </p>
                  </div>
                )}
                <Badge variant="secondary" dot>{t("Esperando teléfonos…")}</Badge>
                <p className="text-xs text-surface-500">
                  {t(
                    "Mientras este servidor está activo, los teléfonos también pueden pedir los cambios hechos aquí: botón «Sincronizar con la computadora» en su app (o al terminar de enviar sus ventas). Se comparte catálogo, precios, inventario (de la tienda principal o del negocio asignado al punto) y el límite de transferencia."
                  )}
                </p>
                {dispositivos.length > 0 && (
                  <div className="space-y-1 border-t border-surface-700 pt-2">
                    <p className="text-xs text-surface-400 font-semibold">
                      {t("Dispositivos detectados en esta sesión")}
                    </p>
                    {dispositivos.map((d) => (
                      <p key={d.id} className="text-xs text-surface-500">
                        {d.nombre || d.id} · <Monospace className="text-xs">{d.ip}</Monospace> · {t("{n} contacto(s)", { n: d.veces })}
                        {d.negocio_id > 0 && d.negocio_nombre ? (
                          <> · {t("Punto: {nombre}", { nombre: d.negocio_nombre })}</>
                        ) : null}
                        <> · {d.en_linea
                          ? <span className="text-success-500">{t("En línea")}</span>
                          : <span className="text-surface-400">{t("Desconectado")}</span>}</>
                      </p>
                    ))}
                  </div>
                )}
              </div>
            ) : (
              <p className="text-sm text-surface-500">{t("El servidor está detenido.")}</p>
            )}
          </div>
        )}

        {modo === "enviar" && (
          <div className="space-y-4">
            <div className="flex items-center justify-between gap-2">
              <p className="text-sm text-surface-400">
                {t("Activa el punto de acceso de este teléfono, conecta la computadora a esa red y, en la computadora, abre «Recibir en computadora» e inicia el servidor. Después envía las ventas del turno y sincroniza para bajar los cambios que el gerente haya hecho: productos, precios, stock y configuración (también se baja automáticamente al completar un envío).")}
              </p>
              <Button variant="ghost" size="sm" icon={RefreshCcw} onClick={refrescarPendientes}>
                {t("Actualizar")}
              </Button>
            </div>

            <div className="grid gap-3 sm:grid-cols-3">
              <Input
                label={t("IP de la computadora")}
                placeholder="192.168.1.10"
                value={destino.ip}
                onChange={(e) => setDestino({ ...destino, ip: e.target.value })}
                inputMode="decimal"
              />
              <Input
                label={t("Puerto")}
                value={destino.puerto}
                onChange={(e) => setDestino({ ...destino, puerto: e.target.value.replace(/\D/g, "") })}
                inputMode="numeric"
              />
              <Input
                label={t("PIN de sesión")}
                placeholder="000000"
                value={destino.pin}
                onChange={(e) => setDestino({ ...destino, pin: e.target.value })}
                inputMode="numeric"
              />
            </div>

            <div className="flex flex-wrap gap-2">
              <Button variant="secondary" size="sm" onClick={probar} isLoading={probando} disabled={probando}>
                {t("Probar conexión")}
              </Button>
              <Button variant="ghost" size="sm" onClick={guardar}>
                {t("Guardar datos del servidor")}
              </Button>
              <Button
                icon={Send}
                onClick={enviar}
                isLoading={enviando}
                disabled={enviando || sincronizando || !pendientes || pendientes.cantidad === 0}
              >
                {pendientes?.cantidad
                  ? t("Enviar {n} venta(s)", { n: pendientes.cantidad })
                  : t("No hay ventas pendientes")}
              </Button>
              <Button
                variant="outline"
                icon={RefreshCcw}
                onClick={() => sincronizar()}
                isLoading={sincronizando}
                disabled={sincronizando || enviando}
              >
                {t("Sincronizar con la computadora")}
              </Button>
              <Button
                variant="secondary"
                size="sm"
                icon={Search}
                onClick={buscarPC}
                isLoading={buscandoPC}
                disabled={buscandoPC}
              >
                {t("Buscar PC en la red")}
              </Button>
            </div>

            {encontrados.length > 0 && (
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-2">
                <p className="text-sm font-semibold text-surface-200">
                  {t("Computadoras encontradas en la red")}
                </p>
                {encontrados.map((s, i) => (
                  <div
                    key={`${s.ip}-${s.puerto}-${i}`}
                    className="flex flex-wrap items-center justify-between gap-2 text-xs border-t border-surface-700 pt-2 first:border-0 first:pt-0"
                  >
                    <span className="text-surface-400">
                      <span className="text-surface-200">{s.negocio || "VentaBox"}</span>
                      {" · "}
                      <Monospace className="text-xs">{s.ip}:{s.puerto}</Monospace>
                      {s.pin ? <> · PIN <Monospace className="text-xs">{s.pin}</Monospace></> : null}
                    </span>
                    <Button size="sm" variant="ghost" onClick={() => usarEncontrado(s)}>
                      {t("Usar")}
                    </Button>
                  </div>
                ))}
              </div>
            )}

            {probarResultado && (
              <div className="text-sm flex items-center gap-2">
                {probarResultado.ok ? (
                  <>
                    <CheckCircle2 size={16} className="text-success-500" />
                    <span className="text-surface-300">
                      {t("Conectado a {negocio}", { negocio: probarResultado.negocio })}
                    </span>
                  </>
                ) : (
                  <>
                    <XCircle size={16} className="text-danger-500" />
                    <span className="text-danger-400">{probarResultado.mensaje}</span>
                  </>
                )}
              </div>
            )}

            {resultadoEnvio && (
              <div className="text-xs text-surface-400 space-y-1">
                {resultadoEnvio.detalles.map((d, i) => (
                  <p key={`env-${i}`}>{d}</p>
                ))}
              </div>
            )}

            {(resultadoSincro || errorSincro) && (
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-2 text-xs">
                <div className="flex items-center gap-2 text-sm">
                  <CheckCircle2 size={16} className={errorSincro ? "text-warning-500" : "text-success-500"} />
                  <span className="text-surface-200 font-semibold">{t("Actualización desde la computadora")}</span>
                </div>
                {errorSincro ? (
                  <p className="text-danger-400">{errorSincro}</p>
                ) : (
                  <>
                    <p className="text-surface-300">{resumenSincro(resultadoSincro, t)}</p>
                    {resultadoSincro.detalles?.length > 0 && (
                      <div className="text-surface-400 space-y-1">
                        {resultadoSincro.detalles.map((d, i) => (
                          <p key={`sync-${i}`}>{d}</p>
                        ))}
                      </div>
                    )}
                  </>
                )}
              </div>
            )}

            <WifiAutoControls />

            {pendientes && (
              <div className="rounded-xl border border-surface-700 bg-surface-900/40 p-4 space-y-3">
                <div className="flex items-center justify-between text-sm">
                  <span className="text-surface-400">{t("Ventas sin enviar")}</span>
                  <span className="font-semibold text-surface-100">
                    {pendientes.cantidad} · ${pendientes.total.toFixed(2)}
                  </span>
                </div>
                {pendientes.ventas.slice(0, 10).map((venta) => (
                  <div key={venta.id} className="text-xs text-surface-500 border-t border-surface-700 pt-2">
                    <div className="flex justify-between">
                      <span>#{venta.id} · {venta.fecha}</span>
                      <span>${venta.total.toFixed(2)} · {venta.modo_pago}</span>
                    </div>
                    <div className="text-surface-600 pl-2">
                      {venta.items.map((it) => `${it.cantidad}x ${it.nombre}`).join(", ").slice(0, 90)}
                      {venta.items.length > 3 ? "…" : ""}
                    </div>
                  </div>
                ))}
                <p className="text-xs text-surface-600 pt-2">
                  {t("ID de este dispositivo")}: <Monospace className="text-xs">{pendientes.dispositivo_id}</Monospace>
                </p>
              </div>
            )}
          </div>
        )}
      </div>
    </SectionCard>
  );
}
