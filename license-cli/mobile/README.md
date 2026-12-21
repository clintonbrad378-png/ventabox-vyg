# VentaBox Licencias (Android · Tauri 2)

App móvil para emitir, guardar y validar licencias firmadas de **VentaBox Inventario**
(Ed25519), equivalente a `license-cli/index.mjs` pero con interfaz gráfica y
almacenamiento cifrado de la clave privada en el teléfono.

## Qué hace

- **Nueva**: genera una licencia `.lic` firmada (cliente, fingerprint, 30/90/180/365
  días o días personalizados de 1 a 3650). Permite **escanear el QR** del
  fingerprint con la cámara (solo Android), **guardar el `.lic`** en el
  almacenamiento del teléfono (selector SAF) y **copiar el JSON** al portapapeles.
- **Historial**: guarda localmente las últimas 2000 licencias emitidas en este
  dispositivo para volver a guardarlas, copiarlas o borrarlas.
- **Validar**: elige un `.lic` o pega su JSON y verifica firma Ed25519, formato y
  vigencia. Usa la clave pública de la clave importada o, si no hay ninguna, la
  clave pública actual de VentaBox.
- **Ajustes**: importar `private_key.txt` una sola vez, desbloquear/bloquear con
  PIN, cambiar PIN, reemplazar la clave, borrar la clave del dispositivo.

## Seguridad

- La clave privada **nunca** se embebe en el APK ni se sube al repositorio: se
  importa en el teléfono desde `private_key.txt` (seed base64 de 32 bytes).
- Se guarda cifrada en `app_data_dir/clave.json` con **Argon2id** (parámetros por
  defecto del crate `argon2`) + **XChaCha20-Poly1305** y AAD
  `ventabox-licencias-clave-v1`. El PIN no se almacena.
- Al arrancar la app la clave está siempre **bloqueada**; se desbloquea con el PIN
  y se vuelve a bloquear sola si la app pasa más de 5 minutos en segundo plano.
- Avisa si la clave pública derivada no coincide con la clave pública actual de
  VentaBox (`PUBLIC_KEY_B64` en `src-tauri/src/license.rs` de VentaBox): en ese
  caso las licencias no serán aceptadas hasta actualizar esa constante.
- La app no genera claves nuevas: solo importa la clave existente.

## Compatibilidad de licencias

Los structs `LicenseData` / `LicenseFile` y la firma replican exactamente
`license-cli/index.mjs` y la validación de VentaBox:

- `data`: `{ cliente, fingerprint, emitida, expira, features, fingerprint_method }`
- `features`: `["inventario", "reportes"]`, `fingerprint_method`: `null`
- `expira = hoy + días` en fecha local `AAAA-MM-DD`
- Firma Ed25519 sobre `serde_json::to_string(&data)`
- JSON del archivo con 2 espacios de indentación (lo que produce `JSON.stringify(..., null, 2)`)
- Verificación de `.lic`: `serde_json::from_str`, firma sobre `to_string(&data)` y vigencia

Los tests de Rust (`cargo test`) incluyen vectores generados con Node a partir de
`index.mjs` y verifican, si existen en el repo, los `.lic` reales.

## Desarrollo en escritorio (Linux)

Requisitos: Rust estable, Node 20+, y las dependencias de Tauri 2 para Linux
(webkit2gtk-4.1, gtk3, etc.; en Ubuntu: `libwebkit2gtk-4.1-dev build-essential
curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`).

```bash
cd license-cli/mobile
npm install
npm run tauri dev      # ventana de escritorio (el escaneo QR se oculta fuera de Android)
```

Otros comandos:

```bash
npm run build                              # solo frontend (dist/)
cd src-tauri && cargo test                 # tests de firma, cifrado, historial y validación
cd src-tauri && cargo build                # binario de escritorio
npm run tauri build                        # bundle de escritorio (opcional)
```

En escritorio el diálogo "Guardar .lic" es el diálogo nativo del sistema y
"Ajustes → Clave" permite probar todo el flujo (importar, bloquear, validar) sin
necesidad de Android. El botón de escaneo QR solo aparece cuando el WebView es
Android (`/Android/i.test(navigator.userAgent)`).

## Cómo obtener el APK (GitHub Actions)

No hace falta instalar Android SDK/NDK/JDK localmente: el APK se compila en
GitHub Actions con el workflow manual `.github/workflows/build-license-android.yml`.

1. Subir los cambios al repositorio (sin incluir `private_key.txt`, `public_key.txt`
   ni `*.lic`; ya están en `.gitignore`).
2. En GitHub: **Actions → "Build Android APK (VentaBox Licencias)" → Run workflow**.
   - `publicar_release` (por defecto `true`): además de subir el artefacto del
     workflow, crea un **release borrador** con tag `license-apk-v1.0.0`.
3. El workflow:
   - instala Java 17 y los targets Rust `aarch64-linux-android` + `armv7-linux-androideabi`;
   - usa el Android SDK/NDK del runner (instala `ndk;26.1.10909125` si faltara);
   - ejecuta `npm ci`, `npm run tauri android init` y
     `npm run tauri android build -- --apk --target aarch64 --target armv7`;
   - firma el/los APK generados con `zipalign` + `apksigner` usando los secrets
     `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEYSTORE_ALIAS`,
     `KEY_ALIAS_PASSWORD` si existen; si no, genera un keystore efímero de CI
     (válido para probar, pero cada build tendrá firma distinta y no permitirá
     actualizar sobre una instalación anterior);
   - sube el APK como artefacto del workflow y lo adjunta al release borrador.
     En la práctica Tauri genera un **APK universal** con ambas arquitecturas
     (`arm64-v8a` y `armeabi-v7a`), por eso el archivo es
     `VentaBoxLicencias-1.0.0-universal.apk`.
4. Descargar el APK desde el artefacto del workflow o desde el release borrador,
   copiarlo al teléfono e instalarlo permitiendo "instalar apps desconocidas".
   Para instalar por ADB: `adb install -r VentaBoxLicencias-1.0.0-arm64.apk`.

### Secrets opcionales para una firma estable

Para que las actualizaciones se instalen encima de la versión anterior sin
desinstalar, configurar en **Settings → Secrets and variables → Actions**:

| Secret | Contenido |
| --- | --- |
| `KEYSTORE_BASE64` | keystore `.jks` en base64 (`base64 -w0 mi.keystore`) |
| `KEYSTORE_PASSWORD` | contraseña del keystore |
| `KEYSTORE_ALIAS` | alias de la clave (por defecto `licencias`) |
| `KEY_ALIAS_PASSWORD` | contraseña de la clave |

## Primer uso en el teléfono

1. Instalar el APK.
2. Copiar `private_key.txt` (o su contenido) al teléfono.
3. Abrir **VentaBox Licencias → Ajustes**, pegar el contenido de
   `private_key.txt`, elegir un PIN (mínimo 4 caracteres) y confirmarlo.
4. Verificar en Ajustes que la clave pública derivada coincide con la de VentaBox
   (aviso verde).
5. En **Nueva**, cargar cliente y fingerprint (o escanear el QR de VentaBox
   Inventario), elegir duración, **Generar licencia** y **Guardar .lic**.
6. Enviar el `.lic` al equipo del cliente y cargarlo en **VentaBox Inventario →
   Configuración → Licencia**.

## Estructura

```
license-cli/mobile/
├── index.html
├── package.json / package-lock.json
├── vite.config.js
├── src/
│   ├── main.js          # UI (vanilla JS, 4 pestañas + bloqueo/desbloqueo)
│   ├── api.js           # puente con comandos Tauri y plugins
│   └── styles.css       # estilos mobile-first
└── src-tauri/
    ├── Cargo.toml / Cargo.lock
    ├── tauri.conf.json
    ├── build.rs
    ├── capabilities/default.json
    ├── icons/
    └── src/
        ├── main.rs      # entrypoint de escritorio
        ├── lib.rs       # registro de plugins y comandos
        ├── license.rs   # structs, firma Ed25519, validación y tests de vectores
        ├── keys.rs      # cifrado de la seed con PIN (Argon2id + XChaCha20-Poly1305)
        ├── history.rs   # historial local en historial.json
        └── commands.rs  # comandos #[tauri::command]
```

## Notas

- Versión de la app: **1.0.0** (`com.jrr.ventaboxlicencias`).
- `license-cli/mobile/` es independiente de `index.mjs`: no lo modifica ni lo
  reemplaza en la CLI.
- Si en el futuro cambia la clave pública de VentaBox, actualizar
  `VENTABOX_PUBLIC_KEY_B64` en `src-tauri/src/license.rs` (y la constante
  equivalente en VentaBox).
