import { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Percent, DollarSign, Lock } from "lucide-react";
import { useToast } from "@hooks/useToast";
import { useAuth } from "../../context/AuthContext";
import { useLang } from "../../i18n";
import { Button, Input, Select, SectionCard } from "../../components/ui";

const METODOS_COMISION = [
  { key: "comision_transferencia", label: "Transferencia" },
  { key: "comision_transfermovil", label: "Transfermóvil" },
  { key: "comision_enzona", label: "EnZona" },
  { key: "comision_mlc", label: "MLC" },
  { key: "comision_zelle", label: "Zelle" },
];

const MONEDAS_EXT = ["USD", "MLC", "EUR"];
const MONEDAS_BASE = ["CUP", "USD", "MLC", "EUR"];

export default function PagosMonedaSection() {
  const { success, error } = useToast();
  const { t } = useLang();
  const auth = useAuth();
  const esGerente = auth.modo === "gerente";

  const [configPagos, setConfigPagos] = useState({
    comision_transferencia: 0,
    comision_transfermovil: 0,
    comision_enzona: 0,
    comision_mlc: 0,
    comision_zelle: 0,
  });
  const [configMoneda, setConfigMoneda] = useState({
    moneda_base: "CUP",
    tasa_usd: 0,
    tasa_mlc: 0,
    tasa_eur: 0,
  });
  const [savingPagos, setSavingPagos] = useState(false);
  const [savingMoneda, setSavingMoneda] = useState(false);

  useEffect(() => {
    invoke("obtener_config_pagos")
      .then((v) => { if (v) setConfigPagos({ ...v }); })
      .catch(() => {});
    invoke("obtener_config_moneda")
      .then((v) => { if (v) setConfigMoneda({ ...v }); })
      .catch(() => {});
  }, []);

  async function guardarPagos() {
    setSavingPagos(true);
    try {
      const saved = await invoke("guardar_config_pagos", { config: configPagos });
      if (saved) setConfigPagos({ ...saved });
      success(t("Configuración de comisiones guardada"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingPagos(false);
    }
  }

  async function guardarMoneda() {
    setSavingMoneda(true);
    try {
      const saved = await invoke("guardar_config_moneda", { config: configMoneda });
      if (saved) setConfigMoneda({ ...saved });
      success(t("Configuración de moneda guardada"));
    } catch (e) {
      error(String(e));
    } finally {
      setSavingMoneda(false);
    }
  }

  const base = String(configMoneda.moneda_base || "CUP").toUpperCase();

  return (
    <>
      <SectionCard title={t("Métodos de pago y comisiones")} icon={Percent}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Define el porcentaje de comisión que se descuenta en cada cobro electrónico. Déjalo en 0 para no aplicar comisión.")}
          </p>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            {METODOS_COMISION.map((m) => (
              <Input
                key={m.key}
                label={`${t("Comisión")} ${t(m.label)} (%)`}
                type="number"
                min="0"
                max="100"
                step="0.01"
                value={configPagos[m.key] ?? 0}
                onChange={(e) => setConfigPagos((prev) => ({ ...prev, [m.key]: Number(e.target.value) }))}
                disabled={!esGerente}
              />
            ))}
          </div>
          <p className="text-xs text-surface-500">
            {t("La comisión se calcula sobre el monto transferido y queda registrada en la venta y en el ticket.")}
          </p>
          {esGerente ? (
            <Button onClick={guardarPagos} isLoading={savingPagos} icon={Percent}>
              {t("Guardar configuración")}
            </Button>
          ) : (
            <p className="text-xs text-surface-500 flex items-center gap-1">
              <Lock size={12} /> {t("Solo el gerente puede modificar estos valores")}
            </p>
          )}
        </div>
      </SectionCard>

      <SectionCard title={t("Multimoneda y tasa de cambio")} icon={DollarSign}>
        <div className="space-y-4">
          <p className="text-sm text-surface-400">
            {t("Configura la moneda base y las tasas para mostrar el equivalente en USD (Zelle) y MLC.")}
          </p>
          <Select
            label={t("Moneda base")}
            value={base}
            onChange={(e) => setConfigMoneda((prev) => ({ ...prev, moneda_base: e.target.value }))}
            options={MONEDAS_BASE.map((m) => ({ value: m, label: m }))}
            disabled={!esGerente}
          />
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            {MONEDAS_EXT.map((moneda) => {
              const key = `tasa_${moneda.toLowerCase()}`;
              return (
                <Input
                  key={moneda}
                  label={`${t("Tasa de cambio")} (1 ${moneda} = ? ${base})`}
                  type="number"
                  min="0"
                  step="0.0001"
                  value={configMoneda[key] ?? 0}
                  onChange={(e) => setConfigMoneda((prev) => ({ ...prev, [key]: Number(e.target.value) }))}
                  disabled={!esGerente || moneda === base}
                />
              );
            })}
          </div>
          <p className="text-xs text-surface-500">
            {t("Las tasas se expresan en unidades de la moneda base por 1 unidad de la moneda extranjera. La moneda base se usa como tasa 1.")}
          </p>
          {esGerente ? (
            <Button onClick={guardarMoneda} isLoading={savingMoneda} icon={DollarSign}>
              {t("Guardar configuración")}
            </Button>
          ) : (
            <p className="text-xs text-surface-500 flex items-center gap-1">
              <Lock size={12} /> {t("Solo el gerente puede modificar estos valores")}
            </p>
          )}
        </div>
      </SectionCard>
    </>
  );
}
