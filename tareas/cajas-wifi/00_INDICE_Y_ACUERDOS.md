# Tareas: cajas extra, WiFi por negocio e inventario autoritativo

Reparto sugerido del trabajo para corregir el flujo WiFi/inventario y agregar el límite firmado `cajas_extra`.
Cada archivo `.md` es una tarea o bloque de trabajo asignable. Respetar el orden de dependencias y los acuerdos de este índice.

## Archivos

1. `01_LICENCIAS_Y_GENERADORES.md` — campo firmado `cajas_extra`, demo, CLI Node y app móvil emisora.
2. `02_BASE_DATOS_PLAN_CAJAS.md` — migración v37, `bloqueado_licencia`, cuota en `plan.rs`, `estado_cajas`.
3. `03_LAN_CUOTA_PUNTOS_ERRORES.md` — registro automático de puntos, rechazo por cupo, bloqueos, códigos HTTP y `en_linea`.
4. `04_CATALOGO_POR_NEGOCIO.md` — `/api/catalogo` con ámbito y reemplazo autoritativo del inventario del teléfono.
5. `05_UI_WIFI_Y_LICENCIA.md` — pantallas de Puntos WiFi, Licencia, tarjetas/avisos y textos en español.
6. `06_PRUEBAS_Y_ENTREGA.md` — pruebas Rust, build frontend, APK por GitHub Actions y checklist manual.

## Orden y paralelización

- **01** puede iniciar primero o en paralelo con **02** acordando el contrato `LicenseData.cajas_extra: Option<u32>` y `sincronizar_bloqueos(conn, es_pro, cajas_extra)`.
- **02** depende del contrato de 01 (puede programarse contra el tipo aunque 01 aún no esté fusionado).
- **03** y **04** tocan ambos `src-tauri/src/commands/lan.rs`. Conviene asignarlos a una misma persona/secuencia o coordinar muy bien los merges para evitar conflictos.
- **05** depende de los comandos/estructuras de 02, 03 y 04 (`estado_cajas`, campos de bloqueo, `en_linea`, ámbito del catálogo).
- **06** se ejecuta al integrar, más verificación manual.

## Acuerdos técnicos cerrados (no cambiar sin actualizar todas las tareas)

### Licencia y firma
- Agregar al final de `LicenseData` (después de `fingerprint_method`):
  ```rust
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cajas_extra: Option<u32>,
  ```
- `None` = licencia legacy sin campo → **sin límite de cajas** hasta vencer.
- `Some(n)` = licencia nueva con límite; `n` es entero `>= 0`; **siempre se serializa**, incluso `0`.
- La firma Ed25519 cubre `serde_json::to_string(&data)`. Alterar/agregar/quitar `cajas_extra` debe invalidar la firma.
- Mantener el mismo struct, orden de campos y serialización en `src-tauri/src/license.rs` y `license-cli/mobile/src-tauri/src/license.rs`.
- La demo es siempre Plan Básico y debe devolver `cajas_extra: Some(0)` en `generar_demo` y `validar_demo`.
- No romper firmas/vectores existentes (`SIG_B64`, `SIG2_B64`, `SIG_PRO_B64`) que corresponden a licencias legacy sin `cajas_extra`.

### Cupo de cajas
- Plan Básico: 2 cajas totales = PC + 1 móvil (`cajas_extra = 0`).
- Cada unidad de `cajas_extra` habilita 1 móvil más.
- Total permitido incluyendo PC = `2 + cajas_extra`.
- Móviles permitidos = `1 + cajas_extra`.
- Aplica a **Básico y Pro** (el cupo WiFi depende de la licencia, no de `es_pro`).
- `es_pro` sigue controlando únicamente los límites de negocios/almacenes del Plan Básico (`LIMITE_BASICO = 1`).
- Todos los `wifi_puntos` consumen cupo de cajas, incluidos los de tienda principal.

### Bloqueos persistentes
- Migración v37 agrega `bloqueado_licencia INTEGER NOT NULL DEFAULT 0` a `wifi_puntos`.
- `bloqueado`: bloqueo por plan/negocio (negocio asignado inexistente/inactivo/bloqueado). Los puntos de tienda principal siempre quedan `bloqueado = 0`.
- `bloqueado_licencia`: bloqueo por cupo de la licencia. Puede afectar también puntos de tienda principal.
- Nunca borrar cajas, ventas ni inventario al bajar cupo. Solo bloquear.
- Renovación con menos cupo (Opción A): conservar activas por licencia las cajas más antiguas hasta el límite y bloquear por licencia el excedente.
- Si sube `cajas_extra` o sobra cupo, desbloquear por licencia las cajas bloqueadas más antiguas hasta completar cupo.
- “Mantener activa”: si la caja elegida está bloqueada por licencia y hay cupo libre, desbloquearla; si el cupo está lleno, intercambiar su bloqueo con la caja activa por licencia más antigua. No tocar bloqueos por plan/negocio.
- Una caja nueva sin cupo se rechaza sin crear fila ni registrarla en memoria.
- El control de cupo debe ejecutarse dentro de `with_transaction`.
- Si la licencia está vencida o es inválida, no sincronizar ni tocar bloqueos (mantener comportamiento actual).

### Códigos de error propuestos para LAN/API
- `CAJAS_LIMITE`: intento de registrar una caja nueva sin cupo disponible.
- `CAJA_BLOQUEADA_LICENCIA`: caja existente bloqueada por cupo de licencia que intenta operar.
- `WIFI_BLOQUEADO`: caja bloqueada por plan/negocio (o bloqueo combinado) que intenta operar.
- Mensajes en español claros, indicando que se requiere más `cajas_extra`/nueva licencia o usar “Mantener activa”.

### Catálogo del teléfono
- `/api/catalogo` incluye `ambito` (`"negocio"` o `"principal"`), `negocio_id`, `negocio` (nombre) y `config`/`productos`.
- En ámbito `negocio`, el teléfono hace reemplazo autoritativo de su inventario local, incluso si el catálogo viene vacío: desactivar productos ausentes y dejar stock en 0 sin borrar filas ni historial.
- En ámbito `principal`, conservar el comportamiento actual (catálogo vacío no vacía la base local).
- Las ventas del teléfono nunca deben caer a la tienda principal si el punto está bloqueado.

### Restricciones del proyecto
- Solo español. No trabajar traducciones EN/PT; el fallback de `t()` al texto español es suficiente.
- No instalar herramientas Android locales. El APK se valida con GitHub Actions (`.github/workflows/build-android.yml`).
- Hay cambios sin commit en el working tree; no revertir ni borrar archivos ajenos/untracked preexistentes.
- No romper licencias existentes ni los vectores de firma actuales.
- Tests base: `cd src-tauri && cargo test --offline`, `cd license-cli/mobile/src-tauri && cargo test --offline`, `npm run build`.
