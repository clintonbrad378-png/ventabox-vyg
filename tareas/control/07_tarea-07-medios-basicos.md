# Tarea 07 · Medios básicos del local (frontend)

- **Fecha:** 2026-12-21
- **Origen:** Tarea 07 del backlog: página de «Medios básicos del local» (insumos/herramientas para operar) con CRUD, total invertido y calculadora de recuperación de inversión.
- **Estado:** Completada. El backend de medios se implementó en este mismo lote: `src-tauri/src/commands/medios.rs` (nuevo, 7 comandos), `src-tauri/src/commands/mod.rs` (`pub mod medios`), `src-tauri/src/lib.rs` (registro de los 7 comandos en `invoke_handler`), `src-tauri/src/database.rs` (migración v39: tabla `medios_basicos` + índice `idx_medios_basicos_comprado`, `EXPECTED_TABLES` 36→37) y `src-tauri/src/commands/access.rs` (sección «medios-basicos», `TODAS_LAS_SECCIONES` 20→21). Esta ronda agrega la UI, la integración y las claves i18n.
- **Archivos tocados:** `src/pages/MediosBasicos.jsx` (nuevo), `src/App.jsx`, `src/components/Sidebar.jsx`, `src/utils/permisos.js`, `src/i18n/translations.js`.

## Qué se hizo

- Página nueva `src/pages/MediosBasicos.jsx` siguiendo el patrón de `Empleados.jsx`/`Distribuidores.jsx`:
  - 3 KPIs: **Total invertido** (`total_medios` del backend), **Pendiente por comprar** (suma en cliente de `costo × cantidad` de los no comprados) y **Ya comprado** (`total − pendiente`, con número de comprados).
  - Tabla con nombre, costo, cantidad, subtotal, estado (`Badge` comprado/pendiente + fecha de compra) y acciones: marcar/desmarcar comprado, editar y eliminar.
  - `MedioModal` para crear/editar (nombre, costo unitario, cantidad) con validación previa; `ConfirmDialog` para eliminar y para desmarcar.
  - `MarcarModal`: muestra `costo × cantidad` como monto por defecto, permite editarlo y advierte que se registrará un gasto en Gastos del negocio (categoría «Medios básicos») sin mover la caja. Si el medio ya tiene `gasto_id` (se desmarcó antes), avisa que solo se restaura el estado y no se duplica el gasto, y aclara que si el gasto vinculado ya no existe se registrará uno nuevo por `costo × cantidad`; el monto se envía como `null`.
- **Calculadora de recuperación de la inversión** en una `SectionCard`: toma `obtener_evolucion_mensual({ meses: 12 })`, excluye el mes en curso (está incompleto) y promedia la `ganancia_neta` de los últimos 3 meses cerrados (si no hay cerrados, usa los disponibles). Calcula `meses = total invertido / ganancia mensual`. Con ganancia 0 o negativa muestra un mensaje de que no se recupera; sin inversión o sin datos muestra sus propios mensajes. Siempre se muestra la nota de que es un cálculo estimado.
- Integración: ruta `/medios-basicos` en la tabla `RUTAS` de `src/App.jsx`, entrada «Medios Básicos» en el grupo *Ajustes* del `Sidebar` (icono `Wrench`) y sección `medios-basicos` en el grupo *Gestión* de `src/utils/permisos.js`.
- i18n: claves nuevas en `en` y `pt` de `src/i18n/translations.js`; se reutilizaron claves existentes (`Subtotal`, `Cantidad`, `Pendiente`, `Estimado`, `Sí, eliminar`, etc.). El español es la clave y el fallback.

## Comandos backend usados

- `listar_medios`, `total_medios` (carga de la página).
- `crear_medio` `{ nombre, costo, cantidad }`, `editar_medio` `{ id, nombre, costo, cantidad }`, `eliminar_medio` `{ id }`.
- `marcar_medio_comprado` `{ id, monto }` (`monto` numérico editable o `null` si ya existe gasto), `desmarcar_medio_comprado` `{ id }`.
- `obtener_evolucion_mensual` `{ meses: 12 }` → `Vec<MonthlyEvolution>` (`mes`, `ganancia_bruta`, `gastos`, `mermas`, `ganancia_neta`) para la calculadora.

## Validación

- `npm run build`: OK (`✓ built in 18.39s`), solo el warning preexistente de chunk > 500 kB (`index-DYAbGVsd.js 1,524.11 kB`).
- Validación final del lote: `cargo test` 154/154 (149 del lote + 5 tests de correcciones del revisor) y `npm run build` OK.

## Limitaciones conocidas

- No hay sincronización a Supabase ni a la LAN: los medios son configuración local del equipo.
- Al marcar comprado solo se registra el gasto en `business_expenses`; no se crea movimiento de caja/efectivo (decisión del usuario).
- Desmarcar revierte únicamente el estado: el gasto histórico y la fecha de compra se conservan, y volver a marcar no duplica el gasto **mientras ese gasto siga activo**. Si el gasto vinculado ya no existe o está inactivo (soft delete de `eliminar_gasto`), al volver a marcar se crea uno nuevo por `costo × cantidad` y `gasto_id` apunta al nuevo (si `costo` es 0, falla con error de monto).
- La calculadora es heurística: promedio de hasta 3 meses cerrados de ganancia neta; con meses sin ventas o gastos recurrentes puede subestimar el tiempo de recuperación. No es una garantía.
