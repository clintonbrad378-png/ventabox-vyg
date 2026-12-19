# Tarea 04 — Catálogo por ámbito y reemplazo autoritativo del inventario del teléfono

## Objetivo
Hacer que `/api/catalogo` identifique el ámbito de la foto (tienda principal o negocio asignado) y que el teléfono aplique el catálogo del negocio como reemplazo autoritativo de su inventario local, incluso si el negocio no tiene stock/productos, sin conservar stock de la tienda principal ni borrar filas/historial.

## Dependencias
- Comparte `src-tauri/src/commands/lan.rs` con Tarea 03; coordinar quién integra primero o trabajar secuencialmente.
- El rechazo de puntos bloqueados y el registro con cupo corresponden a Tarea 03; aquí enfocarse en construcción/respuesta del catálogo y aplicación local en el teléfono.

## 1. Respuesta del servidor (`construir_catalogo_db`)
En `src-tauri/src/commands/lan.rs`, ampliar el JSON devuelto:
```json
{
  "ok": true,
  "ambito": "negocio",          // "negocio" si negocio_id > 0; "principal" si 0
  "negocio_id": 3,               // 0 para tienda principal
  "negocio": "Punto Bandera",   // nombre del negocio/punto o nombre de tienda principal (conservar campo actual)
  "version": "...",
  "generado": "...",
  "config": { "limite_transferencia": ... },
  "productos": [ ... ]
}
```
- Para `negocio_id == 0`: `ambito = "principal"`, `negocio_id = 0`, `negocio` = nombre de tienda principal (comportamiento actual).
- Para `negocio_id > 0`: `ambito = "negocio"`, `negocio_id = negocio_id`, `negocio` = nombre del negocio; conservar validación de negocio activo/no bloqueado y la consulta actual que trae solo filas de `negocio_inventory` (puede devolver `productos: []` si el negocio está vacío).
- Actualizar pruebas existentes de `construir_catalogo_db` para verificar `ambito`/`negocio_id`/`negocio` (sin romper asserts actuales de `negocio` y `config`).

## 2. Parseo en el teléfono (`CatalogoRespuesta` y sincronización)
Ampliar `CatalogoRespuesta` (con `#[serde(default)]` para compatibilidad):
```rust
#[derive(Debug, Deserialize)]
struct CatalogoRespuesta {
    #[serde(default)]
    ambito: Option<String>,
    #[serde(default)]
    negocio_id: Option<i64>,
    #[serde(default)]
    negocio: Option<String>,
    #[serde(default)]
    config: Option<CatalogoConfig>,
    #[serde(default)]
    productos: Vec<CatalogoProducto>,
}
```
- Determinar si la respuesta es de negocio:
  - `ambito.as_deref() == Some("negocio")` o, por compatibilidad con servidores viejos, `negocio_id.unwrap_or(0) > 0`.
  - Caso contrario, ámbito principal (conservar exactamente el comportamiento actual, incluido que un catálogo vacío NO desactive productos locales).
- Actualizar todos los constructores de `CatalogoRespuesta` en tests con `ambito: None/Some(...)`, `negocio_id`, `negocio` según el caso.
- `SincroResultado` agrega metadatos serializables:
  - `pub ambito: Option<String>` (`"negocio"`/`"principal"`),
  - `pub negocio_id: Option<i64>`,
  - `pub negocio: Option<String>`.
  Rellenarlos en `aplicar_catalogo`/`sincronizar_catalogo_interno` aunque el catálogo esté vacío (con `principal` por defecto si el servidor viejo no envía ámbito). No romper la serialización que consume la UI.

## 3. Aplicación autoritativa en el teléfono (`aplicar_catalogo`)

### Regla general
- **Ámbito principal**: no cambiar la semántica actual:
  - catálogo vacío no desactiva ni vacía nada;
  - `aplicar_stock_catalogo` mantiene sus omisiones actuales (sin fila y cantidad <= 0; sin precio/costo confiable no aplica).
- **Ámbito negocio**: la foto del negocio es la única autoridad sobre el inventario de tienda local del teléfono:
  - Todo producto activo local que no esté en la lista del catálogo se desactiva (`products.activo = 0`) aunque la lista venga vacía.
  - Todo producto del catálogo se crea/actualiza como hoy (match por `LOWER(nombre)` con `capitalizar`).
  - El stock local de tienda (`store_inventory`) debe reflejar exactamente el stock del negocio, incluso si el negocio no tiene filas (catálogo vacío) o las cantidades son 0.
  - Nunca borrar filas de `products`, `store_inventory`, `sales`, `sale_items` ni movimientos: solo desactivar/actualizar cantidad a 0 y conservar historial.
  - Registrar movimientos de auditoría coherentes (tipo `delete` para desactivaciones como hoy; `stock_adjust` cuando se ajusta stock a 0 o se reemplaza cantidad/precio).

### Cambios concretos sugeridos
1. En la fase de desactivación de productos ausentes:
   - Cambiar la condición `if !catalogo.productos.is_empty()` a `if ambito_negocio || !catalogo.productos.is_empty()`.
   - Si el catálogo está vacío en ámbito negocio, desactivar todos los productos activos locales usando la misma consulta (sin temp table o con tabla vacía), insertando los mismos movimientos `delete` y contando `productos_desactivados`.
2. Ajustar `aplicar_stock_catalogo` agregando un parámetro `autoritativo: bool` (o función separada):
   - En modo autoritativo (`ámbito negocio`):
     - `precio_venta = if tienda.precio_venta > 0 { tienda.precio_venta } else if costo > 0 { costo } else { 0.0 }`; no hacer `return Ok(())` por falta de precio/costo confiable.
     - Si existe fila en `store_inventory`: actualizar siempre `cantidad`, `precio_venta`, `stock_minimo`, `updated_at` cuando haya diferencia (incluida cantidad 0); conservar la fila aunque quede en 0. Mantener logs `stock_adjust` por delta/precio.
     - Si no existe fila: insertarla aunque `cantidad <= 0` (al menos cuando el producto esté en el catálogo del negocio), reflejando cantidad 0 si corresponde. Insertar movimiento si aplica; contar `stock_actualizado` cuando se crea/actualiza stock relevante.
   - En modo principal: mantener el código actual tal cual (early returns, no insertar filas con cantidad <= 0).
   - En ámbito negocio, aplicar el stock también para productos del catálogo con `activo = false` (la respuesta del negocio puede incluir filas de `negocio_inventory` de productos inactivos); en ámbito principal conservar el comportamiento actual.
   - Si en ámbito negocio un producto del catálogo viene con `tienda: None` (defensivo), dejar su stock local en 0 (no conservar stock viejo).
3. Después de procesar los productos del catálogo, si `ambito_negocio`:
   - Poner en 0 la `cantidad` de toda fila de `store_inventory` cuyo producto local (activo o inactivo) NO aparezca en el catálogo por nombre normalizado; conservar la fila, actualizar `updated_at`, e insertar movimiento `stock_adjust` si la cantidad previa era distinta de 0. Contar esos cambios en `stock_actualizado`.
   - Si el catálogo está vacío, esto equivale a dejar todo `store_inventory.cantidad = 0` (sin borrar filas) y todos los productos activos desactivados.
   - Verificar que las filas de productos presentes en el catálogo pero con cantidad 0 también queden en 0 (cubierto por el punto 2).
4. Mantener `history::capturar_inicio_dia` y `app_config`/límite de transferencia como hoy.
5. `sincronizar_catalogo_interno`:
   - Rellenar `res.ambito`, `res.negocio_id`, `res.negocio` a partir de la respuesta (inferir `"principal"`/0 si faltan).
   - Emitir `lan-catalogo-aplicado` cuando haya cambios (productos/stock) con el payload actual más `ambito`, `negocio_id`, `negocio` para que la UI pueda mostrar contexto.
   - Si la respuesta del servidor trae `ok:false` con `error`/`codigo` (p. ej. bloqueo), devolver error incluyendo código/mensaje; no aplicar catálogo.

## Pruebas mínimas (Rust, `lan.rs`)
- `construir_catalogo_db` para negocio devuelve `ambito == "negocio"` y `negocio_id`; para principal devuelve `ambito == "principal"` y `negocio_id == 0`.
- **Negocio vacío**: base local con productos activos y stock de tienda (simulando tienda principal) + ventas/historial; aplicar `CatalogoRespuesta` con `ambito: Some("negocio"), negocio_id: Some(n), productos: []`:
  - todos los productos locales quedan `activo = 0`;
  - todas las filas de `store_inventory` conservan su fila pero `cantidad = 0`;
  - no se borran ventas/movimientos/productos;
  - `productos_desactivados` y `stock_actualizado` reflejan los cambios.
- **Negocio con stock**: catálogo con un producto del negocio (incluye cantidad 0 y/o precio 0) y otro producto local ausente (de la tienda principal):
  - el producto coincidente queda con la cantidad/precio del negocio (aunque el precio sea 0);
  - el ausente queda inactivo y con stock 0;
  - no se conserva stock previo de la tienda principal.
- **Principal vacío**: comportamiento actual intacto (productos activos y stock local se conservan). Mantener el test existente `sincroniza_desactiva_productos_s_del_telefono` y adaptarlo a los nuevos campos del struct.
- **Compatibilidad**: respuesta sin `ambito` y sin `negocio_id` se trata como principal; con `negocio_id > 0` se trata como negocio.
- `SincroResultado` serializa metadatos de ámbito/negocio.

## Criterios de aceptación
- El teléfono asignado a un negocio vacío no conserva productos activos ni stock de la tienda principal.
- El teléfono con negocio con stock muestra exactamente el inventario de `negocio_inventory` como su tienda local, sin borrar historial.
- La tienda principal mantiene el comportamiento actual (catálogo vacío no vacía la base).
- `cargo test --offline` en `src-tauri` pasa.
