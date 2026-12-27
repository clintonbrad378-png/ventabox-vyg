import { Clock, RefreshCw } from "lucide-react";
import { useLang } from "../../../i18n";
import {
  Badge,
  Button,
  EmptyState,
  SectionCard,
  Table,
  TableBody,
  TableHeader,
  TableRow,
  Td,
  Th,
} from "../../../components/ui";
import { etiquetaDiasRestantes, formatearFechaVyg, formatearPuntos } from "../utils";

export default function VygPorVencerTab({ clientes = [], cargando = false, error = "", onRecargar }) {
  const { t } = useLang();

  return (
    <SectionCard
      title={t("Por vencer")}
      icon={Clock}
      action={
        <Button
          variant="outline"
          size="sm"
          icon={RefreshCw}
          onClick={onRecargar}
          isLoading={cargando}
          disabled={cargando}
        >
          {t("Actualizar")}
        </Button>
      }
    >
      <div className="space-y-4">
        <div className="rounded-xl border border-warning-500/30 bg-warning-500/10 px-4 py-3 flex items-start gap-3">
          <Clock className="w-5 h-5 text-warning-400 shrink-0 mt-0.5" />
          <div className="min-w-0">
            <p className="text-sm font-semibold text-warning-300">{t("Avisar 3 días antes")}</p>
            <p className="text-xs text-surface-400 mt-0.5">
              {t("Estos clientes vencen en los próximos 3 días. Avísales para que no pierdan sus puntos.")}
            </p>
          </div>
        </div>

        {error && (
          <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 rounded-xl border border-danger-500/30 bg-danger-500/10 px-4 py-3 text-sm text-danger-400">
            <span>{error}</span>
            <Button size="sm" variant="outline" onClick={onRecargar} disabled={cargando}>
              {t("Reintentar")}
            </Button>
          </div>
        )}

        {cargando && clientes.length === 0 ? (
          <p className="text-center text-sm text-surface-500 py-8">{t("Cargando...")}</p>
        ) : clientes.length === 0 ? (
          <EmptyState
            icon={Clock}
            title={t("Nadie está por vencer")}
            message={t("No hay clientes por vencer en los próximos 3 días.")}
          />
        ) : (
          <Table>
            <TableHeader>
              <TableRow>
                <Th>{t("Cliente")}</Th>
                <Th>{t("Teléfono")}</Th>
                <Th align="right">{t("Puntos")}</Th>
                <Th>{t("Vencimiento")}</Th>
                <Th>{t("Aviso")}</Th>
              </TableRow>
            </TableHeader>
            <TableBody>
              {clientes.map((c) => {
                const dias = Number(c.dias_restantes);
                return (
                  <TableRow key={c.id}>
                    <Td>
                      <span className="font-medium text-surface-100">{c.nombre}</span>
                    </Td>
                    <Td>
                      <span className="font-mono text-surface-300">{c.telefono}</span>
                    </Td>
                    <Td align="right">
                      <span className="font-mono font-bold text-surface-100 tabular-nums">
                        {formatearPuntos(c.saldo_puntos)}
                      </span>
                    </Td>
                    <Td>
                      <span className="text-surface-300">{formatearFechaVyg(c.vencen_en)}</span>
                    </Td>
                    <Td>
                      <Badge variant={dias <= 0 ? "danger" : "warning"} size="sm">
                        {etiquetaDiasRestantes(dias, t)}
                      </Badge>
                    </Td>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        )}
      </div>
    </SectionCard>
  );
}
