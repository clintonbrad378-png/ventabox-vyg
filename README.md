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

## Estructura

```
src/                     Frontend React (Vite)
├── pages/               Pantallas (Ventas, Inventario, Almacenes, Configuración…)
│   └── configuracion/   Secciones de Configuración (cada una en su archivo)
├── components/          Componentes reutilizables + UI
├── context/             Contextos (Auth con modo gerente/dependiente)
└── hooks/               Hooks (useToast, etc.)

src-tauri/               Backend Rust (Tauri)
└── src/
    ├── database.rs      Conexión SQLite, with_transaction, migraciones y recuperación ante corrupción
    ├── license.rs       Licencias: firma Ed25519, fingerprint, anti-rollback de reloj
    ├── fingerprint.rs   Huella de hardware por SO
    ├── sync.rs          Sincronizador Supabase (scheduler + upsert/replace)
    ├── pdf.rs           Generación de facturas
    └── commands/        Comandos Tauri por dominio (sales, inventory, products…)

panel/                   Web estática de consulta remota (desplegar en Netlify/Vercel)
supabase/                SQL de tablas + Edge Function de consulta + guía de configuración
.github/workflows/       Build de Windows (NSIS) y macOS vía GitHub Actions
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
```

## Releases (Windows y macOS)

Los instaladores se generan en la nube con GitHub Actions (workflow manual):

1. Repositorio → **Actions** → **Build Windows** (o **Build macOS**) → **Run workflow**.
2. La versión se toma de `src-tauri/tauri.conf.json` (`version`), sin escribirla a mano.
3. Se crea un **draft release** con el instalador:
   - **Windows**: instalador NSIS (instalación por usuario, en español, WebView2 con bootstrapper silencioso).
   - **macOS**: `.dmg` para **Apple Silicon** y otro para **Intel** (se generan ambos en el mismo release).
4. Revisa el draft en **Releases**, publica cuando estés listo.

> Los instaladores van firmados por la WebView2 de Windows automáticamente; SmartScreen
> puede avisar en las primeras versiones porque el ejecutable no tiene firma de código.
> En macOS el `.dmg` no está firmado por Apple: al abrirlo la primera vez usa
> clic derecho → **Abrir** → **Abrir** para saltar Gatekeeper.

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