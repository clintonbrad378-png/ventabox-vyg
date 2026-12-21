# Tarea 02 · Existencias del día: entradas, traslados, precio y catálogo de unidades

- **Origen:** `tareas/Tareas nuevas/Tarea 02.md` (agregar a Existencias del día las columnas de entradas, unidad de medida configurable, traslados y precio de venta).
- **Estado:** Backend y frontend completados (2026-12-21). Frontend verificado con build (`MiCaja.jsx` con 9 columnas y `UnidadMedidaSelect` en 3 páginas).
- **Archivos:** `src-tauri/src/commands/history.rs`, `src-tauri/src/commands/unidades.rs` (nuevo), `src-tauri/src/commands/mod.rs`, `src-tauri/src/database.rs`, `src-tauri/src/lib.rs`; `src/pages/MiCaja.jsx`, `src/components/UnidadMedidaSelect.jsx` (nuevo), `src/pages/Almacenes.jsx`, `src/pages/InventarioGeneral.jsx`, `src/pages/InventarioTienda.jsx`, `src/i18n/translations.js`.

## Plan

- [x] Ampliar `ExistenciaDia` con `entradas`, `traslados` y `precio_venta` (la unidad de medida ya venía en el struct).
- [x] Ventana temporal: turno abierto si la fecha seleccionada es la del turno; si no, día completo.
- [x] `entradas`: `stock_entry` con destino tienda + movimientos `transfer` (general→tienda y almacén→tienda).
- [x] `traslados`: solo merma de tienda (`waste.tipo_origen='tienda'`), sin sumar el movimiento `waste` asociado.
- [x] `precio_venta`: `COALESCE(store_inventory.precio_venta, products.precio_unitario)`.
- [x] Tabla `unidades_medida` + siembra en la migración v38.
- [x] Comandos `listar_unidades_medida` y `crear_unidad_medida`, registrados en `lib.rs`.
- [x] Tests inline (ventana/entradas/traslados/precio y catálogo con duplicado case-insensitive).
- [x] Validación: `cargo check`, `cargo test` (134 pasados, 0 fallidos) y `cargo clippy --all-targets`. Hay 136 `#[test]` estáticos: 2 están bajo `#[cfg(target_os = "windows")]` en `fingerprint.rs` y no se compilan en Linux, por eso corren 134.

## Decisiones de alcance

- Entradas y mermas se acotan al turno abierto cuando la fecha consultada es la del turno (comparando `abierta_at` con prefijo de fecha); si no hay turno o la fecha es otra, se usa el día completo (`00:00:00`–`23:59:59`). Decisión tomada con el usuario.
- La columna «Traslados» cuenta **solo merma de tienda**. No se suman transferencias ni el movimiento `waste` (doble conteo). Decisión tomada con el usuario.
- Entradas/traslados no se atribuyen a dependiente: el filtro de dependiente sigue afectando solo Vendidas y el dinero (importe/por_cobrar).
- Se mantiene la firma `existencias_dia(fecha, dependiente)`; los campos nuevos son aditivos y el frontend ya los muestra (Entradas, Traslados y Precio venta en `MiCaja.jsx`).
- `crear_unidad_medida` devuelve **error** si la unidad ya existe (sin distinguir mayúsculas) en vez de la fila existente, para que el frontend no confunda «ya existía» con «se creó».
- CRUD mínimo: solo listar y crear. No hay renombrar/eliminar todavía.
- El catálogo es configuración local: no se sincroniza con Supabase ni con la LAN, y no se agregó a `UPSERT_TABLES`/`REPLACE_TABLES` de `sync.rs`.

## Problemas detectados

### P-001 · Media · Abierto

- **Qué pasó:** `movements` y `waste` no guardan turno de caja ni dependiente; no hay forma exacta de saber qué entradas/mermas pertenecen a un turno o a una persona.
- **Dónde:** `src-tauri/src/commands/history.rs` (`existencias_dia_conn`), tablas `movements` y `waste`.
- **Impacto:** las columnas Entradas/Traslados se aproximan por ventana horaria (hora de apertura del turno o día completo); una fila registrada con otra hora o desde otro equipo puede quedar fuera o dentro de más.
- **Acción:** documentado y decidido con el usuario. Solución real sería guardar `sesion_caja_id`/usuario en los movimientos.

### P-002 · Media · Abierto

- **Qué pasó:** no existe traslado tienda→almacén ni almacén→almacén; los únicos `transfer` van hacia la tienda.
- **Dónde:** `src-tauri/src/commands/inventory.rs`, `src-tauri/src/commands/warehouses.rs`.
- **Impacto:** la columna «Traslados» solo puede mostrar merma de tienda; un traslado de salida de tienda no se vería.
- **Acción:** decisión del usuario: Traslados = solo merma. Si se agregan esos traslados, ampliar la columna.

### P-003 · Media · Abierto

- **Qué pasó:** el catálogo de unidades es local y no viaja al móvil/panel ni a Supabase.
- **Dónde:** tabla `unidades_medida` (`src-tauri/src/database.rs`), `src-tauri/src/sync.rs`.
- **Impacto:** cada equipo tiene su propia lista; una unidad creada en la computadora no aparece en el móvil ni en el panel.
- **Acción:** anotado como problema abierto. Si se requiere, sincronizarlo como catálogo de solo lectura.

### P-004 · Baja · Abierto

- **Qué pasó:** `products.unidad_medida` y `store_inventory.unidad_medida` pueden divergir (el inventario de tienda guarda su propia unidad).
- **Dónde:** `ExistenciaDia.unidad_medida` usa la del producto (`p.unidad_medida`), mientras cada movimiento de entrada conserva la unidad con la que se registró.
- **Impacto:** el número de Entradas puede estar en otra unidad que la mostrada en la fila.
- **Acción:** documentado; unificar la fuente de unidad queda pendiente.

### P-005 · Baja · Abierto

- **Qué pasó:** la merma de almacén/general no aparece en «Traslados».
- **Dónde:** consulta de traslados en `existencias_dia_conn` (`tipo_origen='tienda'`).
- **Impacto:** el total de merma del negocio no coincide con la suma de las columnas de cada tienda.
- **Acción:** decisión de alcance (la columna es de tienda). Si se pide merma total, agregar una columna o filtro aparte.

### P-006 · Baja · Abierto

- **Qué pasó:** las entradas se detectan por el JSON `data` (`"destino":"tienda"`) y por `tipo='transfer'`, sin campo estructurado.
- **Dónde:** `existencias_dia_conn` (`LIKE '%"destino":"tienda"%'`).
- **Impacto:** si cambia el formato del JSON o se agrega otro destino que también entre a tienda, el conteo se desvía en silencio.
- **Acción:** documentado; el patrón ya se usaba para reconstruir el inicial. Mejor sería columnas `destino`/`origen` en `movements`.

### P-007 · Baja · Abierto

- **Qué pasó:** si el turno se abrió después de una entrada del mismo día, esa entrada no aparece en Entradas (la ventana empieza en `abierta_at`).
- **Dónde:** ventana temporal de `existencias_dia_conn`.
- **Impacto:** Entradas del turno puede ser menor que las del día aunque la fecha sea la misma.
- **Acción:** es la semántica pedida (acotar al turno); se anota para que quede explícito.

### P-008 · Baja · Abierto

- **Qué pasó:** la siembra de unidades corre una sola vez en la migración v38; si el usuario borra una unidad que un producto sigue usando, el producto conserva el texto libre pero la unidad no reaparece en el catálogo.
- **Dónde:** migración v38 (`src-tauri/src/database.rs`).
- **Impacto:** el selector puede no ofrecer una unidad que sí está en uso; el texto del producto sigue funcionando.
- **Acción:** documentado. No se resiembra a propósito para no resucitar unidades borradas.

### P-009 · Baja · Abierto

- **Qué pasó:** el catálogo no tiene comando para eliminar o renombrar; una unidad creada por error queda para siempre.
- **Dónde:** `src-tauri/src/commands/unidades.rs`.
- **Impacto:** CRUD incompleto (mínimo pedido).
- **Acción:** pendiente; agregar `eliminar_unidad_medida` (validando uso) y `renombrar` si el cliente lo pide.

## Frontend (segunda ronda)

### P-010 · Baja · Corregido

- **Qué pasó:** la lista de unidades por defecto estaba hardcodeada y repetida en 3 archivos (`Almacenes.jsx`, `InventarioGeneral.jsx`, `InventarioTienda.jsx`).
- **Dónde:** `src/components/UnidadMedidaSelect.jsx:9` (`UNIDADES_POR_DEFECTO`), usado por las 3 páginas.
- **Impacto:** cambiar una unidad obligaba a tocar 3 sitios y podían quedar desincronizados.
- **Acción:** corregido en el frontend: selector único reutilizable con el catálogo y la creación de unidades en un solo lugar.

### P-011 · Baja · Abierto

- **Qué pasó:** la tabla de existencias pasó a 9 columnas y exige scroll horizontal en pantallas angostas.
- **Dónde:** `src/pages/MiCaja.jsx` (tabla de Existencias del día).
- **Impacto:** en móvil o ventanas pequeñas hay que desplazarse para ver Precio venta o Importe.
- **Acción:** documentado. Opciones: ocultar columnas secundarias en pantallas pequeñas o una vista de tarjetas.

### P-012 · Baja · Abierto

- **Qué pasó:** el fallback de unidades por defecto del frontend duplica la siembra de la migración v38; si una cambia, se ofrecen listas distintas cuando falla `listar_unidades_medida`.
- **Dónde:** `src/components/UnidadMedidaSelect.jsx:9` frente a la siembra de `src-tauri/src/database.rs` (migración v38).
- **Impacto:** divergencia silenciosa entre la lista de respaldo y la del catálogo; solo aplica cuando el comando falla.
- **Acción:** documentado. Ideal: el fallback debería ser una sola fuente (catálogo) o una constante compartida generada desde el backend.

## Observaciones del tester-backend (segunda ronda)

### P-013 · Media · Corregido

- **Qué pasó:** en la migración v38 el `CREATE UNIQUE INDEX ... COLLATE NOCASE` podía fallar si una base intermedia tuviera duplicados case-insensitive (`KG` y `kg`); como corre dentro de `migrar_en_transaccion`, `Database::new` devolvía Err y la app no arrancaba.
- **Dónde:** `src-tauri/src/database.rs` (migración v38, antes del índice único).
- **Impacto:** arranque imposible en una base con duplicados.
- **Acción:** corregido: `DELETE ... WHERE id NOT IN (SELECT MIN(id) ... GROUP BY nombre COLLATE NOCASE)` antes de crear el índice (conserva la fila más antigua). Test: `migracion_v38_deduplica_antes_del_indice_unico`.

### P-014 · Baja · Corregido

- **Qué pasó:** `fecha` no se normalizaba; `NaiveDate::parse_from_str` acepta `2026-1-5` pero la comparación textual y `starts_with` asumen ceros a la izquierda, dejando la ventana vacía o ignorando el turno.
- **Dónde:** `src-tauri/src/commands/history.rs` (`existencias_dia_conn`).
- **Impacto:** con una fecha sin ceros, Entradas/Traslados salían en 0 (o sin turno).
- **Acción:** corregido: tras validar se reformatea a `%Y-%m-%d` y se usa ese valor en todas las comparaciones. Cubierto en `existencias_dia_suma_entradas_traslados_y_precio` (`2026-1-15` da lo mismo que `2026-01-15`).

### P-015 · Baja · Abierto (decisión)

- **Qué pasó:** la merma de tienda con `incluir_en_calculo = 0` también se cuenta en «Traslados».
- **Dónde:** consulta de traslados en `existencias_dia_conn`.
- **Impacto:** «Traslados» muestra la merma física registrada, no solo la que afecta el cálculo de ganancias; puede no coincidir con los reportes que excluyen la merma no incluida.
- **Acción:** pendiente de decisión. Criterio actual: la columna refleja la merma física del turno/día; si se quiere la calculable, filtrar por `incluir_en_calculo = 1`.

### P-016 · Baja · Abierto

- **Qué pasó:** si `store_inventory.precio_venta` es 0 (no NULL), `COALESCE` devuelve 0 y no cae al `products.precio_unitario`.
- **Dónde:** `src-tauri/src/commands/history.rs` (`precio_venta` en el SELECT principal).
- **Impacto:** Precio venta puede verse en 0 aunque el producto tenga costo/precio. Es la misma convención de `listar_inventario_tienda` (`inventory.rs:75`), así que las pantallas son coherentes.
- **Acción:** documentado; decide el usuario si 0 debe tratarse como «sin precio» (`NULLIF(si.precio_venta, 0)`).

### P-017 · Baja · Corregido

- **Qué pasó:** faltaba cobertura discriminatoria en los tests de existencias y del catálogo.
- **Dónde:** `src-tauri/src/commands/history.rs` y `src-tauri/src/commands/unidades.rs` (tests inline).
- **Impacto:** regresiones de ventana u orden podían pasar desapercibidas.
- **Acción:** corregido: el test de existencias ahora cubre `waste`/`transfer` fuera de la ventana del turno y la normalización de fecha; el de unidades verifica el orden por nombre NOCASE.

## Observaciones del revisor (ronda final)

### P-018 · Baja · Corregido

- **Qué pasó:** `UnidadMedidaSelect` con `value` vacío mostraba la primera unidad del catálogo mientras el estado seguía vacío.
- **Dónde:** `src/components/UnidadMedidaSelect.jsx` (select de unidades).
- **Impacto:** lo mostrado no coincidía con el valor real del formulario.
- **Acción:** corregido: placeholder «Sin unidad» y select controlado por `value`.

### P-019 · Baja · Corregido

- **Qué pasó:** un fallo de refresco después de una carga exitosa vacía revivía las unidades por defecto.
- **Dónde:** `src/components/UnidadMedidaSelect.jsx` (`cargar`).
- **Impacto:** el catálogo vacío se rellenaba con el fallback aunque la carga previa hubiera sido correcta.
- **Acción:** corregido: se recuerda la carga exitosa (`cargadoOk`) y el fallback solo aplica si nunca hubo catálogo.

### P-020 · Baja · Abierto

- **Qué pasó:** los errores del backend se muestran en español crudo aunque la UI esté en en/pt.
- **Dónde:** mensajes de error de comandos Tauri (por ejemplo `crear_unidad_medida`) mostrados por `useToast`.
- **Impacto:** mezcla de idiomas en la interfaz.
- **Acción:** patrón actual de la app, no es una regresión de T02; se anota para una tarea de i18n de errores.

### P-021 · Baja · Abierto

- **Qué pasó:** la importación con destino tienda registra un movimiento `create`, que no entra en la columna Entradas (solo cuentan `stock_entry` destino tienda y `transfer`).
- **Dónde:** importación (`src-tauri/src/commands/import.rs` y flujo de importación) frente a `existencias_dia_conn`.
- **Impacto:** el stock importado no se refleja en Entradas del día.
- **Acción:** documentado; si se quiere incluir, decidir si `create` con destino tienda es una entrada.

### P-022 · Baja · Corregido

- **Qué pasó:** huecos de tests en la ronda anterior.
- **Dónde:** `src-tauri/src/database.rs` y `src-tauri/src/commands/history.rs` (tests inline).
- **Impacto:** regresiones del índice único, del límite superior de la ventana o del filtro de dependiente podían pasar desapercibidas.
- **Acción:** corregido: el test de deduplicación verifica que el índice único rechaza `'kg'` con `'KG'`; el de existencias cubre un movimiento del día siguiente (límite `hasta`) y que `entradas`/`traslados` no cambian con `dependiente`.

## Ronda de pruebas aleatorias de `existencias_dia` (a pedido del usuario)

Se agregaron dos tests con datos pseudoaleatorios deterministas (LCG propio, semillas fijas) que comparan
`existencias_dia_conn` contra SQL directo sobre las tablas, para hoy y para una fecha pasada con y sin
snapshot del día siguiente, con y sin filtro de dependiente.

### P-023 · Baja · Corregido

- **Qué pasó:** la reversión del inicial sumaba `movements` de tipo `stock_entry` sin filtrar `product_id IS NOT NULL`; un solo movimiento con producto NULL (la columna lo permite: datos viejos, importados o sincronizados) hacía fallar todo el comando con «Invalid column type Null at index: 0, name: product_id» y la sección de existencias quedaba sin datos.
- **Dónde:** `src-tauri/src/commands/history.rs` (`entradas_hist` dentro de `existencias_dia_conn`).
- **Impacto:** la sección completa dejaba de cargar por una fila que no es atribuible a ningún producto.
- **Acción:** corregido: `AND product_id IS NOT NULL`, igual que la consulta de la ventana y la de ajustes. Test: `existencias_dia_ignora_movimientos_sin_producto`.

### P-024 · Baja · Abierto (documentado)

- **Qué pasó:** para una fecha pasada sin snapshot del día siguiente, `restantes = max(inicial − vendidas, 0)` ignora entradas, traslados, ajustes y transferencias de salida del día, así que la fila no reconcilia con esas columnas.
- **Dónde:** `src-tauri/src/commands/history.rs` (`restantes` en `existencias_dia_conn`).
- **Impacto:** en fechas pasadas sin snapshot del día siguiente el restante es una aproximación; el `max(0)` además oculta faltantes negativos.
- **Acción:** documentado y fijado por el test aleatorio (`existencias_dia_aleatorio_fecha_pasada_cuadra_con_las_tablas`); no se cambió por ser una simplificación documentada en el código.

### P-025 · Baja · Abierto (documentado)

- **Qué pasó:** con inicial estimado (sin snapshot), la fila no cuadra exactamente: `inicial + entradas − traslados − vendidas + ajustes − salidas = restantes + (transferencias a tienda − transferencias de salida)`, porque la reversión no descuenta las transferencias a tienda ni repone las de salida.
- **Dónde:** `src-tauri/src/commands/history.rs` (reversión del `inicial`).
- **Impacto:** el usuario ve una diferencia igual a las transferencias netas del día mientras el inicial sea estimado.
- **Acción:** documentado (limitación ya conocida); el test aleatorio verifica exactamente esa desviación para que un cambio futuro la haga visible.

### P-026 · Baja · Abierto (documentado)

- **Qué pasó:** una transferencia de tienda a un punto de venta (`transfer_negocio`, cadena) descuenta `store_inventory` pero no se revierte en el inicial ni aparece en Entradas/Traslados.
- **Dónde:** `src-tauri/src/commands/history.rs` frente a `src-tauri/src/commands/cadena.rs` (transferencia a negocio).
- **Impacto:** misma familia que P-025; el inicial estimado queda desviado por la salida.
- **Acción:** documentado; el test aleatorio incluye salidas y las reconcilia en la identidad de la fila.
