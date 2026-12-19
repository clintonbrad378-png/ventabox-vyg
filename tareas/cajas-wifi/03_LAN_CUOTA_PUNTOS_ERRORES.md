# Tarea 03 — LAN: cuota de cajas en registro/operaciones, bloqueos, errores y `en_linea`

## Objetivo
Hacer que el servidor LAN aplique el cupo de cajas de la licencia al registrar y operar puntos WiFi, rechace cajas nuevas sin cupo sin crear registros, respete bloqueos por licencia y por plan/negocio sin caer nunca a la tienda principal, propague códigos/mensajes claros y exponga `en_linea` en los dispositivos.

## Dependencias
- Depende de Tarea 01 (`LicenseData.cajas_extra`) y Tarea 02 (`bloqueado_licencia`, helpers de `plan.rs`, constantes/códigos).
- Comparte `src-tauri/src/commands/lan.rs` con Tarea 04: coordinar orden/merges.

## 1. Estado de un punto (`info_punto` / `DispositivoVisto`)
- `info_punto(conn, dispositivo_id)` debe leer además `COALESCE(bloqueado_licencia,0)`:
  - `bloqueado_plan` = `bloqueado` de la fila o negocio asignado inexistente/inactivo/bloqueado (misma regla actual; principal siempre false).
  - `bloqueado_licencia` = flag de licencia.
  - `bloqueado` efectivo = `bloqueado_plan || bloqueado_licencia`.
  - Conservar `negocio_id` asignado para la UI aunque esté bloqueado.
- `resolver_punto_operativo` debe devolver el negocio efectivo y los motivos/estado (`bloqueado` total, `bloqueado_plan`, `bloqueado_licencia`). Si el punto está bloqueado por cualquier motivo, el negocio efectivo NO puede ser la tienda principal como destino silencioso: devolver `negocio_id = 0` y estado bloqueado para que el llamador rechace la operación.
- Actualizar `DispositivoVisto` (`Serialize`) agregando:
  - `pub en_linea: bool` (calculado con `EN_LINEA_SEGUNDOS = 120`; `segundos_sin_contacto <= 120`).
  - `pub bloqueado_licencia: bool` y `pub bloqueado_plan: bool` (además de `bloqueado` combinado), para que la UI distinga el motivo y muestre “Mantener activa” cuando corresponda.
- Actualizar todos los constructores de `DispositivoVisto` (memoria, BD, tests):
  - En `LanServerState::registrar_contacto`: inicial `en_linea: true`, flags de bloqueo `false` (se completan al listar/actualizar).
  - En `listar_puntos_interno`: rellenar `en_linea`, `bloqueado`, `bloqueado_licencia`, `bloqueado_plan` desde `info_punto`.
  - Ordenar en línea primero (ya usa `EN_LINEA_SEGUNDOS`; puede usar `d.en_linea`).
- Añadir helper para clasificar código de bloqueo:
  - Si `bloqueado_licencia` → código `CAJA_BLOQUEADA_LICENCIA`.
  - Si `bloqueado_plan` → código `WIFI_BLOQUEADO` (o el que acuerde Tarea 02).
  - Si ambos, priorizar/devolver motivo claro (p. ej. licencia si además cupo, o mensaje combinado; documentar en pruebas).

## 2. Registro automático de dispositivos con control de cupo
Actualmente `persistir_contacto_db` inserta sin límite y `registrar_visita` ignora el error y registra en memoria igual. Cambiar:
- Crear una función transaccional testeable (p. ej. `persistir_contacto_db_tx(conn, id, nombre_equipo, ip, ahora, cajas_extra) -> Result<(), String>`) que dentro de la misma transacción:
  1. Compruebe si `dispositivo_id` ya existe en `wifi_puntos`.
  2. Si NO existe, llame `plan::validar_registro_punto(conn, id, cajas_extra)` **antes de insertar**. Si falla, devolver error (con código/mensaje) y no insertar nada.
  3. Si existe, actualizar contacto (equipo/IP/última conexión/veces) como hoy.
  4. Si no existe y la validación pasa, insertar fila (`bloqueado=0`, `bloqueado_licencia=0`, defaults) y, si la licencia es válida, asegurar sincronización de bloqueos dentro de la misma transacción (o dejar los flags por defecto si el cupo lo permite; no romper la elección manual existente).
- `registrar_visita` (o wrapper equivalente) debe:
  - Obtener `cajas_extra` de la licencia vigente (`db.licencia.validar()`). Si la licencia es inválida/vencida, usar `None` (comportamiento legacy actual: no bloquear registro ni tocar flags) para cumplir “si la licencia vence/es inválida no tocar bloqueos”.
  - Ejecutar la transacción de persistencia **antes** de insertar/actualizar la memoria de sesión. Si la transacción devuelve error por cupo, devolver el error al llamador sin modificar `LanServerState.dispositivos`, sin emitir evento y sin crear fila.
  - Si tiene éxito, actualizar memoria (`registrar_contacto`), `refrescar_contacto_db` (o integrar en la misma tx) y emitir `lan-dispositivo-conectado`.
  - Nota: el registro por IP sin id de dispositivo sigue funcionando usando la clave IP→id como hoy; el cupo también aplica.
- Los tres endpoints que llaman `registrar_visita` (`/api/ping`, `/api/ventas`, `/api/catalogo`) deben capturar el error de registro y responder HTTP 400 con JSON:
  ```json
  { "ok": false, "codigo": "CAJAS_LIMITE", "error": "<mensaje en español>" }
  ```
  sin ejecutar la operación. No crear fila ni memoria.
- Para dispositivos existentes bloqueados, el registro sí puede actualizar contacto; la operación se rechaza según el endpoint (ver abajo).

## 3. Endpoints HTTP (`atender`)
Actualizar el cierre de `atender` para poder responder errores con `codigo`:
- **`POST /api/ping`**:
  - Registrar visita; si falla por cupo → 400 con `CAJAS_LIMITE` (sin registrar).
  - Si registro OK: obtener estado del punto con `resolver_punto_operativo`/`info_punto`.
  - Responder 200 con `ok:true`, `negocio`, `version`, `punto`, `negocio_id`, `bloqueado` (combinado) y agregar `bloqueado_licencia`, `bloqueado_plan` y, si está bloqueado, `codigo`/`mensaje` informativo. Un ping de caja existente bloqueada sigue respondiendo 200 para que el teléfono sepa su estado, pero con flags claros.
- **`POST /api/ventas`**:
  - Registrar visita; si falla por cupo → 400 `CAJAS_LIMITE` sin importar ventas.
  - Si registro OK, procesar lote. Para **cada venta**, dentro de `with_transaction`:
    - Resolver el punto con el `conn` de la transacción (no una sola vez fuera del loop), incluyendo `bloqueado`, `bloqueado_licencia`, `bloqueado_plan`.
    - Si está bloqueado: no importar a principal ni al negocio; devolver error con código (`CAJA_BLOQUEADA_LICENCIA` o `WIFI_BLOQUEADO`) y mensaje en español.
    - Si no está bloqueado: enrutar a `importar_venta_negocio` si `negocio_id > 0`, o a `importar_venta` si es tienda principal. Nunca descontar la tienda principal para ventas de un punto bloqueado.
  - `ResultadoVenta` agrega `pub codigo: Option<String>`; en éxito `None`, en fallo el código correspondiente. El JSON por venta conserva `folio`, `ok`, `venta_id`, `ya_importada`, `aviso`, `error`, `codigo`.
- **`POST /api/catalogo`**:
  - Registrar visita; si falla por cupo → 400 `CAJAS_LIMITE`.
  - Resolver punto en el conn; si `bloqueado` (licencia o plan) → HTTP 400 JSON `{ok:false, codigo:"...", error:"..."}` sin devolver catálogo.
  - Si no está bloqueado, devolver `construir_catalogo_db(&conn, negocio_id)` (Tarea 04 agrega `ambito`, `negocio_id`).
- Otros errores de `atender` pueden seguir con `{ok:false,error}`; asegurar que el helper de respuesta de error admita `codigo` opcional.

## 4. Propagación de códigos/mensajes en el cliente
- `http_post_json`: cuando `ureq` devuelva error HTTP con cuerpo JSON, leer `error` y `codigo`; devolver un `Err(String)` que incluya ambos (p. ej. `"El servidor respondió 400 [CAJAS_LIMITE]: <mensaje>"`). Si el JSON de éxito trae `ok:false`, incluir `codigo`/`error` al construir el error de llamada.
- `enviar_ventas_interno`:
  - En resultados fallidos, leer `codigo` (si está) y armar detalle `Venta #N falló [CODIGO]: mensaje`.
  - Mantener la regla actual: solo marcar `subida_lan = 1` en ventas confirmadas; las fallidas quedan pendientes y `fallidas` se informa.
  - Si falla la llamada HTTP completa por 400 `CAJAS_LIMITE`, propagar el error (no marcar ventas).
- `sincronizar_catalogo_interno` / `lan_sincronizar_catalogo`: si falla el registro/catálogo por código, devolver el error con código visible en UI. El envío previo de ventas también debe propagar el código si falla.
- `ping_destino` / `lan_probar_conexion`: el error HTTP ya viajará con el mensaje/código de `http_post_json`.
- No romper el uso de `extras`/encabezados `X-Vb-Device`/`X-Vb-Nombre`.

## 5. Asignación, activación y olvido de puntos
- **`lan_asignar_punto`**:
  - Obtener licencia vigente (incluyendo `cajas_extra` y `es_pro`) antes de la transacción.
  - Dentro de `db.with_transaction`:
    - Validar negocio destino si `nid > 0` (existe, activo, no bloqueado por plan) como hoy.
    - Detectar si el dispositivo ya existe en `wifi_puntos`; si es nuevo, llamar `plan::validar_registro_punto(conn, &device, cajas_extra)` y rechazar con código/mensaje `CAJAS_LIMITE` sin insertar. El error devuelto al frontend debe contener claramente `CAJAS_LIMITE` y el mensaje.
    - Insertar/actualizar asignación (`negocio_id`, alias) como hoy.
    - Eliminar la lógica vieja de “Plan Básico 1 punto extra” (`fijar_punto_wifi_activo`, `validar_asignacion_punto` basada en es_pro). La asignación a negocio o a tienda principal no altera el cupo de por sí.
    - Resincronizar bloqueos: si licencia válida, `sincronizar_bloqueos(conn, es_pro, cajas_extra)`; si la licencia es inválida, solo recalcular bloqueo plan/negocio sin tocar flags de licencia (usar helper de plan o sincronizar solo `bloqueado`). No desbloquear/bloquear por licencia manualmente aquí.
  - Mantener evento `lan-punto-asignado`.
- **`activar_wifi_punto_plan`** (“Mantener activa”):
  - Validar licencia vigente y obtener `cajas_extra` (si inválida, devolver error sin tocar bloqueos).
  - En `with_transaction`: `plan::activar_punto_wifi(conn, &device, cajas_extra)`; actualizar flags de licencia intercambiando con la activa más antigua si cupo lleno o desbloqueando si sobra cupo. No tocar `bloqueado` plan/negocio.
  - Emitir evento para refrescar UI (p. ej. `lan-punto-asignado` con `dispositivo_id`/negocio actual) y devolver `Ok`.
- **`lan_eliminar_punto`**:
  - En `with_transaction`: borrar fila y, si la licencia vigente es válida, resincronizar bloqueos con `es_pro`/`cajas_extra` para que el cupo libre desbloquee automáticamente la caja bloqueada por licencia más antigua. Si licencia inválida, no tocar flags de licencia.
  - Quitar de memoria y mantener evento/retorno `bool`.
- **Negocios/almacenes**:
  - Verificar que `eliminar_negocio`, `activar_negocio`, `eliminar_almacen`, `activar_almacen` (Tarea 02) mantengan sincronizados los bloqueos de puntos WiFi (plan y cupo según corresponda). Al eliminar/activar negocio puede cambiar `bloqueado` de puntos; no debe alterarse la elección de cupo más allá de la sincronización normal.

## 6. Catálogo / negocio
- En `procesar_lote` y `/api/catalogo`, seguir usando `resolver_punto_operativo`/`info_punto` para enrutar al negocio correcto. La parte de ámbito y reemplazo autoritativo está en Tarea 04; coordinar los cambios del struct `CatalogoRespuesta` y `construir_catalogo_db` en el mismo archivo.

## Pruebas mínimas (Rust, `lan.rs`)
- Punto nuevo con licencia `Some(0)` y cupo lleno: registro falla con `CAJAS_LIMITE`; `wifi_puntos` no tiene fila nueva y la memoria/eventos no se modifican (probar helper transaccional).
- Punto existente bloqueado por licencia: registro/actualización de contacto no crea otra fila; venta se rechaza con `CAJA_BLOQUEADA_LICENCIA` y no toca `sales`/`stock` principal.
- Punto bloqueado por negocio inactivo/bloqueado: venta rechazada con `WIFI_BLOQUEADO`; no cae a tienda principal.
- Venta de punto asignado a negocio activo: se importa al negocio y no descuenta tienda principal (mantener pruebas existentes).
- `ResultadoVenta` serializa `codigo`; `enviar_ventas_interno` informa código y no marca `subida_lan` en fallidas (probar con BD si es viable).
- `DispositivoVisto`/`listar_puntos_interno`: `en_linea` verdadero/falso según umbral 120 s y flags `bloqueado_licencia`/`bloqueado_plan` correctos.
- `lan_asignar_punto` (o helper transaccional) rechaza caja nueva sin cupo sin insertar; permite reasignar dispositivo existente; no depende de `es_pro` para el cupo WiFi.
- `activar_wifi_punto_plan` intercambia bloqueo por licencia con la activa más antigua o desbloquea si sobra cupo; no modifica `bloqueado` plan/negocio.
- `lan_eliminar_punto` libera cupo y desbloquea la caja bloqueada por licencia más antigua.
- Respuestas/errores HTTP incluyen `codigo` y mensaje en español (si se testea por helper de respuesta; no es obligatorio levantar TCP en tests).

## Criterios de aceptación
- Ninguna caja nueva se registra sin cupo (ni por ping/ventas/catálogo ni por asignación manual).
- Un punto bloqueado nunca importa ventas ni catálogo a la tienda principal.
- “Mantener activa” funciona con la semántica acordada y no toca bloqueos de plan.
- Códigos y mensajes claros llegan al cliente y a la UI.
- `cargo test --offline` en `src-tauri` pasa.
