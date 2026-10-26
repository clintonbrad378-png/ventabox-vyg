import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Wallet, RefreshCw, Banknote, CreditCard, ShoppingCart, AlertCircle, Lock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useLang } from "../i18n";
import { fmt2 } from "../utils/numbers";
import { fechaLocal } from "../utils/date";
import WifiCajaCard from "./components/WifiCajaCard";
import {
  Button, Input, Select, SectionCard, Badge,
  Table, TableHeader, TableBody, TableRow, Th, Td, KpiCard,
} from "../components/ui";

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

  useEffect(() => { cargar(); }, [cargar]);

  const k = caja?.kpis || null;
  const filtrado = dependiente !== "";
  const nombreDep = dependiente || t("Todos");

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-4">
        <div>
          <h2 className="text-2xl font-bold text-surface-50 tracking-tight flex items-center gap-2">
            <Wallet size={22} strokeWidth={1.5} className="text-primary-500" />
            {t("Mi Caja")}
            {k?.dia_cerrado && (
              <Badge variant="secondary" size="sm" className="flex items-center gap-1">
                <Lock size={12} /> {t("Día cerrado")}
              </Badge>
            )}
          </h2>
          <p className="text-surface-500 text-sm mt-1">
            {t("Resumen de caja del día: recaudado, productos vendidos y créditos pendientes")}
          </p>
        </div>
        <div className="flex gap-2 flex-wrap items-end">
          <Input
            type="date"
            value={fecha}
            onChange={(e) => { if (e.target.value) setFecha(e.target.value); }}
            max={hoyISO()}
            className="w-40"
          />
          <Select
            value={dependiente}
            onChange={(e) => setDependiente(e.target.value)}
            options={[
              { value: "", label: t("Todos los dependientes") },
              ...(caja?.dependientes || []).map((d) => ({
                value: d,
                label: d || t("Sin especificar"),
              })),
            ]}
            className="w-52"
          />
          <Button variant="outline" icon={RefreshCw} onClick={() => cargar()} disabled={loading}>
            {t("Actualizar")}
          </Button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-4">
        <KpiCard
          icon={Banknote}
          label={t("Recaudado ({nombre})", { nombre: nombreDep })}
          value={loading ? "…" : `$${fmt2(k?.total_recaudado || 0)}`}
          sub={t("{n} venta(s) · ticket ${monto}", { n: k?.num_ventas || 0, monto: fmt2(k?.ticket_promedio || 0) })}
        />
        <KpiCard
          icon={Banknote}
          variant="success"
          label={t("Efectivo en caja")}
          value={loading ? "…" : `$${fmt2(k?.total_efectivo || 0)}`}
        />
        <KpiCard
          icon={CreditCard}
          variant="info"
          label={t("Transferencias")}
          value={loading ? "…" : `$${fmt2(k?.total_transferencia || 0)}`}
        />
        <KpiCard
          icon={AlertCircle}
          variant={k?.num_pendientes > 0 ? "warning" : "neutral"}
          label={t("Pendiente a crédito")}
          value={loading ? "…" : `$${fmt2(k?.pendiente_total || 0)}`}
          sub={t("{n} venta(s) por cobrar", { n: k?.num_pendientes || 0 })}
        />
      </div>

      <WifiCajaCard />

      {!filtrado && (caja?.por_dependiente || []).length > 1 && (
        <SectionCard title={t("Por dependiente")} icon={Wallet}>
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
        </SectionCard>
      )}

      <SectionCard
        title={t("Productos vendidos")}
        icon={ShoppingCart}
        action={(caja?.productos || []).length > 0 && (
          <Badge variant="secondary" size="sm">{t("{n} productos", { n: caja.productos.length })}</Badge>
        )}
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
      </SectionCard>

      {(caja?.pendientes || []).length > 0 && (
        <SectionCard
          title={t("Pendientes a crédito")}
          icon={AlertCircle}
          action={<Badge variant="warning" size="sm">{t("{n} por cobrar", { n: caja.pendientes.length })}</Badge>}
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
        </SectionCard>
      )}

      <SectionCard
        title={t("Ventas del día")}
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
      </SectionCard>
    </div>
  );
}
