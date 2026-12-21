# Tarea 05 · Existencias por almacén (resumen del día)

- **Fecha:** 2026-12-21
- **Origen:** `tareas/Tareas nuevas/Tarea 05.md` (sección desplegable por almacén con tabla Producto, Unidad, P. Costo, Inicio, Entradas, Traslados, Salidas y Final).
- **Estado:** Completada. El backend ya existía (`resumen_diario_almacen`, registrado en `src-tauri/src/lib.rs`); esta ronda solo agrega la UI y las claves i18n.
- **Archivos tocados:** `src/pages/Almacenes.jsx`, `src/i18n/translations.js`.

## Qué se hizo

- Estado nuevo en `Almacenes.jsx`: `resumen`, `cargandoResumen` y `errorResumen`, con `cargarResumen` (invoke `resumen_diario_almacen` con `{ warehouseId }`) disparado por efecto al cambiar el almacén seleccionado y recargado junto al inventario tras entradas, traslados/distribuciones, mermas, limpieza y creación/edición de productos, y con el botón «Actualizar».
- Solo se llama si hay un almacén seleccionado y no bloqueado (`almacenSel`), porque el comando valida que el almacén sea operable.
- UI: `CollapsibleSection` «Resumen del día» (con `storageKey`) dentro de la tarjeta del inventario del almacén seleccionado, con tabla de 8 columnas, números con `fmt2`, salidas = `salidas_tienda + salidas_negocio` (desglose en el `title`), `≈` y nota cuando `es_estimado`, y estados de carga, error (con reintento) y vacío. La tabla tiene altura máxima y scroll propio para no romper el layout de altura fija.
- i18n: claves nuevas en `en` y `pt` («Resumen del día», «Inicio», «Salidas», «Final», «Sin existencias registradas en este almacén.», «No se pudo cargar el resumen: {error}», «Salidas: {tienda} a la tienda principal + {negocio} a puntos de venta» y la nota del inicio estimado).

## Validación

- `npm run build`: OK (`✓ built in 8.01s`), solo el warning preexistente de chunk > 500 kB. Los binarios nativos gnu se regeneraron con `npm install` en `node_modules` (el entorno venía instalado para musl); `package-lock.json` quedó restaurado sin cambios.

## Limitaciones conocidas

- No hay snapshot de almacén: «Inicio» se reconstruye revirtiendo los movimientos del día (`inicial = final − entradas + salidas + traslados`), así que puede ser estimado (`es_estimado`, marcado con `≈`); se acepta como limitación del diseño.
- «Salidas» suma tienda + negocio; el desglose solo se ve en el tooltip.
- «Traslados» hoy solo refleja merma de almacén (la genera `eliminar_producto_de_almacen`).
- Si un producto se eliminó del almacén durante el día, su fila ya no existe y no aparece en el resumen aunque su merma sí se haya registrado.
- La recarga tras operaciones no cancela peticiones anteriores: si se cambia de almacén muy rápido, una respuesta vieja podría llegar tarde (mismo comportamiento que el inventario existente).
