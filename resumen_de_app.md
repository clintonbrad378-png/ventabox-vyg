# VentaBox Inventario — Resumen de la Aplicación

**Versión:** 1.0.0  
**Plataforma:** Windows, macOS y Linux (Tauri v2)  
**Tipo:** Sistema POS (Punto de Venta) y Gestión de Inventario para pequeño comercio  
**Base de datos:** SQLite local (offline-first) con sincronización opcional a la nube  
**Frontend:** React 19 + Vite + Tailwind CSS v4  
**Backend:** Rust (Tauri v2)  
**Licencia del código:** Uso comercial bajo licencia firmada Ed25519

---

## 1. DESCRIPCIÓN GENERAL

VentaBox Inventario es una aplicación de escritorio que combina un **punto de venta (POS)** con una **gestión completa de inventario** en tres niveles: inventario general, inventario de tienda y almacenes. Fue diseñada para negocios que necesitan operar **sin conexión a internet** (todo vive en una base de datos SQLite local) y que quieren controlar, en un solo lugar, su stock, sus ventas, sus pérdidas (mermas) y el desempeño de su negocio día a día.

El programa está pensado para ser operado por dos perfiles: el **gerente**, que tiene acceso a todas las funciones (inventario, reportes, configuración, respaldos, etc.), y el **dependiente**, que solo puede usar el módulo de ventas. La puerta de entrada es una contraseña maestra cifrada con bcrypt, y el sistema distingue ambos modos automáticamente.

### 1.1 Flujo de trabajo típico

1. El negocio compra o produce mercancía y la registra como **entrante** (al inventario general o directamente a la tienda), con cantidad, precio costo y precio de venta opcional.
2. La mercancía se puede **transferir** entre el inventario general, la tienda y los almacenes, manteniendo el rastro de cada movimiento.
3. En el **punto de venta**, el dependiente busca productos, arma el carrito, cobra en efectivo, por transferencia (código QR) o pago mixto, entrega el cambio y (opcionalmente) **imprime el comprobante** en una impresora térmica de tickets.
4. Cada operación queda registrada en el **historial de movimientos** y las **ventas del día** se pueden revisar, reimprimir, exportar a PDF o limpiar por día/mes.
5. El **dashboard** muestra KPIs (ventas del día, ganancia, unidades vendidas, ticket promedio) y una lista de **productos con stock bajo** para reponer.
6. Las **mermas** (productos dañados o vencidos) se registran indicando destino y costo, descontándolas del stock correspondiente.
7. El gerente puede **cerrar el día**, **reiniciar las ventas del día**, generar **reportes por período** (día, semana, mes, año, con filtros por categoría, almacén y tipo de pago) y crear **respaldos** completos de la base de datos.
8. Si se desea, el sistema **sincroniza** todos los datos con una base Supabase en la nube, pudiendo operar desde una **panel web** y mantener copias remotas del historial.

### 1.2 Portfolio de módulos

| Módulo | Página | Descripción |
|---|---|---|
| Dashboard | `/` | KPIs del día (ventas, ganancia, unidades, ticket promedio), productos con stock bajo, actividad reciente, cerrar/reiniciar día |
| Inventario General | `/inventario-general` | CRUD de productos (nombre, categoría, precio costo, precio venta, stock mínimo, unidad de medida), busque- da con resaltado, descontinuar productos, crear y transferir |
| Entrantes | `/entrantes` | Registro de entradas de stock con precio costo y destino (tienda, almacén o general) |
| Inventario Tienda | `/inventario-tienda` | Stock disponible en tienda, ajustes de cantidad/precio/stock mínimo con historial, eliminación, descontinuar |
| Ventas (POS) | `/ventas` | Punto de venta rápido: búsqueda, carrito, cantidades decimales, efectivo/transferencia/mixto, QR de pago, cambio, impresión de factura térmica |
| Movimientos | `/movimientos` | Historial completo de operaciones (creaciones, ediciones, entradas, transferencias, mermas, ajustes, ventas) con limpieza |
| Historial Ventas | `/historial` | Ventas por día, detalle por venta, reimpresión, exportación PDF, limpieza por día o mes (local y nube) |
| Reportes | `/reportes` | Ventas por período con desglose por tipo de pago, categoría y almacén; exportable a PDF |
| Menú Venta | `/menu-venta` | Formulario de venta imprimible/papel para registrar ventas manuales |
| Almacenes | `/almacenes` | CRUD de almacenes, inventario por almacén, transferencias almacén→tienda |
| Merma | `/merma` | Registro de mermas con destino, precio costo y paginación |
| Configuración | `/configuracion` | Contraseña, modo de acceso, nombre del negocio, ancho de papel, atajos, respaldos, sincronización, tarjeta QR, importación, idioma |

---

## 2. ARQUITECTURA TÉCNICA

### 2.1 Stack

- **Frontend:** React 19 con Vite 7, Tailwind CSS v4 (tema oscuro personalizado, fuentes Inter y JetBrains Mono), componentes UI propios (Button, Modal, Table, Inputs, Badge, KpiCard, ConfirmDialog, SectionCard), enrutamiento con React Router, notificaciones toast, atajos de teclado globales (F5, F11, Ctrl+F).
- **Backend:** Rust con Tauri v2. Los `commands` de Tauri son el puente IPC entre la UI y la lógica de negocio (más de 70 comandos registrados).
- **Base de datos:** SQLite (rusqlite) con migraciones versionadas, transacciones (`with_transaction`) y WAL. Los datos se redondean a 2 decimales tanto al guardar (función `r2` en Rust) como al mostrar (`a2`/`fmt2` en JS).
- **Licencia:** Firmas Ed25519 para activar la app; huella digital de la máquina (fingerprint por seriales de hardware y machine-id) con anti-rollback del reloj. Incluye un CLI de Node (`license-cli/`) para generar pares de llaves y firmar licencias.
- **Nube (opcional):** Sincronización con Supabase vía PostgREST (replicación de productos, ventas, movimientos, mermas, cierres de día) con intervalo configurable e indicador de último sync.
- **Exportación:** PDF nativo con `printpdf` para ventas, resúmenes diarios y reportes; importación CSV/Excel/ODS con mapeo de columnas flexible.
- **Distribución:** CI en GitHub Actions (tauri-action v2) con instalador NSIS moderno para Windows, bundles para macOS (ambas arquitecturas) y Linux; versionado automático.

### 2.2 Esquema de datos principal

| Tabla | Propósito |
|---|---|
| `products` | Catálogo de productos (nombre, descripción, categoría, precio unitario, cantidad general, unidad de medida, stock mínimo, activo) |
| `store_inventory` | Stock por producto en la tienda (cantidad, stock mínimo, precio de venta, origen almacén) |
| `warehouses` / `warehouse_inventory` | Almacenes y su inventario |
| `movements` | Bitácora de operaciones (tipo, descripción, cantidad, referencia) |
| `sales` / `sale_items` | Ventas con modo de pago (efectivo/transferencia/mixto) y sus líneas (cantidad, precio, subtotal, costo, ganancia) |
| `waste` | Mermas (cantidad, precio costo, destino, tipo de origen) |
| `day_closures` | Cierres de día |
| `app_config` | Configuración clave/valor (contraseña, nombre de negocio, ancho de papel, URL de sync, límite de transferencia, etc.) |

### 2.3 Seguridad

- **Licencia obligatoria:** cada comando del backend valida la licencia firmada antes de ejecutarse; verificación periódica cada hora con anti-rollback de fecha.
- **Autenticación:** contraseña maestra almacenada como hash bcrypt (migración automática de hashes SHA-256 legacy).
- **Roles:** gerente (acceso total) y dependiente (solo módulo de ventas); las secciones de configuración se bloquean para dependientes.
- **Permisos Tauri v2:** capabilities restringidas en `capabilities/default.json`.

---

## 3. FUNCIONALIDADES POR ORDEN DE IMPLEMENTACIÓN

Las funcionalidades están listadas en el orden en que se implementaron en el código, según el historial del repositorio (fecha y commit).

### 1. Base del proyecto, CRUD de productos, ventas y movimientos — 21-jul-2026 (d16a771)
- Estructura inicial de la app: frontend React + backend Rust/Tauri v2 y base SQLite con tablas de productos, inventario de tienda, movimientos, ventas y líneas de venta.
- CRUD de productos (crear, editar, eliminar), registro de ventas y bitácora de movimientos.
- Soporte de CI multiplataforma (tauri-action).

### 2. Stock mínimo e indicadores de stock bajo — 21-jul-2026 (93449ec)
- Campo `stock_minimo` por producto y alertas de stock bajo.

### 3. Dashboard con KPIs y lista de productos bajos — 21-jul-2026 (ba9f8bc)
- Formato de KPIs para conteos de stock y lista de productos con stock bajo en el panel principal.

### 4. Nueve mejoras: Merma, Factura, Dependiente fijo, Búsqueda, Producto en Tienda, F11, Historial, Atajos y Enter — 23-jul-2026 (0f9c06e)
- **Sección Merma**: sacar productos del inventario general o de tienda especificando el destino; solo se contabiliza el precio costo.
- **Botón "Cobrar e Imprimir Factura"**: modal con el comprobante de la venta e impresión (configuración para impresora).
- **Dependiente fijo**: fijar el nombre del dependiente para no escribirlo en cada venta.
- **Búsqueda visible**: los campos de búsqueda muestran lo que se escribe (Ventas, Inventario Tienda e Inventario Almacén).
- **Crear producto desde Inventario Tienda** con el formulario completo (precio costo, precio venta, categoría).
- **F11 a pantalla completa** en Windows.
- **Historial de Ventas**: imprimir cada venta individual y por día, o exportarlas a PDF.
- **Atajos de teclado** en toda la app.
- **Tecla Enter configurable**: asignar Enter a "Cobrar" o "Cobrar e Imprimir Factura" desde Configuración.

### 5. Tabla de mermas robusta — 23-jul-2026 (b9e9f0c)
- Creación explícita de la tabla `waste` con verificación de `sqlite_master` en las migraciones.

### 6. Entradas a tienda, tabla clickeable, filtro de mermas, QR de licencia y normalización — 29-jul-2026 (6059b18)
- **Entrar a tienda**: entradas de stock directas al inventario de tienda.
- Tabla clickeable para seleccionar productos.
- Filtro por destino en la sección de mermas.
- **QR de licencia**: mostrar identificador de equipo como código QR para activar desde el celular.
- Mejora del modal de transferencia (con scroll).
- Normalización de nombres de productos (primera letra en mayúscula) y búsqueda sin distinción de mayúsculas (COLLATE NOCASE).

### 7. Importación de productos desde CSV/Excel — 29-jul-2026 (4a04cbd)
- Importar catálogo desde archivos CSV o Excel con mapeo de columnas y reporte de errores por fila.

### 8. Pago mixto con transferencia, imagen QR y estadísticas de pagos — 30-jul-2026 (02b758a)
- **Pago mixto**: combinar efectivo y transferencia en una misma venta, con imagen QR de la tarjeta de pago.
- Estadísticas de métodos de pago en los reportes.

### 9. Soporte ODS, cantidad obligatoria e import, descontinuar por destino, precio costo en transferencia — 30-jul-2026 (838cec1)
- Importación también desde hojas de cálculo ODS.
- Cantidad obligatoria al importar.
- Descontinuar productos por destino (tienda/almacén).
- El precio costo se muestra y transfiere junto al producto.

### 10. Robustez de BD, fix de carrera en entrantes, permisos — 1-ago-2026 (d8edc65)
- Endurecimiento de la base de datos, corrección de condición de carrera en el registro de entrantes, fullscreen y ajustes de permisos de Tauri.

### 11. Enforcement de licencia en Rust, anti-rollback y fingerprint — 1-ago-2026 (dc8c212)
- Validación de licencia **en cada comando del backend** (no solo en la UI).
- Detección de retroceso del reloj del sistema y huella digital de máquina endurecida.

### 12. Sincronización con Supabase, panel web y CLI de licencia — 9-ago-2026 (042f03b)
- **Sincronización en la nube** con Supabase (vía PostgREST) de productos, ventas, movimientos, mermas y cierres de día, con intervalo configurable.
- Panel web de consulta de datos.
- CLI para generar y firmar licencias (Ed25519).

### 13. Reajustes de inventario, migraciones post-respaldo y sync seguro — 9-ago-2026 (18ab257)
- Reajustes seguros de inventario (tienda), migraciones aplicadas después de restaurar un respaldo y sincronización robusta; validaciones y mejoras de UX.

### 14. Cantidades decimales y validaciones de import — 9-ago-2026 (d22c8a5)
- **Cantidades decimales** en productos y ventas (más precisas que solo enteros).
- Validaciones de NaN y coma decimal en la importación.

### 15. Versión 1.0.0 y correcciones de fondo — 9-ago-2026 (8c2649d, e4a45e6)
- Versionado 1.0.0 con CI de Tauri v2 e instalador NSIS moderno.
- Correcciones: consulta del inventario general sin joins muertos, `cerrar_dia` transaccional, reinicio de ventas que restaura stock aunque no exista fila en tienda, `load_config` con un solo lock.

### 16. Renombre a ventaboxinventory y Configuración dividida en secciones — 9-ago-2026 (6fd6333)
- Renombre del proyecto y **división de la página de Configuración** en secciones independientes (Contraseña, Negocio, Atajos, Respaldo, Sync, Modo de acceso, Tarjeta, Importación).

### 17. Migración de bases legacy (WAL/SHM) y tests — 9-ago-2026 (c46c899)
- Migración automática de bases de datos de versiones anteriores, incluidos los archivos WAL/SHM del directorio legacy, con tests.

### 18. Limpieza de historial por día o mes — 9-ago-2026 (1e6b52c, d387bbf, eb1a01e)
- **Borrar historial de ventas** por día o mes (rango [desde, hasta), tanto local como en la nube).
- Paginación de los envíos a PostgREST (límite de 1000 filas), fecha local por defecto en la limpieza y conteo exacto de filas borradas en la nube (Content-Range count=exact).

### 19. Internacionalización completa (es/en/pt) — 9-ago-2026 (47b878d)
- **Traducción de toda la interfaz y de los mensajes del backend** a español, inglés y portugués, con selector de idioma persistente.

### 20. Soporte macOS completo — 10-ago-2026 (93979f6)
- Bundles para ambas arquitecturas de macOS y atajo de pantalla completa en Mac.

### 21. Modo dependiente desde la puerta de contraseña — 10-ago-2026 (d3872d0, 50f8e2f)
- **Entrar como dependiente** directamente desde la pantalla de bloqueo, sin crasheos por hooks condicionales.

### 22. Dieciocho mejoras de producto — 10-ago-2026 (4ef56bc)
- Validación del pago mixto (confirmar el pago recibido antes de cobrar).
- Ajuste de stock en tienda **con registro en el historial** (movimiento `stock_adjust`).
- PIN de gerente solo con hash bcrypt (se elimina el hash SHA-256).
- **Crear + transferir atómico**: crear un producto y transferirlo a tienda en una sola transacción.
- **Paginación de mermas**.
- **Cambio en efectivo**: el POS calcula y muestra el cambio de la venta.
- **Confirmación del pago mixto** antes de cobrar.
- **Indicador de sincronización** (estado y último sync en Configuración).
- **Nombre del negocio** configurable, que aparece en facturas y comprobantes.
- Descontinuar productos sin stock y protección de descontinuados con stock en tienda.
- Error Boundary robusto y otras mejoras de seguridad/UX.

### 23. Re-transferencia actualizada, nombre del negocio en historial y protección de stock — 10-ago-2026 (87d6ad3)
- Al re-transferir a la tienda se actualizan el precio de venta y el stock mínimo.
- Nombre del negocio en el historial de ventas.
- Protección para no descontinuar productos con stock en tienda y toggle de activo solo con stock.
- Migración de la tabla `waste` antes del health check.

### 24. Redondeo uniforme a 2 decimales — 10-ago-2026 (6d5fa74)
- **Todas las cantidades, precios y costos se redondean a 2 decimales** al guardar y al mostrar (entrantes, inventario, ajustes, mermas, ventas, transferencias, importación y tickets), evitando números con más de 2 decimales en la base de datos.

### 25. Factura en negro con configuración de impresora térmica — 10-ago-2026 (en curso, sin commit)
- **Comprobante de venta todo en negro** (texto y bordes) listo para impresora térmica de tickets.
- Configuración de página para papel continuo de **80mm** (o **58mm**) sin márgenes.
- **Ancho de papel configurable desde Configuración** (Imprenta de Tickets → 58mm/80mm), aplicado al arrancar y al guardar.
- El ticket se imprime **en la primera hoja** (sin hoja en blanco previa).
- Nombre del negocio visible en el comprobante impreso.

### 26. Repaso y correcciones de redondeo — 10-ago-2026 (en curso, sin commit)
- Redondeo antes de validar en crear/editar producto (caso borde de valores como 0.004).
- Redondeo de las cantidades importadas por CSV/Excel/ODS.
- Carrito del POS redondeado a 2 decimales para que el total mostrado coincida exactamente con lo que se cobra y lo que dice el ticket.
- Alineación del redondeo Rust (`r2`) con el de JavaScript (`a2`) en los bordes tipo `1.005`.

---

## 4. COMANDOS DEL BACKEND (40+)

Productos: `crear_producto`, `editar_producto`, `eliminar_producto`, `listar_productos`, `listar_categorias`, `descontinuar_sin_stock`.  
Inventario: `listar_inventario_general_disponible`, `listar_inventario_tienda`, `entrar_producto`, `entrar_a_tienda`, `transferir_a_tienda`, `crear_producto_y_transferir_a_tienda`, `ajustar_stock_tienda`, `eliminar_de_tienda`, `descontinuar_sin_stock_tienda`.  
Almacenes: `crear_almacen`, `eliminar_almacen`, `listar_almacenes`, `listar_inventario_almacen`, `listar_productos_para_almacen`, `crear_producto_en_almacen`, `eliminar_producto_de_almacen`, `entrar_a_almacen`, `transferir_desde_almacen`, `descontinuar_sin_stock_almacen`.  
Ventas y reportes: `crear_venta`, `obtener_dashboard`, `cerrar_dia`, `resetear_ventas_dia`, `obtener_reporte`, `listar_ventas_hoy`, `listar_ventas_del_dia`, `listar_resumen_dias`, `limpiar_historial_ventas`, `exportar_pdf`.  
Mermas y movimientos: `registrar_merma`, `listar_mermas`, `listar_movimientos`, `limpiar_movimientos`.  
Importación: `importar_productos`.  
Sync: `sync_now`, `sync_status`, `sync_configure`, `sync_set_enabled`, `sync_set_interval`, `sync_limpiar_historial`, `get_panel_url`, `set_panel_url`, `remote_set_pin`.  
Configuración: contraseña (`get/set_password`, `verify_password`, `has_password`, `get/set_password_enabled`), atajos (`get/set_enter_key_action`), tarjeta QR (`get/set_tarjeta_codigo`, `save/get/delete_qr_image`), límite de transferencia (`get/set_transferencia_limite`), negocio (`get/set_business_name`), impresión (`get/set_print_width`).  
Licencia y respaldos: `activar_licencia`, `obtener_estado_licencia`, `obtener_fingerprint`, `crear_respaldo`, `restaurar_respaldo`.

---

## 5. OBSERVACIONES FINALES

- El archivo `Changes.md` del repositorio es el **roadmap** de funcionalidades solicitadas; `Resumen.md` documenta la estructura del proyecto en detalle.
- La aplicación funciona **100 % offline**; la sincronización con Supabase y el panel web son opcionales y configurables.
- La impresión de comprobantes está pensada para **impresoras térmicas de tickets** (80mm estándar o 58mm portátil), configurable en Configuración → Impresión de Tickets.