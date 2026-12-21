# Revisión de seguridad · consolidado de hallazgos y estado

- **Fecha:** 2026-12-21
- **Origen:** revisión de seguridad del proyecto (revisores externos) y decisiones del usuario sobre qué corregir.
- **Veredicto global:** **CAMBIOS NECESARIOS.**
- **Alcance aplicado en esta ronda:** S-A6 (hash del PIN del panel) y la parte de S-A8 (protección de la clave de licencias). El resto queda documentado con su estado.
- **Convención de IDs:** `S-A` = alto, `S-M` = medio, `S-B` = bajo. Las ubicaciones `archivo:línea` son las citadas por los revisores.

## Resumen

| Severidad | Total | Aplicado | Parcial | Pendiente | Descartado por el usuario |
|---|---|---|---|---|---|
| Altos | 10 | 1 (S-A6) | 1 (S-A8) | 3 | 5 |
| Medios | 14 | — | — | 11 | 3 |
| Bajos | 13 | — | — | 13 abiertos | — |

## Hallazgos altos

| ID | Hallazgo | Ubicación | Estado |
|---|---|---|---|
| S-A1 | Servidor LAN sin autenticación real: PIN difundido por UDP, `bind 0.0.0.0`, único control el header `X-VB-Pin`, `/api/ops` sin rol. | `commands/lan.rs:683,691-702` (UDP), `:460-461` (bind), `:915` (header), `:2450-2577` (`/api/ops`) | **Descartado por el usuario** (nada por ahora; documentado). |
| S-A2 | Importación LAN confía en el precio/costo enviados por el cliente y no valida stock. | `lan.rs:1414-1439, 1705-1716` | **Descartado por el usuario.** |
| S-A3 | El móvil adopta servidores descubiertos sin confirmación y aplica catálogo sin autenticar. | `lan.rs:3948, 4479-4515, 3227, 3535` | **Descartado por el usuario.** |
| S-A4 | `service_role` en claro en SQLite y en los respaldos, legible vía asset protocol. | `commands/sync.rs:133`; `backup.rs:113-116`; `tauri.conf.json:26-30` | **Descartado por el usuario** (mitigación pendiente de decisión). |
| S-A5 | Brute force del PIN del panel: sin rate-limit y PIN mínimo de 4. | `supabase/config.toml:7`; `index.ts:65-116`; `sync.rs:260-265` | **Pendiente** (no aprobado aún). |
| S-A6 | PIN del panel: la app guarda bcrypt pero la función comparaba SHA-256. | `index.ts:91-92` vs `sync.rs:289,312-316` | **Aplicado en esta ronda** (ver abajo). |
| S-A7 | CSP `null` y asset scope `$APPDATA/**`. | `tauri.conf.json:26-30` | **Pendiente.** |
| S-A8 | Clave privada de licencias en el árbol del proyecto y prefijo filtrado en un log de sesión. | `license-cli/private_key.txt`; `license-cli/session-91eb....md:472` | **Parcial:** permisos 600 y log borrado en esta ronda; rotación **descartada por el usuario**. |
| S-A9 | Autorización de usuarios/permisos/caja solo en la UI. | `commands/access.rs:209-442`; `AuthContext.jsx:26-30` | **Pendiente** (requiere sesión en backend). |
| S-A10 | Gerente sin PIN en instalación nueva y `pin_hash` NULL acepta cualquier PIN. | `database.rs:1439-1443`; `access.rs:370-372`; `AuthContext.jsx:64-74` | **Descartado por el usuario** (no por ahora). |

## Hallazgos medios destacados

| ID | Hallazgo | Ubicación | Estado |
|---|---|---|---|
| S-M1 | Demo falsificable por sal pública. | `license.rs:187,219-221,287-309` | Pendiente. |
| S-M2 | Anti-rollback evadible borrando `.license_state`. | `license.rs:364,495-550` | Pendiente. |
| S-M3 | PIN local sin lockout. | `access.rs:356-396` | Pendiente. |
| S-M4 | Rutas arbitrarias en `importar_productos` / `save_qr_image`. | `commands/import.rs:40,49`; `qr_image.rs:34,38`; `archivos.rs:12-30` | Pendiente. |
| S-M5 | Validación de URL de sync por prefijo: puede enviar `service_role` a un host remoto. | `commands/sync.rs:63-77,111-116` | Pendiente. |
| S-M6 | Acciones destructivas de `SyncSection` sin gate de gerente. | `SyncSection.jsx:267-346` | Pendiente. |
| S-M7 | Caché del panel en `localStorage` sin caducidad ni limpieza al cerrar sesión. | `panel/app.js:26-57,496-501` | Pendiente. |
| S-M8 | Respaldos con secretos y sin permisos restrictivos. | `backup.rs:100-128,380-388` | Pendiente. |
| S-M9 | Comandos Tauri de escritura/red sin validar licencia. | `lan.rs:447-484,2699`; `sync.rs:190-195`; `settings.rs:52-61` | Pendiente. |
| S-M10 | Verificación de firma con `verify` en vez de `verify_strict`. | `license.rs:142-144` | Pendiente. |
| S-M11 | PIN de 6 dígitos del LAN sin rate-limit. | `lan.rs:340-343,911-922` | **Descartado por el usuario** (dentro de S-A1). |
| S-M12 | El PIN del panel da acceso a datos sensibles sin roles. | `index.ts:14-24,130-160` | **Descartado por el usuario** (dentro de S-A4/panel). |
| S-M13 | Documentos internos publicados junto al panel. | `.github/workflows/deploy-panel.yml:36` | Pendiente. |
| S-M14 | DoS en el servidor LAN: un hilo por conexión, sin límite de lotes. | `lan.rs:512-524, 56` | **Descartado por el usuario.** |

## Hallazgos bajos

| ID | Hallazgo | Ubicación | Estado |
|---|---|---|---|
| S-B1 | Escape incompleto en la impresión del panel. | `app.js:414,438,454` | Abierto. |
| S-B2 | Scope de devtools. | `capabilities/default.json:7` | Abierto. |
| S-B3 | `pin_hash` se puede dejar en NULL (`establecer_pin_usuario` con PIN vacío) y `verificar_pin_usuario` entonces acepta cualquier PIN; sin confirmación de gerente. | `access.rs:308-324, 370-372` | Abierto (relacionado con S-A10). |
| S-B4 | `quick_check` puede recrear la BD ante un error de E/S. | `database.rs:596-607,669-674` | Abierto. |
| S-B5 | `limpiar_movimientos` sin tombstone. | `movements.rs:45-50` | Abierto. |
| S-B6 | `opener:default` con scope amplio. | `capabilities/default.json:9` | Abierto. |
| S-B7 | Validación numérica incompleta en products/inventory. | — | Abierto. |
| S-B8 | Bomba de descompresión con el logo del ticket. | `settings.rs:194-205` | Abierto. |
| S-B9 | FileProvider Android con `external-path "."`. | `gen/android/.../file_paths.xml:3` | Abierto. |
| S-B10 | `get_qr_image` sin confinar. | `qr_image.rs:79-92` | Abierto. |
| S-B11 | Token del panel en `localStorage`. | `panel/app.js:15-16` | Abierto. |
| S-B12 | Fingerprint con prefijo `HOST-`. | `fingerprint.rs:91` | Abierto. |
| S-B13 | PIN mínimo del almacén de clave móvil. | `license-cli/mobile/src-tauri/src/keys.rs:26` | Abierto. |

## Notas

- **gerente-mobile duplica `license.rs` y el modelo de acceso.** `license-cli/mobile/src-tauri/src/license.rs` (824 líneas) reproduce la lógica de `src-tauri/src/commands/license.rs` (272 líneas), con divergencias, y también verifica firmas con `verify` (líneas 203 y 403). Cualquier corrección de licencias debe replicarse en las dos copias.
- **No se implementó rate-limit** del panel (S-A5) ni lockout local (S-M3): no están aprobados.
- Los hallazgos descartados no se corrigen en esta ronda; quedan documentados para que la decisión no se pierda.

## Acciones pendientes del usuario

1. **Rotar la clave de licencias si cambia de opinión.** Para evaluar la exposición: `git log --all -- license-cli/private_key.txt` (verificado el 2026-12-21: sin resultados; el archivo está ignorado en `.gitignore:28`).
2. **Redeplegar la Edge Function `consulta`** (`supabase functions deploy consulta`) tras el fix del hash del PIN; sin redeploy, el login del panel sigue fallando.
3. **Probar el instalador en Windows sin WebView2.**

## Detalle de lo aplicado en esta ronda

### S-A8 · Protección de la clave de licencias

- `ls -l` antes: `-rwxr-xr-x 1 jorge-rivas jorge-rivas 44 license-cli/private_key.txt`.
- `chmod 600 license-cli/private_key.txt` → después: `-rw-------` (600; `getfacl` muestra `user::rw-`, `group::---`, `other::---`). El archivo no se movió ni se borró: `license-cli/index.mjs:119` lo lee desde el directorio de la CLI.
- Log de sesión borrado: `license-cli/session-91eb51dd-4167-48f7-be45-0037440c2d9a.md`. Confirmado antes con `grep -n "xS1h"`: coincidencias en las líneas 478 (material truncado, citado como :472 por el revisor), 7668 (placeholder de la UI) y 8137 (contenido embebido).

### S-A6 · Hash del PIN del panel

- Archivo: `supabase/functions/consulta/index.ts`.
- La app (`sync.rs`) guarda y sube `pin_hash` con bcrypt (`$2b$...`, `DEFAULT_COST`) y solo trata como legacy el SHA-256 hex.
- Se agregó `import bcrypt from "npm:bcryptjs@2.4.3";` y un helper `verifyPin(pin, stored)`:
  - hash `$2a$`/`$2b$`/`$2y$` → `bcrypt.compare` (un error de hash inválido devuelve `false`, sin filtrar detalles);
  - hash hex de 64 caracteres → SHA-256 como ruta legacy;
  - cualquier otro formato → `false`.
- Los mensajes de error (`PIN no configurado en el sistema`, `PIN incorrecto`) y el contrato de respuesta (`{ token, exp }`) no cambian.

### Validación

- `deno` no está disponible en el entorno → no se pudo ejecutar `deno check supabase/functions/consulta/index.ts`; se hizo revisión estática del archivo.
- No se compiló Rust: no se tocó código Rust en esta ronda.
