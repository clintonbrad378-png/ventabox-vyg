# Plan y avance: Vuelve y gana

| Fase | Estado | Commit |
|---|---|---|
| 1. Plan | aprobada | |
| 2. Datos y puntos | implementada (pendiente de aprobación) | |
| 3. Ventas y anulaciones | pendiente | |
| 4. Canje, permisos y avisos | pendiente | |
| 5. Pantallas | pendiente | |
| 6. Verificación final | pendiente | |

## Alcance y flujo de trabajo

- Fase 1: solo plan; no se escribe código ni se crean migraciones.
- El plan está en `tareas/tareas/PLAN-VYG.md`.
- No se programa en `main`: las fases siguientes se trabajan en el worktree `/run/media/jorge-rivas/Nuevo vol1/WORK/APP/ventabox-vyg`, rama `parche/vuelve-y-gana`.
- `src-tauri/tauri.vyg-dev.conf.json` se crea en la fase 2.
- Módulo opcional: con el módulo desactivado la app se comporta igual que antes; funciona sin internet; tablas nuevas con prefijo `vyg_` y control propio `vyg_migraciones`; no se alteran tablas actuales.
- Empaquetado: `tauri.conf.json` genera NSIS; si se genera `.msi`, la versión no puede llevar sufijos con letras.
- El prefijo `vyg` se usa siempre en código porque «Puntos» ya se usa para los puntos de venta WiFi (`WifiPuntos`).

## Puntos de enganche

### Backend Rust

- **Registro de comandos Tauri**: `src-tauri/src/lib.rs` (`run` y `tauri::generate_handler!`, líneas 78-248); declaración de módulos en `src-tauri/src/commands/mod.rs:1-30`; entrada en `src-tauri/src/main.rs:4-6`. El módulo nuevo va en `src-tauri/src/vuelve_y_gana/` y allí se registran sus comandos. No existe hoy módulo VYG, comando ni tabla `vyg_*`.
- **Base de datos y migraciones**: `src-tauri/src/database.rs` — `Database::initialize` (705-1188), `Database::migrate` (1190-1707), `registrar_migracion` (106-112), `EXPECTED_TABLES` (8-46), `app_config` (799-802). Las migraciones actuales usan `schema_migrations` hasta la 39; VYG no usa esa numeración: usa su propio control `vyg_migraciones`.
- **Transacciones**: `database.rs:1709-1734` `Database::with_transaction`. Toma el `Mutex`, abre transacción `IMMEDIATE` y entrega `&Connection` al closure. **No es reentrante**: dentro del closure no se deben llamar métodos de `Database`; los enganches VYG reciben la `&Connection`.
- **Crear venta**: `src-tauri/src/commands/sales.rs` — `crear_venta` (219-457); `SaleInput` (195-211); `resolver_datos_pago` (34-121); validación de `modo_pago` (273-280); inserción en `sales` (381-391), `sale_items` (395-407) y movimiento `sale` (417-424). Enganche de puntos dentro de la misma transacción:
  - Solo suman ventas con cliente y que no sean a crédito.
  - Una venta sin cliente se completa normal, sin puntos.
  - Las ventas a crédito NO dan puntos por ahora, ni al vender ni al cobrar.
- **Fuera de la primera versión (aprobado)**:
  - Ventas por WiFi/LAN: `commands/lan.rs` `importar_venta` (línea 1289; inserción en 1488-1505). No enganchar puntos.
  - Mi Cadena: `commands/cadena.rs` `registrar_venta_negocio` (línea 456). Fuera del módulo.
- **Anulación de venta**: `sales.rs` — `deshacer_venta` (464-567); transacción 467; restaura stock (495-507); borra `sale_items`, `sales` y movimientos `sale` (518-531); tombstones (533-541); manejo del cierre del día (543-552); movimiento `undo` (554-560). Debe revertir puntos de la venta y notificar la pérdida.
- **Reset del día**: `commands/dashboard.rs:196-313` `resetear_ventas_dia`; selecciona ventas completadas de hoy (204-212), restaura stock (233-248), borra `wifi_imports`, `sale_items`, `sales` y movimientos `sale` (250-298), borra el cierre del día (300-304) e inserta movimiento `reset` (306-309). No toca créditos pendientes. Debe revertir puntos como una anulación y notificar la pérdida.
- **Limpieza de historial (no revertir)**: `commands/history.rs:171-215` `limpiar_historial_ventas` y la limpieza por fechas de `sync.rs` (368-486) son limpieza: **los puntos se conservan, no se revierten**.
- **Crédito**: `cobrar_venta_credito` (`sales.rs:617-782`), `editar_venta_credito` (`sales.rs:941-1170`) y `cancelar_venta_credito` (`sales.rs:1174-1264`): no dan puntos por ahora, ni al vender ni al cobrar, así que no hay puntos VYG que revertir en estas rutas.
- **Permisos del dueño**: `commands/access.rs` — modelo `usuarios.es_gerente`; helpers `usuario_es_gerente_activo` (84-96), `secciones_de_usuario` (142-168); `TODAS_LAS_SECCIONES` (15-39); `verificar_pin_usuario` (356-396) valida PIN bcrypt/legacy de usuario activo; `establecer_pin_usuario` (301-325) permite crear/cambiar PIN. Hoy los comandos de escritura solo validan licencia, no que el llamador sea gerente. En frontend: `AuthContext.jsx:21-24`, `App.jsx:263-268`, `Sidebar.jsx:118-120`.
  - Dueño = usuario activo con `es_gerente=1`. Hoy no existe una sesión de dueño en Rust; el módulo la creará.
  - El PIN de gerente se pide solo al entrar a la sección «Vuelve y gana» y se verifica en Rust; Rust crea la sesión y las correcciones usan esa sesión, sin volver a pedir el PIN. Al salir se cierra la sesión. No se pide PIN en cada acción sensible.
  - Exigir que el dueño tenga PIN; si no tiene, pedir que cree uno.
- **Configuración persistente**: tabla `app_config` (`database.rs:799-802`) y helpers `get_config_str`/`set_config_str` (`commands/settings.rs:8-24`). Patrón cercano de opción: `get_ponderar_costo`/`set_ponderar_costo` (`PonderacionSection.jsx:18-35`). No existe flag de módulo opcional. Allí se guardará el estado del módulo, su nombre editable, la fecha de activación y el porcentaje de pérdida estimada (25 % por defecto, editable).
- **Datos para el panel del dueño**: la tabla `sales` (`database.rs:745-755`, columnas añadidas `cliente_id`/`monto_pagado` en `1136-1138`) tiene `modo_pago`, `monto_efectivo` y `monto_transferencia`; `history.rs` `resumen_caja` (291-418) sirve de referencia para repartir pagos mixtos. El panel suma las ventas válidas desde la activación del módulo, mostrando efectivo y transferencia por separado. No hay registro de retiros. Pérdida estimada = transferencia × 25 % (editable).
- **Clientes y teléfono**: `clientes.telefono` no tiene `UNIQUE` (`database.rs:1079`); `crear_cliente`/`editar_cliente` no validan unicidad (`commands/clientes.rs:48-61` y `115-174`); `listar_clientes` (99-113) no busca por teléfono. `sales.cliente_id` es opcional y sin FK (`database.rs:1136`). No se pueden alterar tablas actuales: se necesita una tabla `vyg_*` con teléfono único (y nombre) para buscar o registrar al cliente por teléfono.
- **Integridad de tablas `vyg_`**: las tablas `vyg_*` no llevan clave foránea hacia `sales`, para no bloquear los borrados.

### Frontend

- **Rutas y menú**: `src/App.jsx:42-64` (`RUTAS`), filtro `puedeVer` (263-268) y render (300-306); `src/components/Sidebar.jsx:16-73` (`gruposMenu`) y filtro (118-120); catálogo `src/utils/permisos.js:5-51`, sincronizado con `TODAS_LAS_SECCIONES` de `access.rs:15-39`. No existe `src/features/` ni registro reactivo de módulos; el código nuevo del frontend va en `src/features/vuelve-y-gana/`.
- **Nueva sección «Vuelve y gana»**: se crea una sección/ruta/menú dedicada a la funcionalidad, con la lista de clientes y el panel del dueño. Enganches: `RUTAS` en `App.jsx:42-64`, filtro `App.jsx:263-268`, render `App.jsx:300-306`, `gruposMenu` en `Sidebar.jsx:16-73` y filtro `Sidebar.jsx:118-120`, catálogo `permisos.js:5-51` y `TODAS_LAS_SECCIONES` en `access.rs:15-39`. Debe ocultarse cuando el módulo esté desactivado.
- **Venta**: `src/pages/Ventas.jsx` — `cobrar` (299-371) invoca `crear_venta` (329-341); `calcularPago` (21-33); hoy el cliente solo se envía en crédito (`336-337`) y se limpia al cambiar de método (`658-660`); no hay búsqueda de cliente por teléfono; la confirmación de transferencia es solo el checkbox visual `pagoRecibido` en modo mixto (`753-756`, bloqueo en `301-304`), no se envía al backend. CRUD de clientes en `src/pages/VentasCredito.jsx:242-296`. Se debe agregar en ventas la búsqueda/registro de cliente por teléfono único con su nombre para esta funcionalidad; una venta sin cliente se completa normal, sin puntos.
- **Anulación y reset**: `src/pages/HistorialVentas.jsx:314-325` (`deshacerVenta`, `window.confirm`, `invoke("deshacer_venta", { saleId })`), botón visible solo para gerente (`489`); `limpiar_historial_ventas` en `354-365`; `resetear_ventas_dia` en `src/pages/Dashboard.jsx:174-187`, botón visible solo para gerente (`300-306`).
- **Panel y ajustes**: `src/pages/Configuracion.jsx:1-82` agrupa secciones; no existe panel del dueño dedicado. Toasts en `src/hooks/useToast.jsx`; diálogo reutilizable en `src/components/ui/ConfirmDialog.jsx`; i18n en `src/i18n/translations.js` (español como clave fuente; agregar claves en `en` y `pt`). `src/hooks/useApi.js` existe pero no se usa: el patrón actual es `invoke` directo.

## Reglas y decisiones del usuario

- **Cálculo de puntos**: 2 puntos por cada 100 CUP completos; el redondeo se hace sobre la suma de los productos que sí suman. Mismo precio y puntos en efectivo y transferencia. Productos «sin puntos» no suman y se avisa desde el principio de la venta; son los de muy poca ganancia y los elige el dueño. Canje solo por premios, desde 100 puntos; máximo a deber en premios: 1 CUP por punto.
- **Prueba piloto (fases 2, 4 y 5)**: primer mes, 20 clientes y solo el premio de 100 puntos. Cada premio se puede activar o desactivar; al inicio los de 250 y 500 están desactivados. El panel muestra clientes inscritos (de 20) y cuántos volvieron; el 20 es una meta, no un bloqueo.
- **Vigencia**: 15 días; cada compra reinicia el plazo a 15 días; los puntos vencidos se eliminan antes de sumar los nuevos. Avisar 3 días antes del vencimiento.
- **Cliente**: se busca o registra por teléfono único, con su nombre. Una venta sin cliente se completa normal, sin puntos.
- **«Cliente que volvió»**: confirmado en el plan: segunda compra válida, en un día distinto y dentro de los 15 días de la anterior.
- **Crédito, ventas WiFi y Mi Cadena**: las ventas a crédito NO dan puntos por ahora, ni al vender ni al cobrar; las ventas LAN/WiFi y Mi Cadena quedan fuera de la primera versión.
- **Anulación y reset**: `deshacer_venta` y `resetear_ventas_dia` revierten los puntos de las ventas afectadas y notifican la pérdida. Si ya se canjearon puntos, aplicar el flujo de «pendiente de revisión» de `AGENTS.md`: saldo puede quedar negativo, se bloquean nuevos canjes del cliente, aviso al anular y aviso en el panel del dueño hasta que el dueño resuelva.
- **Limpieza de historial**: `limpiar_historial_ventas` y la limpieza por fechas de sync **no revierten**: son limpieza y los puntos se conservan.
- **Lista y panel**: la lista es la de clientes de la sección «Vuelve y gana». Mostrar efectivo y transferencia por separado, sumando las ventas válidas desde que se activa el módulo (los pagos mixtos se reparten). Pérdida estimada = transferencia × 25 % (editable). NO hay registro de retiros.
- **Permisos del dueño**: el PIN de gerente se pide solo al entrar a la sección «Vuelve y gana» y se verifica en Rust; Rust crea la sesión y las correcciones usan esa sesión, sin volver a pedir el PIN. Al salir se cierra la sesión. No se pide PIN en cada acción sensible. Si el gerente no tiene PIN, pedir que cree uno.
- **Módulo y panel del dueño (de `AGENTS.md`)**: activar o desactivar el módulo y editar su nombre; con el módulo desactivado la app se comporta igual que antes. Panel: clientes que volvieron y clientes por vencer, puntos sin canjear y máximo a deber en premios, efectivo y transferencia por separado, pérdida estimada, avisos pendientes de revisión y configuración del módulo.
- **Integridad (de `AGENTS.md`)**: venta y puntos en la misma transacción; índice único `(venta_id, tipo)`; cada movimiento (suma, canje, vencimiento, reversión, corrección) guarda fecha y usuario; tablas `vyg_*` sin FK hacia `sales`; migraciones con control propio `vyg_migraciones`.
- **Flujo de trabajo**: el plan vive en `tareas/tareas/`; no se programa en `main`; la implementación se hace en el worktree `parche/vuelve-y-gana`; `tauri.vyg-dev.conf.json` se crea en fase 2.

## Avance Fase 2 (implementada, pendiente de aprobación)

- **Archivos nuevos**: `src-tauri/src/vuelve_y_gana/{mod.rs,migraciones.rs,config.rs,clientes.rs,puntos.rs}` y `src-tauri/tauri.vyg-dev.conf.json` (`identifier` de desarrollo `com.jrr.ventabox.vygdev`, sin tocar `tauri.conf.json` ni `tauri.macos.conf.json`).
- **Enganches mínimos en código existente**: `src-tauri/src/lib.rs` declara `mod vuelve_y_gana;`; `src-tauri/src/database.rs` llama `crate::vuelve_y_gana::migrar(&conn)?` al final de `Database::migrate()`. Sin comandos Tauri nuevos, sin cambios en `initialize`, `EXPECTED_TABLES` ni `schema_migrations`, y sin enganche a ventas ni pantallas.
- **Tablas `vyg_` (v1 en `vyg_migraciones`)**: `vyg_clientes` (índice único `idx_vyg_clientes_telefono`), `vyg_movimientos` (índice único `idx_vyg_movimientos_venta_tipo` sobre `(venta_id, tipo)` e índice por cliente), `vyg_productos_sin_puntos`, `vyg_premios` y `vyg_avisos`. Sin claves foráneas hacia `sales` ni tablas existentes. Semillas: premios 100 (activo), 250 y 500 (inactivos).
- **Configuración**: en la tabla existente `app_config` con claves `vyg_modulo_activo` (false), `vyg_modulo_nombre` (`Vuelve y gana`), `vyg_fecha_activacion` (vacío) y `vyg_porcentaje_perdida` (25), sembradas con `INSERT OR IGNORE`. Helpers de lectura/escritura en `config.rs`.
- **API interna (`pub(crate)`)**: en `clientes`, `config` y `puntos` las funciones de datos NO abren transacciones propias y reciben `&Connection` para usarse dentro de `Database::with_transaction` (no reentrante). `migrar` es la excepción: gestiona su propia transacción (`unchecked_transaction`) y NO debe invocarse dentro de una transacción activa (se llama desde `Database::migrate`). Incluye configuración (`modulo_activo`, `nombre_modulo`, `porcentaje_perdida`, `fecha_activacion` y setters), clientes (`ClienteVyg`, `crear_cliente`, `buscar_cliente_por_telefono`, `obtener_cliente`), `calcular_puntos`, productos sin puntos (`marcar_producto_sin_puntos`, `quitar_producto_sin_puntos`, `productos_sin_puntos`), vencimiento (`procesar_vencimiento_cliente`, `procesar_vencimientos`), `sumar_puntos` (solo `puntos >= 0`; devuelve `ResultadoSuma`) y `registrar_compra`. `set_fecha_activacion` valida/normaliza fechas `YYYY-MM-DD HH:MM:SS` (vacío permitido).
- **Decisiones**: configuración en `app_config` con prefijo `vyg_`; migraciones atómicas con `unchecked_transaction` y control propio `vyg_migraciones` (v1), idempotentes al reabrir; vencimiento a los 15 días exactos considerando vencido cuando `fecha_actual >= vencen_en`; los vencidos se registran como movimiento (`venta_id NULL`, `puntos = -saldo`) antes de sumar; cada compra reinicia el plazo aunque dé 0 puntos si quedan puntos vigentes; mismo cálculo en efectivo y transferencia; redondeo en centavos sobre la suma de productos que sí suman. `sumar_puntos` no resta: canje/reversión/corrección usarán sus propios movimientos en fases posteriores.
- **Tests nuevos (18, inline, base temporal con `Database::new` y limpieza)**: cálculo de puntos y redondeo sobre la suma, exclusión y marcado idempotente de productos sin puntos, vencimiento a 15 días, vencimiento previo a la suma, reinicio del plazo, vencimientos masivos, índice único `(venta_id, tipo)` con vencimientos `venta_id NULL`, teléfono único, migración v1 sobre base con datos, reapertura idempotente sin pisar configuración/premios/datos, configuración por defecto con módulo desactivado, validación de `set_fecha_activacion` y constantes/CHECK de tipos de movimiento.
- **Validación**: `cargo check` OK; `cargo test` 181 passed / 0 failed (163 previos + 18 nuevos); `cargo clippy` sin advertencias en el módulo nuevo (71 advertencias preexistentes en otros módulos).
- **Pendiente / decisiones para Fase 3 (enganche a ventas y anulaciones)**:
  - (a) Idempotencia cuando una venta da 0 puntos: hoy `sumar_puntos` no inserta movimiento `suma` si `puntos == 0`, por lo que el índice único `(venta_id, tipo)` no bloquea una segunda llamada con la misma `venta_id`. Revisar y resolverlo al enganchar `crear_venta`/anulaciones.
  - (b) `sumar_puntos` con `venta_id = None` y `puntos > 0` no queda protegido por el índice único `(venta_id, tipo)`. Mantenerlo en cuenta para no crear sumas duplicadas sin venta.
  - (c) `procesar_vencimientos` solo selecciona clientes con `saldo_puntos > 0`; un saldo residual `<= 0` con `vencen_en` presente solo se limpia al llamar a `procesar_vencimiento_cliente` (no en el barrido masivo). Revisar cuando existan reversiones/correcciones con saldo negativo.
  - Fases 3-6 restantes: enganche a ventas/anulaciones/reset, canje, permisos del dueño, avisos, pantallas, verificación de respaldo/sync y prueba piloto. No se crearon comandos Tauri ni pantallas.

## Riesgos

- `with_transaction` no es reentrante: enganchar puntos llamando a métodos de `Database` dentro de la transacción provocaría deadlock; debe usarse la `&Connection` del closure.
- Varias rutas borran o modifican ventas (`deshacer_venta`, `resetear_ventas_dia`, `limpiar_historial_ventas`, limpieza de sync). Las tablas `vyg_*` no deben llevar FK hacia `sales` para no bloquear borrados; además `sale_items` no tiene `ON DELETE CASCADE` y la conexión de sync no activa `foreign_keys`.
- `lan.rs` inserta ventas sin pasar por `crear_venta`; no debe engancharse a puntos. Mi Cadena queda fuera.
- Permisos del dueño no se validan hoy en Rust; además `verificar_pin_usuario` devuelve `true` si el usuario no tiene PIN configurado (`Some(None)`): hay que detectar ese caso y pedir que cree un PIN. No existe sesión de usuario en Rust; el módulo debe crear la sesión al verificar el PIN de entrada, usarla en las correcciones y cerrarla al salir.
- No se puede hacer único `clientes.telefono` sin alterar tabla existente; hace falta una tabla `vyg_*` con teléfono único.
- Los pagos mixtos deben repartirse correctamente entre efectivo y transferencia; además el cálculo parte de la fecha de activación del módulo, que debe guardarse.
- No hay infraestructura de feature flags ni `src/features/`; `RUTAS` y `gruposMenu` son estáticos y la sección debe ocultarse con el módulo desactivado.
- No hay tests frontend y falta `src-tauri/tauri.vyg-dev.conf.json` (se crea en fase 2).

## Pendientes y dudas

- Plan de la fase 1 aprobado por el usuario.
- Verificación pendiente para fases posteriores (según `AGENTS.md`): comprobar si el respaldo y la sincronización en la nube incluyen las tablas `vyg_`.
