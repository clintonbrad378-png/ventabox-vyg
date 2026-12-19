# Tarea 01 — Licencias firmadas: `cajas_extra`, demo, CLI Node y app móvil emisora

## Objetivo
Agregar el campo firmado `cajas_extra` a las licencias nuevas en la app VentaBox, la app móvil de licencias y el generador CLI Node, sin romper licencias legacy ni vectores de firma existentes. La demo debe quedar limitada a Plan Básico con `cajas_extra = 0`.

## Contrato acordado
- `LicenseData` agrega al final, después de `fingerprint_method`:
  ```rust
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cajas_extra: Option<u32>,
  ```
- `None` = legacy sin límite; `Some(n)` = límite con `n >= 0`, siempre serializado (incluso `0`).
- Mismo struct y orden campo a campo en:
  - `src-tauri/src/license.rs` (`LicenseData` sin `PartialEq`, no hace falta agregarlo).
  - `license-cli/mobile/src-tauri/src/license.rs` (`LicenseData` ya deriva `PartialEq, Eq`).
- Los generadores nuevos (CLI Node, app móvil y `crear_licencia_con_plan`) deben emitir **siempre** `cajas_extra` con default `0` si no se especifica.
- Helpers sugeridos en `LicenseData`: `es_legacy_cajas()` / `cajas_extra` directo, y si se desea `max_cajas()` = `cajas_extra.map(|n| n.saturating_add(2))`, `max_moviles()` = `cajas_extra.map(|n| n.saturating_add(1))`.
- La firma cubre la re-serialización compacta de `data`; alterar `cajas_extra` debe fallar validación.

## Pasos

### 1. App principal `src-tauri/src/license.rs`
- Agregar `cajas_extra` al struct `LicenseData`.
- `generar_demo` y `validar_demo`: devolver `cajas_extra: Some(0)`.
- Actualizar todos los constructores de `LicenseData` en tests con `cajas_extra: None` (legacy) salvo donde se pruebe `Some(0)`/`Some(n)`.
- Agregar pruebas:
  - Demo generada y validada tiene `cajas_extra == Some(0)` y `es_pro() == false`.
  - Licencia nueva con `Some(0)` serializa `cajas_extra:0` al final y valida firma.
  - Licencia con `Some(n)` conserva el valor.
  - Licencia legacy sin campo (`None`) valida igual que antes (no romper compatibilidad de JSON).
  - Manipular `cajas_extra` (cambiar 0→1, quitarlo de una nueva o agregarlo a una legacy) provoca `FirmaInvalida`.
- Si corresponde, registrar/actualizar en `license.rs` logs o tests existentes de demo sin romper expectativas.

### 2. App móvil emisora `license-cli/mobile/`
- `src-tauri/src/license.rs`:
  - Agregar `cajas_extra: Option<u32>` al struct (mismo orden/atributos).
  - Agregar parámetro `cajas_extra: u32` a `generar_licencia_con_fecha_plan` y `crear_licencia_con_plan` (o diseñar wrapper que emita `Some(cajas_extra)`), validando siempre `u32` (no hace falta límite superior salvo que se decida; rechazar valores inválidos en parseo de UI).
  - `generar_licencia_con_plan`/`crear_licencia_con_plan` deben emitir `cajas_extra: Some(cajas_extra)`.
  - Los tests de vectores históricos `SIG_B64`, `SIG2_B64`, `SIG_PRO_B64` deben seguir usando un helper de test que genere `cajas_extra: None` (legacy), porque esos vectores se firmaron sin el campo. No cambiar los valores esperados de esos vectores.
  - Actualizar tests existentes que construyan `LicenseData` con `cajas_extra: None`; agregar pruebas de firmas nuevas con `Some(0)` y `Some(n)`, de rechazo al manipular/quitar `cajas_extra`, y de que el JSON compacto tenga el campo al final.
- `src-tauri/src/commands.rs`:
  - `crear_licencia` agrega parámetro `cajas_extra: Option<u32>` (o `u32` con default desde frontend) y lo pasa a `crear_licencia_con_plan`. Default `0` si llega `None`/vacío.
  - Validar que el valor sea entero `>= 0`; devolver mensaje en español si no.
- `src/api.js`:
  - `crearLicencia(cliente, fingerprint, dias, plan = "basico", cajasExtra = 0)` invocando `crear_licencia` con `{ cliente, fingerprint, dias, plan, cajasExtra }`.
- `src/main.js`:
  - Agregar campo de formulario “Cajas extra” (input numérico `min="0"`, step 1, ayuda clara: “Cada caja extra habilita 1 teléfono/tablet adicional. Básico incluye PC + 1 móvil; Pro también usa este cupo.”).
  - Incluir `cajasExtra` al llamar `api.crearLicencia`; validar entero `>= 0`.
  - Actualizar hint viejo que decía “hasta 1 negocio extra, 1 almacén extra y 1 punto WiFi extra activos”: aclarar que Plan Básico permite 1 negocio extra y 1 almacén extra, y que las cajas/móviles dependen de `cajas_extra` (PC + 1 móvil con 0 extra; cada extra suma 1 móvil) tanto en Básico como en Pro.
  - Mostrar en el resultado/historial si es útil el plan y las cajas extra; no es obligatorio rediseñar historial si `history.rs` no guarda el campo, pero no romper el guardado.
- `license-cli/index.mjs`:
  - Ampliar parser de argumentos para aceptar guiones medios: `^--([\w-]+)=(.*)$` y `^--([\w-]+)$`.
  - Agregar `--cajas-extra` con default `0`, validar entero `>= 0` (rechazar vacío/no numérico/negativo/decimal).
  - Incluir `cajas_extra: cajasExtra` en `data` al final, siempre presente aunque sea `0`.
  - Actualizar ayuda/uso y logs de salida.
  - `generarLicencia` debe recibir `cajasExtra` y firmar `JSON.stringify(data)` con el campo incluido.
  - Probar manualmente con la seed de test o al menos `node --check` y una generación de prueba; coordinar pruebas con Tarea 06.

## Criterios de aceptación
- Licencias nuevas generadas por CLI Node, app móvil y app de escritorio incluyen `cajas_extra` firmado.
- Demo devuelve `Some(0)` y no es Pro.
- Licencias legacy sin `cajas_extra` siguen validando; los tres vectores históricos siguen pasando.
- Cambiar `cajas_extra` invalida la firma.
- Los generadores permiten `0` y valores `> 0`; rechazan negativos/no enteros.
- `cargo test --offline` en `src-tauri` y `license-cli/mobile/src-tauri` pasa (salvo fallos preexistentes ajenos; documentar).
- `node --check license-cli/index.mjs` sin errores.

## Dependencias / notas
- No tocar traducciones EN/PT.
- No borrar archivos untracked ni cambios previos sin relación.
