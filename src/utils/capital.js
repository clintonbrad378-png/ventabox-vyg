// Capital general invertido, siempre valorado a precio de COSTO:
// - inventario de todos los negocios listados en `obtener_dashboard_cadena`
//   (incluye la tienda principal, que viene como negocio_id 0),
// - inventario de los almacenes (`valor_inventario_general` de `obtener_dashboard`),
// - medios básicos (`total_medios`, costo × cantidad).
//
// Las compras de medios ya se registran como bien en medios_basicos, por eso
// NO se suman los gastos del negocio (business_expenses): sería doble conteo.

import { a2 } from "./numbers";

/** Suma el inventario a costo de todas las filas de negocios de la cadena. */
export function inventarioNegocios(negocios = []) {
  return (negocios || []).reduce(
    (acc, n) => acc + (Number(n?.valor_inventario_costo) || 0),
    0,
  );
}

/**
 * Capital general = inventario a costo de todos los negocios + almacenes +
 * medios básicos.
 */
export function capitalGeneral({ negocios = [], valorInventarioGeneral = 0, totalMedios = 0 } = {}) {
  const almacenes = Number(valorInventarioGeneral) || 0;
  const medios = Number(totalMedios) || 0;
  return a2(inventarioNegocios(negocios) + almacenes + medios);
}
