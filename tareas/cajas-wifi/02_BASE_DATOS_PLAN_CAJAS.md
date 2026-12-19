# Tarea 02 — Migración v37, sincronización de cupo en `plan.rs` y comando `estado_cajas`

## Objetivo
Implementar el control backend del cupo de cajas definido por `cajas_extra`, distinguiendo bloqueo por licencia (`bloqueado_licencia`) del bloqueo por plan/negocio (`bloqueado`), conservando todos los datos y exponiendo el estado de cajas a la UI.

## Dependencias
- Requiere el contrato de Tarea 01: `LicenseData.cajas_extra: Option<u32>` y `LicenseData::es_pro()`.

## 1. Base de datos (`src-tauri/src/database.rs`)
- Agregar columna `bloqueado_licencia INTEGER NOT NULL DEFAULT 0` a `wifi_puntos`:
  - Incluirla en el `CREATE TABLE IF NOT EXISTS wifi_puntos` de `initialize`.
  - Asegurarla con `asegurar_columna(&conn, "wifi_puntos", "bloqueado_licencia", "bloqueado_licencia INTEGER NOT NULL DEFAULT 0")` junto a las demás columnas aseguradas (antes de `check_database`).
  - Agregar migración v37 en `migrate`: si `current_version < 37`, ejecutar en transacción con `registrar_migracion(c, 37)` (opcionalmente crear índice `idx_wifi_puntos_bloqueado_licencia` si aporta; no es obligatorio).
- Actualizar tests de esquema:
  - El test que espera `version == 36` debe esperar `37` (renombrar/actualizar según corresponda).
  - Verificar que `wifi_puntos` tiene `bloqueado` y `bloqueado_licencia` tras `Database::new`.
  - Mantener/ajustar tests existentes (`>= 33`, reapertura de base migrada, etc.).
- Regla crítica: la migración no borra ni modifica datos existentes; los valores por defecto quedan en `0`.
- Recordar que `Database::with_transaction` mantiene el Mutex bloqueado: las funciones de `plan.rs` reciben `&Connection` y no deben llamar métodos de `Database`.

## 2. `src-tauri/src/plan.rs`

### Firma y semántica de `sincronizar_bloqueos`
Nueva firma:
```rust
pub fn sincronizar_bloqueos(
    conn: &Connection,
    es_pro: bool,
    cajas_extra: Option<u32>,
) -> Result<(), String>
```
- **Negocios y almacenes**: conservar la lógica actual del Plan Básico/Pro:
  - `es_pro == true`: desbloquear todos (`bloqueado = 0`).
  - `es_pro == false`: máximo `LIMITE_BASICO = 1` activo/desbloqueado por categoría; conservar el más antiguo si hay exceso, respetar elección si ya hay exactamente uno desbloqueado. Sin borrar filas.
- **Puntos WiFi — bloqueo por plan/negocio (`bloqueado`)**:
  - Puntos con `negocio_id IS NULL OR negocio_id <= 0` (tienda principal): siempre `bloqueado = 0`.
  - Puntos asignados a negocio (`negocio_id > 0`): `bloqueado = 1` si el negocio no existe, está inactivo o tiene `bloqueado != 0`; si no, `bloqueado = 0`.
  - Este flag ya NO depende de `es_pro` ni del cupo de cajas.
- **Puntos WiFi — cupo por licencia (`bloqueado_licencia`)**:
  - `cajas_extra == None` (legacy): sin límite → todos `bloqueado_licencia = 0`.
  - `cajas_extra == Some(n)`:
    - `max_moviles = 1 + n` (usar `saturating_add` al convertir a `i64`/`u32`).
    - Contar puntos con `COALESCE(bloqueado_licencia,0) = 0` sobre **todos** los `wifi_puntos` (incluidos tienda principal y los bloqueados por plan/negocio).
    - Si activos por licencia > `max_moviles`: conservar los más antiguos activos y marcar `bloqueado_licencia = 1` a los excedentes (orden de antigüedad: `created_at ASC, rowid ASC`; usar `created_at` vacío como antiguo/orden estable).
    - Si activos por licencia < `max_moviles` y hay bloqueados por licencia: desbloquear automáticamente los más antiguos hasta alcanzar el cupo (o hasta agotar bloqueados).
    - Si activos por licencia == `max_moviles`: no cambiar nada por licencia (respetar la elección manual hecha con “Mantener activa”).
  - No tocar `bloqueado` al recalcular cupo, ni viceversa.
- Separar helpers internos, por ejemplo:
  - `sincronizar_wifi_plan(conn)` para recalcular solo `bloqueado` (lo usa `activar_negocio` y el propio `sincronizar_bloqueos`).
  - `sincronizar_wifi_licencia(conn, cajas_extra)` para el cupo.
  - `activar_negocio` ya no necesita `cajas_extra`; al activar negocio debe recalcular `bloqueado` de puntos (helper de plan), no el cupo.
  - `activar_almacen` no afecta puntos WiFi.
- Mantener helpers existentes de negocios/almacenes (`validar_limite_negocios`, `validar_limite_almacenes`, `validar_negocio_operable`, `validar_almacen_operable`, `activar_negocio`, `activar_almacen`) con su comportamiento actual.

### Helpers nuevos para cupo de cajas
Implementar funciones reutilizables (nombres sugeridos; coordinar con Tarea 03):
- `pub fn validar_registro_punto(conn: &Connection, dispositivo_id: &str, cajas_extra: Option<u32>) -> Result<(), String>`:
  - Si `dispositivo_id` ya existe en `wifi_puntos`: `Ok(())` (no es caja nueva).
  - Si `cajas_extra == None`: `Ok(())`.
  - Si `Some(n)`: si `COUNT(*) FROM wifi_puntos >= 1 + n` → `Err(MSG_CAJAS_LIMITE)`; si no, `Ok(())`.
  - No inserta ni modifica filas.
- `pub fn activar_punto_wifi(conn: &Connection, dispositivo_id: &str, cajas_extra: Option<u32>) -> Result<(), String>` (reemplaza el uso de `es_pro` en la activación de puntos):
  - Verificar que el punto existe en `wifi_puntos`; si no, error claro.
  - Si `cajas_extra == None`: desbloquear por licencia ese punto (`bloqueado_licencia = 0`) y devolver Ok (legacy sin límite).
  - Si `Some(n)` con `max = 1 + n`:
    - Contar activos por licencia (`bloqueado_licencia = 0`).
    - Si el punto elegido ya está `bloqueado_licencia = 0`: no hacer nada (Ok) o asegurar desbloqueo; no romper cupo.
    - Si el punto está bloqueado por licencia:
      - Si activos < `max`: además de desbloquearlo, no desbloquear otros por esta acción si con esto alcanza el cupo; (si siguen sobrando cupos, un sync posterior podrá desbloquear los más antiguos, o aplicar la regla de sync de forma coherente). Lo importante: la caja elegida queda desbloqueada.
      - Si activos >= `max` (normalmente ==): bloquear por licencia (`=1`) a la caja **activa por licencia más antigua** distinta de la elegida y desbloquear la elegida (`=0`). Si el cupo es 0 móviles (no ocurre con `cajas_extra >= 0`, mínimo 1 móvil), manejar sin panic.
    - No tocar el flag `bloqueado` (plan/negocio).
  - Implementar dentro de una sola transacción al invocar el comando (el comando usa `with_transaction`).
- `pub fn estado_cajas(conn: &Connection, cajas_extra: Option<u32>) -> Result<EstadoCajas, String>` (o construir el struct en `commands/license.rs`):
  - `cajas_extra: Option<u32>`
  - `legacy: bool` (`cajas_extra.is_none()`)
  - `moviles_permitidos: Option<u32>` (`cajas_extra.map(|n| n.saturating_add(1))`)
  - `total_permitido: Option<u32>` (`cajas_extra.map(|n| n.saturating_add(2))`, incluye PC)
  - `usadas: u32` = `1 + COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)=0` (incluye PC)
  - `disponibles: Option<u32>` = `total_permitido.map(|t| t.saturating_sub(usadas))`; `None` si legacy
  - `bloqueadas_licencia: u32` = `COUNT(*) WHERE COALESCE(bloqueado_licencia,0)!=0`
  - `bloqueadas_plan: u32` = `COUNT(*) WHERE COALESCE(bloqueado,0)!=0`
  - `bloqueadas: u32` = cantidad de filas de `wifi_puntos` con `bloqueado=1 OR bloqueado_licencia=1` (únicas; aclarar en UI que hay desglose)
  - `registradas: u32` = `1 + COUNT(*) FROM wifi_puntos` (total de cajas registradas incluyendo PC)
  - Derivar `Serialize` con nombres snake_case (como el resto de structs Tauri del proyecto).

### Código y mensajes
Definir constantes en `plan.rs`:
- `MSG_CAJAS_LIMITE`: mensaje claro en español, por ejemplo: “No hay cupo disponible para una caja nueva. La licencia actual permite {n} caja(s) móvil(es) además de la PC. Solicita una licencia con más cajas extra o usa «Mantener activa» para elegir otra caja.”
- `MSG_CAJA_BLOQUEADA_LICENCIA`: “Esta caja está bloqueada por el límite de cajas de la licencia. Usa «Mantener activa» para elegirla o solicita una licencia con más cajas extra.”
- `CODIGO_CAJAS_LIMITE = "CAJAS_LIMITE"`.
- `CODIGO_CAJA_BLOQUEADA_LICENCIA = "CAJA_BLOQUEADA_LICENCIA"`.
- `CODIGO_WIFI_BLOQUEADO = "WIFI_BLOQUEADO"` (plan/negocio).
Mantener `MSG_WIFI_BLOQUEADO` u otro texto existente si se usa, pero coordinarlo con Tarea 03.

## 3. Comando `estado_cajas` y callers
- Implementar en `src-tauri/src/commands/license.rs`:
  ```rust
  #[tauri::command]
  pub fn estado_cajas(db: State<Database>) -> Result<EstadoCajas, String>
  ```
  - Validar licencia con `db.licencia.validar()?` (si vencida/inválida devuelve error y **no** toca bloqueos).
  - Dentro de `db.with_transaction`, sincronizar bloqueos con `data.es_pro()` y `data.cajas_extra`, y calcular `EstadoCajas`.
  - Si la sincronización falla, devolver error.
- Registrar `commands::license::estado_cajas` en `src-tauri/src/lib.rs`.
- Actualizar TODOS los callers de `sincronizar_bloqueos` a la nueva firma:
  - `src-tauri/src/commands/license.rs`:
    - `obtener_estado_licencia`: `data.es_pro()`, `data.cajas_extra`.
    - `activar_licencia`: `data.es_pro()`, `data.cajas_extra`.
    - `generar_licencia_demo`: usar `data.es_pro()` y `data.cajas_extra` (demo `Some(0)`), no hardcodear `false`.
  - `src-tauri/src/commands/cadena.rs` (`eliminar_negocio`): obtener `data = db.licencia.validar()?` y pasar `data.es_pro(), data.cajas_extra`.
  - `src-tauri/src/commands/warehouses.rs` (`eliminar_almacen`): igual.
  - Cualquier otro caller que aparezca con `grep -rn "sincronizar_bloqueos"`.
- En comandos que crean/eliminan y ya validan licencia, no cambiar el comportamiento de licencia vencida/inválida.
- Revisar `src-tauri/src/commands/cadena.rs` y `warehouses.rs` por si al eliminar/activar negocios/almacenes hay que resincronizar bloqueos WiFi (`bloqueado` plan) además de cupo.

## Pruebas mínimas en `plan.rs` / `database.rs`
- Licencia `Some(0)`: máximo 1 punto móvil; con 2 o 3 puntos existentes se bloquean por licencia los más nuevos y se conservan los más antiguos; datos siguen existiendo.
- Licencia legacy `None`: todos los puntos quedan `bloqueado_licencia = 0` sin importar cantidad.
- Licencia `Some(1)`/`Some(2)`: habilita 2/3 móviles.
- Subir cupo (`Some(0)` → `Some(1)`, o borrar un punto y resincronizar) desbloquea automáticamente los bloqueados por licencia más antiguos.
- Si hay exactamente el máximo activo por licencia y se elige manualmente otro punto con `activar_punto_wifi`, se intercambia con el activo más antiguo y no se cambian los bloqueos plan/negocio.
- Bajar cupo de `Some(2)` a `Some(0)` no borra filas de `wifi_puntos` ni ventas/inventario; solo marca `bloqueado_licencia`.
- Puntos de tienda principal cuentan para el cupo (con `Some(0)` y 1 punto principal + 1 punto negocio, el más nuevo queda bloqueado por licencia).
- Puntos de negocio bloqueado/inactivo tienen `bloqueado = 1` y no se confunden con `bloqueado_licencia`.
- `validar_registro_punto`: permite dispositivo existente aunque esté bloqueado; rechaza nuevo con `MSG_CAJAS_LIMITE` cuando no hay cupo; permite con legacy.
- `estado_cajas`: valores correctos para demo/Some(0), legacy (`legacy=true`, `disponibles=None`), conteos de usadas/bloqueadas/registradas.
- Migración: versión 37 y columna `bloqueado_licencia` presente.

## Criterios de aceptación
- Todos los callers compilan con la firma de 3 parámetros.
- No se pierde ningún dato al bajar cupo o cambiar plan.
- `estado_cajas` registrado y funcional.
- `cargo test --offline` en `src-tauri` pasa.
