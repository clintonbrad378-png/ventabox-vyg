# VentaBox Gerente

Mini app del gerente para **Android**: el compañero móvil de VentaBox. Vende desde
el teléfono (POS con carrito), gestiona los fiados y sus abonos, consulta el
inventario de la tienda en modo lectura y la caja del día como espejo de la de
la computadora (turno, movimientos, arqueo/cierre, historial y existencias),
pensada para una pantalla de teléfono y con la misma base de datos SQLite que la
app de escritorio cuando corre en el mismo equipo.

No es una segunda app de escritorio: es un shell Tauri pequeño (ventana de
420×860 por defecto) con la interfaz mobile-first, una sola pantalla sin router y
barra inferior de pestañas. Al arrancar comprueba la licencia del dispositivo: sin
una licencia válida muestra la pantalla de activación (archivo `.lic` o demo de
7 días) y no deja entrar a las pestañas.

## Stack

- **React 19** + **Vite 7** (puerto de desarrollo 1421).
- **Tailwind CSS 4** vía `@tailwindcss/vite`, con el mismo tema oscuro de la app
  grande (`src/index.css` del raíz).
- **Tauri 2** como shell nativo (`src-tauri/`), Rust + SQLite (`rusqlite`).
- **lucide-react** para iconografía y **@fontsource** (Inter y JetBrains Mono,
  solo subsets latinos) para tipografía local, sin CDN.
- i18n propio en `src/i18n/` (`t()` con fallback al español; `en` y `pt`
  traducidos en `translations.js`).

## Estructura

```
gerente-mobile/
├── index.html               Shell HTML + polyfills mínimos para WebView antiguos
├── vite.config.js           Vite + React + Tailwind (target es2015, puerto 1421)
├── src/
│   ├── App.jsx              Shell: header, pestañas y barra inferior
│   ├── main.jsx             Providers (i18n, toasts), tema y ErrorBoundary
│   ├── components/
│   │   ├── ErrorBoundary.jsx
│   │   └── ui/              Button, Inputs, Badge, Modal, KpiCard, Table…
│   ├── hooks/               useToast (avisos), useFotosProductos (fotos locales),
│   │                        useLanWifi (cliente WiFi: destino, envío y catálogo),
│   │                        useEspejoOps (espejo del estado de la PC + cola) y
│   │                        useLicencia (estado y activación de la licencia)
│   ├── i18n/                t()/tr() y diccionarios es (implícito), en, pt
│   ├── pages/
│   │   ├── Ventas.jsx       POS móvil: catálogo, carrito y cobro
│   │   ├── Credito.jsx      Fiados, abonos y clientes
│   │   ├── Inventario.jsx   Tienda en solo lectura
│   │   ├── MiCaja.jsx       Turno de la PC (espejo), movimientos en cola,
│   │   │                    arqueo, historial y existencias
│   │   ├── Ajustes.jsx      WiFi, estado/operaciones, licencia y fotos locales
│   │   ├── ActivacionLicencia.jsx  Gate de licencia: huella, archivo .lic y demo
│   │   └── components/      Subcomponentes por pantalla (ConteoDenominaciones,
│   │                        MetodoPagoElectronico, ComprobanteModal, Wifi*,
│   │                        SyncOpsCard, LicenciaCard, LicenciaHuella)
│   └── utils/               numbers, date, pagos, ops, theme, errorLog
└── src-tauri/               Backend Rust/Tauri y base de datos
```

## Cómo correr

```bash
# Frontend (desde gerente-mobile/)
npm install
npm run dev        # http://localhost:1421

# Shell nativo (requiere Rust y las dependencias de Tauri)
npm run tauri dev
npm run tauri android dev   # en un dispositivo/emulador Android

# Backend: pruebas de Rust
cd src-tauri && cargo test
```

Build de producción del frontend:

```bash
npm run build      # genera dist/
```

## Pantallas

- **Ventas**: POS móvil con `listar_inventario_tienda`, `listar_categorias`,
  `listar_clientes`, `get_business_name`, `get_transferencia_limite`,
  `obtener_config_pagos` y `obtener_config_moneda`. Búsqueda, chips de categoría,
  grilla táctil con stock > 0, carrito con cantidades validadas contra stock y
  cobro en efectivo (recibido/cambio), transferencia (método, referencia,
  equivalente, comisión y reparto del límite entre transferencia y efectivo)
  o fiado (cliente y límite de crédito). El límite de transferencia
  (`get_transferencia_limite`) se aplica igual que en la app grande: en la
  moneda base la transferencia cubre hasta el límite y el resto se cobra en
  efectivo; MLC y Zelle van completos en su moneda, sin límite en MN. Tras
  cobrar muestra el comprobante en pantalla; la impresión llega en la Fase 4.
  Cada producto de la grilla muestra su foto local si existe (solo lectura).
- **Crédito**: `listar_ventas_credito` y `listar_clientes`. Tarjetas de fiados
  pendientes con detalle de ítems y abonos, cobro total o parcial con
  `cobrar_venta_credito` (efectivo o transferencia) y gestión de clientes
  (`crear_cliente`, `editar_cliente`, `eliminar_cliente`). Cada abono local se
  encola con `encolar_op("abono", …)` (folio local) y cada cliente nuevo con
  `encolar_op("cliente", …)`. La sección colapsable «Fiados de la PC» muestra los
  créditos del espejo (`creditos` de `estado_espejo`) y sus abonos se encolan con
  el `sale_id` de la computadora; al enviar se refresca el espejo.
- **Inventario**: `listar_inventario_tienda` + `listar_categorias`. Búsqueda por
  nombre, filtro por categoría (chips), resumen de productos y valor a precio de
  venta, tarjetas con stock/unidad, precio de venta, costo, stock mínimo y badge
  de stock bajo. Cada tarjeta muestra la foto local del producto (o un
  placeholder) con botones para asignar, cambiar o quitar la foto; guardar una
  foto solo bloquea su indicador, no la lista. Estados de carga, vacío y error.
- **Mi Caja**: la caja que manda es la de la PC; el teléfono es su espejo.
  «Turno en la PC» (`estado_espejo` → `caja.sesion`) muestra usuario, apertura,
  fondo, ventas en efectivo, abonos, ingresos, retiros, gastos, efectivo esperado
  y la tabla de movimientos, con refresco por `lan_sincronizar_estado`. Los
  movimientos de caja se encolan (`encolar_op("caja_movimiento", …)`), la
  apertura/cierre del turno se opera en vivo contra la PC (`lan_operar_caja`) y
  el cierre usa el arqueo por denominaciones con confirmación. El historial de
  cierres sale de `caja.sesiones` y «Ventas del día» de `ventas_hoy`; se
  conservan «Dinero de hoy» (`resumen_caja`) y «Existencias del día»
  (`existencias_dia`). La tarjeta «Ventas por WiFi» (cliente del servidor de la
  computadora) muestra la conexión, el destino guardado, la cola de ventas con
  envío manual, la sincronización del catálogo y el envío automático.
- **Ajustes**: sección WiFi completa (estado, destino guardado, entrada manual de
  IP/puerto/PIN validada, lista de computadoras descubiertas, cola pendiente,
  envío, sincronización de catálogo y envío automático con intervalo), la tarjeta
  «Estado de la PC y operaciones» (`SyncOpsCard`: última actualización por
  sección del espejo, cola de operaciones con tipo/fecha/estado/error y botones
  para descartar, actualizar el estado y enviar operaciones), la tarjeta
  «Licencia» (`obtener_estado_licencia` + `obtener_fingerprint`: estado, cliente,
  vencimiento, días restantes y huella copiable, con botón para cargar o renovar
  el archivo `.lic` vía `activar_licencia`) y gestión de las fotos de producto:
  resumen de cantidad y espacio usado (`resumen_fotos`, en KB/MB) y borrado total
  con confirmación (recorre `listar_fotos_productos` y llama
  `eliminar_foto_producto` por cada foto).
- La **sincronización WiFi** usa solo el lado cliente: `lan_descubrir_servidor`,
  `lan_guardar_servidor`, `lan_obtener_servidor`, `lan_probar_conexion`,
  `lan_enviar_ventas`, `lan_ventas_pendientes`, `lan_sincronizar_catalogo`,
  `lan_obtener_auto` y `lan_guardar_auto`. El teléfono no inicia servidor ni
  recibe ventas: eso lo hace la app de escritorio
  (Configuración → «Ventas por WiFi (turno móvil)»).

## Estado de la PC y cola de operaciones

La caja del teléfono es **espejo** de la de la computadora: el turno, los
movimientos, los fiados y las ventas del día se leen de `espejo_estado`, que se
llena con `POST /api/estado` al llamar `lan_sincronizar_estado`.

- `estado_espejo` devuelve `[{ clave, json, actualizado }]` con `config`, `caja`,
  `creditos` y `ventas_hoy`. `caja` es `{ sesion, sesiones }` y `creditos` es el
  arreglo de fiados pendientes de la PC.
- `encolar_op({ tipo, datos })` guarda en `sync_ops` una operación para la
  computadora (`abono`, `caja_movimiento`, `cliente`, `caja_apertura`,
  `caja_cierre`); `datos` es el JSON exacto del payload de `/api/ops`.
- `listar_ops_pendientes` y `descartar_op({ id })` gestionan la cola, y
  `lan_enviar_ops({ destino })` la manda a la PC. Antes se envían las ventas
  pendientes (`lan_enviar_ventas`) para que la computadora conozca los folios que
  referencian los abonos.
- `lan_operar_caja({ destino, tipo, datos })` aplica en vivo una apertura o un
  cierre de caja en la PC (no pasa por la cola).

## Divergencias con la app grande

- **Select del kit UI** (`src/components/ui/Inputs.jsx`): la flecha se dibuja
  con un chevron de lucide posicionado en absoluto dentro de un wrapper
  `relative`, en lugar de la imagen SVG embebida en una clase arbitraria de
  Tailwind como en la copia del kit de la app grande. Aquella clase no se
  compila (lleva espacios) y el `<select>` quedaba sin flecha; esta es la
  única divergencia deliberada del kit.

## Fases

| Fase | Estado |
| --- | --- |
| 0 · Shell mínimo (pestañas, tema, toasts, i18n, ErrorBoundary) | Hecha |
| 1A · Inventario y Mi Caja (lectura, turno y arqueo) | Hecha |
| 1B · Ventas (POS), Crédito y clientes | Hecha |
| 1B · Fotos locales de producto (miniatura, asignar/cambiar y borrar) | Hecha |
| 2 · Sincronización WiFi con la app grande | Hecha (UI cliente en el teléfono; el servidor vive en la app de escritorio) |
| 3 · Ajustes, licencia y nombre del negocio | Hecha (licencia: activación por `.lic`, estado y renovación) |
| 3 · Estado de la PC (espejo), operaciones y caja remota | Hecha (UI) |
| 4 · Impresión Bluetooth y detalle de producto | Pendiente |

## Licencia

Cada dispositivo tiene su **propia licencia Ed25519**: el archivo de licencia está
firmado para el fingerprint de hardware de ese equipo y se valida localmente con
la llave pública incluida en la app. La llave privada nunca sale del equipo del
desarrollador. Sin licencia válida la app no abre: se muestra la pantalla de
activación con la huella del equipo, selección del archivo `.lic` (en Android el
selector devuelve un URI `content://` que se pasa tal cual al backend) y demo de
7 días si está disponible. Desde Ajustes → Licencia se consulta el estado y se
renueva el archivo. Las licencias se emiten con **VentaBox Licencias**.

## Paridad de esquema y datos

- La base SQLite de esta mini app comparte esquema con la app grande. Antes de
  tocar tablas o columnas, verifica la paridad con
  `scripts/verificar-paridad.sh` desde la raíz del repositorio.
- **Fotos de producto**: se guardan como archivos locales en el dispositivo
  (`app_data_dir/fotos_productos`, gestionadas desde Inventario y Ajustes) y en
  la base solo queda su referencia en la tabla local `product_fotos`. Nunca se
  envían por WiFi; la sincronización mueve datos de ventas e inventario, no
  imágenes.
