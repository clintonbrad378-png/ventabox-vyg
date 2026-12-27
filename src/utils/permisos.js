// Catálogo de secciones del sistema para el control de acceso por roles.
// Las `key` deben mantenerse sincronizadas con TODAS_LAS_SECCIONES del
// backend (src-tauri/src/commands/access.rs).

export const GRUPOS_SECCIONES = [
  {
    key: "principal",
    label: "Negocio principal",
    secciones: [
      { key: "dashboard", label: "Dashboard" },
      { key: "inventario-tienda", label: "Inventario Tienda" },
      { key: "gastos", label: "Gastos" },
      { key: "ventas", label: "Ventas" },
      { key: "ventas-credito", label: "Ventas a Crédito" },
      { key: "mi-caja", label: "Mi Caja" },
      { key: "movimientos", label: "Movimientos" },
      { key: "historial", label: "Historial Ventas" },
      { key: "almanaque", label: "Almanaque" },
      { key: "reportes", label: "Reportes" },
      { key: "merma", label: "Mermas" },
      { key: "menu-venta", label: "Menú Venta" },
      { key: "configuracion", label: "Configuración" },
      { key: "vuelve-y-gana", label: "Vuelve y gana" },
    ],
  },
  {
    key: "inventarios",
    label: "Inventarios",
    secciones: [
      { key: "inventario-general", label: "Inventario General" },
      { key: "almacenes", label: "Almacenes" },
      { key: "entrantes", label: "Entrantes" },
    ],
  },
  {
    key: "cadena",
    label: "Cadena",
    secciones: [
      { key: "cadena", label: "Mi Cadena" },
      { key: "negocios", label: "Negocios" },
    ],
  },
  {
    key: "gestion",
    label: "Gestión",
    secciones: [
      { key: "empleados", label: "Empleados" },
      { key: "distribuidores", label: "Distribuidores" },
      { key: "medios-basicos", label: "Medios Básicos" },
    ],
  },
];

export const TODAS_LAS_SECCIONES = GRUPOS_SECCIONES.flatMap((g) =>
  g.secciones.map((s) => s.key)
);

export const ETIQUETA_SECCION = Object.fromEntries(
  GRUPOS_SECCIONES.flatMap((g) => g.secciones.map((s) => [s.key, s.label]))
);

export function esSeccionValida(key) {
  return TODAS_LAS_SECCIONES.includes(key);
}
