# VentaBox · Sistema de Ventas e Inventario

Aplicación de escritorio para control de inventario, ventas en tienda y almacenes.
Stack: **Tauri v2 + React + SQLite** (backend en Rust, frontend en Vite), con
sincronización opcional a **Supabase** para consulta remota desde el celular.

## Características

- **Ventas** con carrito, pago mixto (efectivo + transferencia), factura PDF y cierre de día.
- **Inventario general y de tienda** con precios de venta, stock mínimo y alertas de bajo stock.
- **Almacenes** con transferencias de stock entre almacén ↔ tienda.
- **Historial** de ventas, movimientos, mermas y resúmenes diarios (con rollback de stock al resetear).
- **Control de acceso**: contraseña de gerente/dependiente, atajos de teclado configurables.
- **Licencias**: activación por archivo firmado (Ed25519) ligado al fingerprint del hardware.
- **Supabase (opcional)**: la app sube datos a la nube y un panel web estático (solo lectura) permite consultarlos con PIN desde el celular.
- **Ventas por WiFi (red local)**: en **Mi Caja** hay un acceso directo con el estado de conexión, el botón **Enviar ahora**, el **envío automático** (al detectar la conexión con la computadora o cada periodo configurable de 1–60 min) y la lista de **dispositivos detectados**. El teléfono puede encontrar el servidor solo con «Buscar PC» (descubrimiento por UDP), sin escribir IP/PIN a mano; cuando un dispositivo se conecta al servidor, la app lo notifica en vivo.
- **Puntos de venta WiFi por negocio (Mi Cadena)**: cada teléfono que envía ventas por WiFi se lista en **Mis Negocios → Puntos de venta por WiFi** con su estado en línea y ahí puede asignársele un negocio de la cadena; sus ventas se registran entonces en la caja e inventario de ese negocio (idempotentes, sin crédito en los puntos), el teléfono recibe el catálogo de SU negocio al sincronizar y la tienda principal sigue recibiendo las ventas de los teléfonos sin asignar.

## Estructura

```
src/                     Frontend React (Vite)
├── pages/               Pantallas (Ventas, Inventario, Almacenes, Configuración…)
│   ├── components/      Tarjetas reutilizables por pantalla (WiFi en MiCaja, gráficas…)
│   └── configuracion/   Secciones de Configuración (cada una en su archivo)
├── components/          Componentes reutilizables + UI
├── context/             Contextos (Auth con modo gerente/dependiente)
└── hooks/               Hooks (useToast, useLanWifi, useResponsive…)

src-tauri/               Backend Rust (Tauri)
└── src/
    ├── database.rs      Conexión SQLite, with_transaction, migraciones y recuperación ante corrupción
    ├── license.rs       Licencias: firma Ed25519, fingerprint, anti-rollback de reloj
    ├── fingerprint.rs   Huella de hardware por SO
    ├── sync.rs          Sincronizador Supabase (scheduler + upsert/replace)
    ├── pdf.rs           Generación de facturas
    └── commands/        Comandos Tauri por dominio (sales, inventory, products…)
        └── lan.rs        Ventas por WiFi: servidor HTTP + descubrimiento UDP + envío automático

panel/                   Web estática de consulta remota (desplegar en Netlify/Vercel)
supabase/                SQL de tablas + Edge Function de consulta + guía de configuración
.github/workflows/       Build de Windows (NSIS), macOS y Android APK vía GitHub Actions
```

## Requisitos

- Node.js 20+ y npm
- Rust (stable) con `tauri-cli` v2
- Linux: `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf`
- macOS: Xcode Command Line Tools (`xcode-select --install`) y `icon.icns` en `src-tauri/icons/`

## Desarrollo

```bash
npm install
npm run tauri dev      # entorno de desarrollo (hot reload)
```

## Compilar localmente

```bash
npm run tauri build    # binario + instalador de tu plataforma
npm run tauri build -- --target universal-apple-darwin   # macOS: un solo .app/.dmg para Apple Silicon + Intel
```

## Releases (Windows y macOS)

Los instaladores se generan en la nube con GitHub Actions (workflow manual):

1. Repositorio → **Actions** → **Build Windows** (o **Build macOS**) → **Run workflow**.
2. La versión se toma de `src-tauri/tauri.conf.json` (`version`), sin escribirla a mano.
3. Se crea un **draft release** con el instalador:
   - **Windows**: instalador NSIS (instalación por usuario, en español, WebView2 con bootstrapper silencioso).
   - **macOS**: tres instaladores en el mismo release — un `.dmg` para **Apple Silicon**, otro para **Intel** y un `.dmg` **universal** (una sola app valida en ambas arquitecturas).
4. Revisa el draft en **Releases**, publica cuando estés listo.

> Los instaladores van firmados por la WebView2 de Windows automáticamente; SmartScreen
> puede avisar en las primeras versiones porque el ejecutable no tiene firma de código.
> En macOS la firma de Apple es **opcional**: si defines los secrets `APPLE_CERTIFICATE`
> (certificado `.p12` codificado en base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_ID`,
> `APPLE_PASSWORD` y `APPLE_TEAM_ID` en GitHub, el workflow firma y notariza el `.app`/`.dmg`
> y Gatekeeper lo abre sin avisos. Sin esos secrets los builds salen sin firma: al abrirlo
> la primera vez usa clic derecho → **Abrir** → **Abrir** para saltar Gatekeeper.

## Releases (Android APK)

Genera el APK con el workflow manual **Actions → Build Android APK → Run workflow**:

1. Compila con Tauri para **arm64 (aarch64) + armv7** y produce un APK **universal** con ambas arquitecturas.
2. Firma los APK con `apksigner` usando:
   - Si definiste los secrets `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEYSTORE_ALIAS` y `KEY_ALIAS_PASSWORD` (keystore `.jks`/`.keystore` codificado en base64), se firma con ese.
   - Si no, se genera un **keystore efímero de CI** (ideal para pruebas; cada build firma con una llave distinta, así que una actualización sobre la versión anterior puede exigir desinstalar primero).
3. Sube los APK como **artefacto del workflow** (`ventabox-android-apk-v<versión>`) y, con el input `publicar_release=true`, los adjunta a un **draft release** `apk-v<versión>`.

En el device Android: Settings → permitir instalar apps desconocidas → abrir el APK.

## Responsive móvil y tablet

- La ventana y el layout se ajustan desde **360 px en adelante** (móvil, tablet, ventanas encajadas en escritorio): `src-tauri/tauri.conf.json` ahora usa `minWidth/minHeight` bajos.
- En pantallas **< 1024 px** el menú lateral es un **drawer** con fondo oscuro (botón hamburguesa arriba a la izquierda); en escritorio sigue siendo columna fija. Ver `src/components/Sidebar.jsx` y `src/App.jsx`.
- `src/hooks/useResponsive.js` expone `useDevice()` (`esMovil`, `esTablet`, `esPantallaPequena`) si alguna pantalla necesita lógica distinta por dispositivo.
- Inputs/selects a **16 px** en móvil/tablet para evitar el zoom automático del teclado táctil, y `h-screen` respeta `100dvh` para que el teclado no tape contenido.

## Backups

En **Configuración → Respaldo de Base de Datos** puedes exportar un respaldo
(`VACUUM INTO`) o restaurar uno. La base se protege sola: ante corrupción hace
`PRAGMA quick_check`, respalda el archivo dañado como `.corrupt.bak` y la recrea
con las migraciones.

## Base de datos

Almacenada como `ventaboxinventory.db` en el directorio de datos de la app
(definido por el `identifier` de `tauri.conf.json`). Si existía el archivo con
el nombre anterior (`ventaboxinventary.db`), se copia automáticamente al primer
arranque para no perder datos.

## Acceso online (Supabase)

Ver [supabase/README.md](supabase/README.md) para crear el proyecto, tablas y edge function.
El panel web de consulta se documenta en [panel/README.md](panel/README.md).