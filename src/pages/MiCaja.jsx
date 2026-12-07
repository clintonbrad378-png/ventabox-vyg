import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Wallet, RefreshCw, Banknote, CreditCard, ShoppingCart, AlertCircle, Lock, Package, Filter } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { fechaLocal } from "../utils/date";
import WifiCajaCard from "./components/WifiCajaCard";
import {
  Button, Input, Select, SectionCard, Badge,
  Table, TableHeader, TableBody, TableRow, TableFooter, Th, Td, KpiCard, PageHeader, CollapsibleSection, EmptyState,
} from "../components/ui";

const STORAGE_EXISTENCIAS = "vb_caja_existencias";

function hoyISO() {
  return fechaLocal();
}

function horaCorta(createdAt) {
  return (createdAt || "").slice(11, 16);
}

function badgePago(modo) {
  if (modo === "transferencia") return { variant: "primary", label: "Transferencia" };
  if (modo === "mixto") return { variant: "warning", label: "Mixto" };
  if (modo === "credito") return { variant: "secondary", label: "Crédito" };
  return { variant: "success", label: "Efectivo" };
}

export default function MiCaja() {
  const { error } = useToast();
  const { t } = useLang();
  const [fecha, setFecha] = useState(hoyISO());
  const [dependiente, setDependiente] = useState("");
  const [caja, setCaja] = useState(null);
  const [loading, setLoading] = useState(true);
  const [soloVendidas, setSoloVendidas] = useState(false);
  const [existencias, setExistencias] = useState([]);
  const [cargandoExistencias, setCargandoExistencias] = useState(false);

  const cargar = useCallback(async (f = fecha, dep = dependiente) => {
    setLoading(true);
    try {
      const res = await invoke("resumen_caja", {
        fecha: f,
        dependiente: dep || null,
      });
      setCaja(res);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setLoading(false);
    }
  }, [error, fecha, dependiente]);

  const cargarExistencias = useCallback(async (f = fecha, dep = dependiente) => {
    setCargandoExistencias(true);
    try {
      const res = await invoke("existencias_dia", {
        fecha: f,
        dependiente: dep || null,
      });
      setExistencias(res || []);
    } catch (e) {
      error(String(e?.message || e));
    } finally {
      setCargandoExistencias(false);
    }
  }, [error, fecha, dependiente]);

  useEffect(() => { cargar(); }, [cargar]);

  useEffect(() => { cargarExistencias(); }, [cargarExistencias]);

  const k = caja?.kpis || null;
  const filtrado = dependiente !== "";
  const nombreDep = dependiente || t("Todos");
  const filasExistencias = (soloVendidas
    ? existencias.filter((e) => e.vendidas > 0).sort((a, b) => b.vendidas - a.vendidas)
    : existencias);
  const totalRecaudado = filasExistencias.reduce((s, e) => s + (e.importe || 0), 0);
  const totalPorCobrar = filasExistencias.reduce((s, e) => s + (e.por_cobrar || 0), 0);

  return (
    <div className="space-y-6">
      <PageHeader
        icon={Wallet}
        title={t("Mi Caja")}
        subtitle={t("Mira cuánto dinero entró y qué falta por cobrar")}
        actions={(
          <div className="flex gap-2 flex-wrap items-end">
            <Input type="date" value={fecha} onChange={(e) => { if (e.target.value) setFecha(e.target.value); }} max={hoyISO()} className="w-40" />
            <Select
              value={dependiente}
              onChange={(e) => setDependiente(e.target.value)}
              options={[
                { value: "", label: t("Todas las personas") },
                ...(caja?.dependientes || []).map((d) => ({ value: d, label: d || t("Sin nombre") })),
              ]}
              className="w-52"
            />
            <Button variant="outline" icon={RefreshCw} onClick={() => { cargar(); cargarExistencias(); }} disabled={loading}>{t("Actualizar")}</Button>
          </div>
        )}
      >
        {k?.dia_cerrado && <Badge variant="secondary" size="sm" className="mt-2 inline-flex items-center gap-1"><Lock size={12} /> {t("Día cerrado")}</Badge>}
      </PageHeader>

      <SectionCard title={t("Dinero de hoy")} icon={Banknote}>
        <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
          <div className="rounded-2xl border border-surface-700 bg-surface-900/40 p-4">
            <p className="text-sm text-surface-400">{t("Total recaudado")}</p>
            <p className="text-3xl font-bold font-mono text-surface-50 mt-1">{loading ? "…" : `$${fmt2(k?.total_recaudado || 0)}`}</p>
            <p className="text-xs text-surface-500 mt-2">{t("{n} venta(s)", { n: k?.num_ventas || 0 })}</p>
          </div>
          <div className="rounded-2xl border border-success-500/30 bg-success-500/5 p-4">
            <p className="text-sm text-surface-400">{t("Efectivo en caja")}</p>
            <p className="text-3xl font-bold font-mono text-success-400 mt-1">{loading ? "…" : `$${fmt2(k?.total_efectivo || 0)}`}</p>
          </div>
          <div className="rounded-2xl border border-primary-500/30 bg-primary-500/5 p-4">
            <p className="text-sm text-surface-400">{t("Transferencias")}</p>
            <p className="text-3xl font-bold font-mono text-primary-400 mt-1">{loading ? "…" : `$${fmt2(k?.total_transferencia || 0)}`}</p>
          </div>
          <div className={`rounded-2xl border p-4 ${(k?.num_pendientes || 0) > 0 ? "border-warning-500/30 bg-warning-500/5" : "border-surface-700 bg-surface-900/40"}`}>
            <p className="text-sm text-surface-400">{t("Falta por cobrar (fiado)")}</p>
            <p className="text-3xl font-bold font-mono text-warning-400 mt-1">{loading ? "…" : `$${fmt2(k?.pendiente_total || 0)}`}</p>
            <p className="text-xs text-surface-500 mt-2">{t("{n} por cobrar", { n: k?.num_pendientes || 0 })}</p>
          </div>
        </div>
      </SectionCard>

      <CollapsibleSection title={t("Conexión WiFi / caja")} icon={Wallet} defaultOpen={false}>
        <WifiCajaCard />
      </CollapsibleSection>

      {!filtrado && (caja?.por_dependiente || []).length > 1 && (
        <CollapsibleSection title={t("Por persona")} icon={Wallet} defaultOpen={false}>
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Dependiente del turno")}</Th>
                <Th className="text-right">{t("Ventas")}</Th>
                <Th className="text-right">{t("Efectivo")}</Th>
                <Th className="text-right">{t("Transferencia")}</Th>
                <Th className="text-right">{t("Total")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.por_dependiente.map((d) => (
                <TableRow key={d.dependiente}>
                  <Td className="text-surface-100 font-medium">{d.dependiente || t("Sin especificar")}</Td>
                  <Td className="text-right text-surface-400">{d.num_ventas}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(d.efectivo)}</Td>
                  <Td className="text-right font-mono text-surface-200">${fmt2(d.transferencia)}</Td>
                  <Td className="text-right font-mono text-surface-100 font-bold">${fmt2(d.total)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CollapsibleSection>
      )}

      <CollapsibleSection
        title={t("Productos vendidos")}
        icon={ShoppingCart}
        defaultOpen={true}
        badge={(caja?.productos || []).length > 0 ? <Badge variant="secondary" size="sm">{caja.productos.length}</Badge> : null}
      >
        {(caja?.productos || []).length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin productos vendidos en este filtro.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Producto")}</Th>
                <Th className="text-right">{t("Cantidad")}</Th>
                <Th className="text-right">{t("Importe")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.productos.map((p) => (
                <TableRow key={p.product_id}>
                  <Td className="text-surface-100 font-medium">{p.nombre}</Td>
                  <Td className="text-right text-surface-200">{fmt2(p.cantidad)} {p.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(p.importe)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>

      <CollapsibleSection
        title={t("Existencias y recaudado del día")}
        icon={Package}
        defaultOpen={false}
        storageKey={STORAGE_EXISTENCIAS}
        badge={<Badge variant="secondary" size="sm">{filasExistencias.length}</Badge>}
        action={(
          <Button
            size="sm"
            variant={soloVendidas ? "primary" : "outline"}
            icon={Filter}
            onClick={() => setSoloVendidas((v) => !v)}
          >
            {t("Solo vendidas")}
          </Button>
        )}
      >
        {cargandoExistencias ? (
          <p className="text-sm text-surface-500">…</p>
        ) : filasExistencias.length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin existencias para mostrar.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Producto")}</Th>
                <Th className="text-right">{t("Cantidad Inicial")}</Th>
                <Th className="text-right">{t("Vendidas")}</Th>
                <Th className="text-right">{t("Restantes")}</Th>
                <Th className="text-right">{t("Subtotal")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {filasExistencias.map((e) => (
                <TableRow key={e.product_id}>
                  <Td className="text-surface-100 font-medium">
                    <span className="inline-flex items-center gap-2">
                      {e.nombre}
                      {e.es_estimado && <Badge variant="warning" size="sm">{t("Estimado")}</Badge>}
                    </span>
                  </Td>
                  <Td className="text-right font-mono text-surface-300">
                    {e.es_estimado ? "≈ " : ""}{fmt2(e.inicial)} {e.unidad_medida}
                  </Td>
                  <Td className="text-right font-mono text-surface-200">{fmt2(e.vendidas)} {e.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">{fmt2(e.restantes)} {e.unidad_medida}</Td>
                  <Td className="text-right font-mono text-surface-100">${fmt2(e.importe || 0)}</Td>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow>
                <Td colSpan={4} className="text-surface-100 font-semibold">{t("Total recaudado")}</Td>
                <Td className="text-right font-mono text-surface-50 font-bold">${fmt2(totalRecaudado)}</Td>
              </TableRow>
            </TableFooter>
          </Table>
        )}
        {totalPorCobrar > 0.005 && (
          <p className="text-xs text-warning-400/90 mt-3">
            {t("Por cobrar (fiado)")}: ${fmt2(totalPorCobrar)} · {t("No cuenta como recaudado hasta cobrarse.")}
          </p>
        )}
        {filtrado && (
          <p className="text-xs text-surface-500 mt-3">
            {t("Las ventas se filtran por dependiente; el inicial y los restantes son del negocio completo.")}
          </p>
        )}
      </CollapsibleSection>

      {(caja?.pendientes || []).length > 0 && (
        <CollapsibleSection
          title={t("Fiados (falta cobrar)")}
          icon={AlertCircle}
          defaultOpen={true}
          badge={<Badge variant="warning" size="sm">{caja.pendientes.length}</Badge>}
        >
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Cliente")}</Th>
                <Th className="text-right">{t("Total")}</Th>
                <Th className="text-left">{t("Dependiente")}</Th>
                <Th className="text-right">{t("Fecha")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.pendientes.map((p) => (
                <TableRow key={p.id}>
                  <Td className="text-surface-100 font-medium">{p.cliente || t("Sin nombre")}</Td>
                  <Td className="text-right font-mono text-warning-400">${fmt2(p.total)}</Td>
                  <Td className="text-surface-400">{p.dependiente || t("Sin especificar")}</Td>
                  <Td className="text-right text-surface-500 font-mono text-xs">{(p.created_at || "").slice(0, 10)}</Td>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </CollapsibleSection>
      )}

      <CollapsibleSection
        title={t("Ventas del día")}
        defaultOpen={false}
        icon={CreditCard}
        action={(caja?.ventas || []).length > 0 && (
          <Badge variant="secondary" size="sm">{t("{n} venta(s)", { n: caja.ventas.length })}</Badge>
        )}
      >
        {(caja?.ventas || []).length === 0 ? (
          <p className="text-sm text-surface-500">{t("Sin ventas en este filtro.")}</p>
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th className="text-left">{t("Hora")}</Th>
                <Th className="text-left">{t("Dependiente")}</Th>
                <Th className="text-left">{t("Pago")}</Th>
                <Th className="text-right">{t("Efectivo")}</Th>
                <Th className="text-right">{t("Transferencia")}</Th>
                <Th className="text-right">{t("Total")}</Th>
                <Th className="text-right">{t("Estado")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {caja.ventas.map((v) => {
                const pago = badgePago(v.modo_pago);
                return (
                  <TableRow key={v.id}>
                    <Td className="text-surface-400 font-mono text-xs whitespace-nowrap">{horaCorta(v.created_at)}</Td>
                    <Td className="text-surface-200">{v.dependiente || t("Sin especificar")}</Td>
                    <Td><Badge variant={pago.variant} size="sm">{t(pago.label)}</Badge></Td>
                    <Td className="text-right font-mono text-surface-200">${fmt2(v.monto_efectivo)}</Td>
                    <Td className="text-right font-mono text-surface-200">${fmt2(v.monto_transferencia)}</Td>
                    <Td className="text-right font-mono text-surface-100 font-bold">${fmt2(v.total)}</Td>
                    <Td className="text-right">
                      <Badge variant={v.estado === "pendiente" ? "warning" : "success"} size="sm">
                        {v.estado === "pendiente" ? t("Pendiente") : t("Cobrada")}
                      </Badge>
                    </Td>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        )}
      </CollapsibleSection>
    </div>
  );
}
