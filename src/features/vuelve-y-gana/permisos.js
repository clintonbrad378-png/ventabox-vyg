// Catálogo de minisecciones del módulo «Vuelve y gana».
// Las claves deben mantenerse sincronizadas con MINISECCIONES_VYG del
// backend (src-tauri/src/vuelve_y_gana/permisos.rs).

export const MINISECCIONES_VYG = [
  {
    key: "clientes",
    label: "Clientes",
    descripcion: "Lista de clientes, canje de premios y merma del producto.",
  },
  {
    key: "por_vencer",
    label: "Por vencer",
    descripcion: "Clientes por vencer en los próximos 3 días.",
  },
  {
    key: "panel",
    label: "Panel del dueño",
    descripcion:
      "Panel, avisos, premios, configuración, productos sin puntos y corregir puntos.",
  },
];

export function tieneMiniseccion(minisecciones, clave) {
  return Array.isArray(minisecciones) && minisecciones.includes(clave);
}
