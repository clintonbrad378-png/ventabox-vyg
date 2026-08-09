# VentaBox Inventario — Resumen Completo de la Aplicación

**Versión:** 1.0.0  
**Plataforma:** Windows, macOS, Linux (Tauri v2)  
**Tipo:** Sistema POS (Punto de Venta) y Gestión de Inventario  
**Base de datos:** SQLite local (offline)  
**Frontend:** React 19 + Vite + Tailwind CSS v4  
**Backend:** Rust (Tauri v2)

---

## 1. ESTRUCTURA DEL PROYECTO

```
VentaBox-test-main/
├── index.html                     # Entrada HTML de Vite
├── package.json                   # Manifiesto npm
├── vite.config.js                 # Configuración de Vite
├── Changes.md                     # Roadmap de funcionalidades
├── README.md
├── public/                        # Iconos de la app
│   ├── icon.icns                  # Ícono para macOS
│   └── icon.ico                   # Ícono para Windows
├── license-cli/                   # Herramienta CLI para generar licencias
│   └── index.mjs                  # Script Node.js para generar pares de llaves Ed25519 y firmar licencias
├── src/                           # Código fuente del frontend (React)
│   ├── main.jsx                   # Punto de entrada de React
│   ├── index.css                  # Tailwind v4 + tema oscuro personalizado
│   ├── App.jsx                    # Componente raíz: verificación de licencia, autenticación, enrutamiento
│   ├── context/
│   │   └── AuthContext.jsx        # Estado de autenticación: modo gerente/dependiente, contraseña
│   ├── hooks/
│   │   ├── useApi.js              # Wrapper para invocar comandos de Tauri
│   │   ├── useKeyboardShortcuts.js # Atajos de teclado globales (F5, F11, Ctrl+F)
│   │   └── useToast.jsx           # Sistema de notificaciones toast (contexto + provider)
│   ├── components/
│   │   ├── Sidebar.jsx            # Barra lateral de navegación adaptativa por rol
│   │   └── ui/                    # Biblioteca de componentes UI reutilizables
│   │       ├── index.js           # Exportaciones agrupadas
│   │       ├── Badge.jsx          # Insignia de estado (primary, success, danger, warning, outline)
│   │       ├── Button.jsx         # Botón multivariante con estado de carga
│   │       ├── Card.jsx           # Contenedor Card (Card, CardHeader, CardTitle, CardContent, CardFooter)
│   │       ├── ConfirmDialog.jsx  # Modal de confirmación (danger, warning, info)
│   │       ├── Inputs.jsx         # Input, Textarea, Select con etiquetas y estados de error
│   │       ├── KpiCard.jsx        # Tarjeta de indicador KPI (ícono, etiqueta, valor, tendencia)
│   │       ├── Modal.jsx          # Modal accesible con múltiples tamaños y cierre con Escape
│   │       ├── SectionCard.jsx    # Contenedor de sección con título, ícono, acción y pie
│   │       └── Table.jsx          # Componentes de tabla (Table, Th, Td, TableRow, etc.)
│   └── pages/                     # Páginas/rutas de la aplicación
│       ├── ActivacionLicencia.jsx # Pantalla de activación de licencia
│       ├── Almacenes.jsx          # Gestión de almacenes
│       ├── Configuracion.jsx      # Configuración (contraseña, atajos, respaldos)
│       ├── Dashboard.jsx          # Panel principal con KPIs y actividad reciente
│       ├── Entrantes.jsx          # Registro de entradas de stock
│       ├── HistorialVentas.jsx    # Historial de ventas por día
│       ├── InventarioGeneral.jsx  # Gestión del inventario general
│       ├── InventarioTienda.jsx   # Gestión del inventario de tienda
│       ├── Merma.jsx              # Registro de mermas/pérdidas
│       ├── MenuVenta.jsx          # Formulario de venta imprimible
│       ├── Movimientos.jsx        # Historial de operaciones
│       ├── Reportes.jsx           # Reportes de ventas (día/semana/mes)
│       └── Ventas.jsx             # Módulo POS (punto de venta)
├── src-tauri/                     # Backend en Rust
│   ├── Cargo.toml                 # Dependencias de Rust
│   ├── tauri.conf.json            # Configuración de Tauri (ventana, bundler, build)
│   ├── tauri.macos.conf.json      # Configuración específica para macOS
│   ├── capabilities/default.json  # Permisos de Tauri v2
│   ├── icons/                     # Íconos de la aplicación en múltiples tamaños
│   └── src/
│       ├── main.rs                # Punto de entrada (atributo Windows subsystem)
│       ├── lib.rs                 # Constructor de Tauri: plugins, DB, registro de comandos
│       ├── database.rs            # Base de datos SQLite: esquema, migraciones, transacciones
│       ├── fingerprint.rs         # Huella digital de la máquina (seriales HW, machine-id)
│       ├── license.rs             # Validación de licencia Ed25519
│       ├── pdf.rs                 # Motor de generación de PDF (printpdf)
│       └── commands/              # Manejadores de comandos IPC de Tauri
│           ├── mod.rs             # Declaraciones de módulos
│           ├── products.rs        # CRUD de productos, listar categorías
│           ├── inventory.rs       # Inventario general/tienda, transferencias, ajustes
│           ├── sales.rs           # Crear transacciones de venta
│           ├── movements.rs       # Listar/limpiar historial de operaciones
│           ├── history.rs         # Resúmenes diarios, detalles de ventas, ventas de hoy
│           ├── dashboard.rs       # Agregados del dashboard, cerrar/reiniciar día
│           ├── reports.rs         # Reportes de ventas por período/categoría/almacén
│           ├── warehouses.rs      # CRUD de almacenes, inventario de almacén, transferencias
│           ├── settings.rs        # Gestión de contraseña, configuración de tecla Enter
│           ├── license.rs         # Verificar/activar licencia, obtener huella digital
│           ├── pdf.rs             # Exportar PDF mediante diálogo de guardado
│           ├── backup.rs          # Crear/restaurar respaldos de base de datos
│           └── waste.rs           # Registrar merma, listar registros de merma
└── dist/                          # Frontend compilado (ignorado por git)
```

---

## 2. TECNOLOGÍAS UTILIZADAS

### Frontend (React + Vite)

| Tecnología       | Versión   | Propósito                        |
|------------------|-----------|----------------------------------|
| React            | ^19.1.0   | Framework de UI                  |
| React Router DOM | ^7.18.1   | Enrutamiento del lado del cliente |
| Vite             | ^7.0.4    | Empaquetador/build tool          |
| Tailwind CSS     | ^4.3.2    | Framework CSS utilitario         |
| lucide-react     | ^1.24.0   | Biblioteca de íconos             |
| @fontsource/inter| ^5.2.8    | Fuente Inter                     |
| @fontsource/jetbrains-mono | ^5.2.8 | Fuente JetBrains Mono       |
| @tauri-apps/api  | ^2        | Puente IPC con Tauri             |

### Backend (Rust/Tauri)

| Tecnología          | Versión | Propósito                                    |
|---------------------|---------|----------------------------------------------|
| Tauri               | 2       | Framework de escritorio nativo               |
| rusqlite (bundled)  | 0.31    | Base de datos SQLite con soporte de respaldo |
| serde / serde_json  | 1       | Serialización/deserialización                |
| chrono              | 0.4     | Manejo de fechas y horas                     |
| ed25519-dalek       | 2       | Verificación de firmas Ed25519               |
| base64              | 0.22    | Codificación Base64                          |
| sha2                | 0.10    | Hashing SHA-256                              |
| printpdf            | 0.11    | Generación de documentos PDF                 |
| tokio               | 1       | Runtime asíncrono                            |

### Herramienta CLI de Licencias

| Tecnología  | Propósito                                       |
|-------------|-------------------------------------------------|
| Node.js crypto | Generación de llaves Ed25519 y firma de licencias |

---

## 3. ESQUEMA DE BASE DE DATOS (SQLite)

La base de datos se almacena como `ventaboxinventory.db` en el directorio de datos de la aplicación Tauri.

### Tabla: `products` — Catálogo maestro de productos

| Columna          | Tipo            | Descripción                              |
|------------------|-----------------|------------------------------------------|
| id               | INTEGER PK AUTO | Identificador único                      |
| nombre           | TEXT NOT NULL   | Nombre del producto                      |
| descripcion      | TEXT DEFAULT '' | Descripción                              |
| categoria        | TEXT DEFAULT '' | Categoría                                |
| precio_unitario  | REAL NOT NULL   | Precio de costo unitario                 |
| cantidad_general | REAL NOT NULL DEFAULT 0 | Stock en inventario general      |
| unidad_medida    | TEXT NOT NULL DEFAULT 'Unidades' | Unidad de medida          |
| stock_minimo     | REAL NOT NULL DEFAULT 0 | Umbral mínimo de stock          |
| activo           | INTEGER NOT NULL DEFAULT 1 | Borrado lógico (1=activo, 0=inactivo) |
| created_at       | TEXT NOT NULL   | Fecha de creación                        |
| updated_at       | TEXT NOT NULL   | Fecha de última modificación             |

### Tabla: `store_inventory` — Inventario de tienda (productos disponibles para la venta)

| Columna          | Tipo            | Descripción                              |
|------------------|-----------------|------------------------------------------|
| id               | INTEGER PK AUTO | Identificador único                      |
| product_id       | INTEGER NOT NULL UNIQUE FK | Referencia al producto       |
| cantidad         | REAL NOT NULL DEFAULT 0 | Cantidad disponible               |
| stock_minimo     | REAL NOT NULL DEFAULT 0 | Umbral mínimo de stock           |
| precio_venta     | REAL DEFAULT 0  | Precio de venta                          |
| unidad_medida    | TEXT DEFAULT 'Unidades' | Unidad de medida                |
| origen_almacen   | TEXT DEFAULT '' | Nombre del almacén de origen             |
| updated_at       | TEXT NOT NULL   | Fecha de última actualización            |

### Tabla: `movements` — Registro de auditoría de operaciones

| Columna       | Tipo            | Descripción                          |
|---------------|-----------------|--------------------------------------|
| id            | INTEGER PK AUTO | Identificador único                  |
| tipo          | TEXT NOT NULL   | Tipo: create, edit, delete, transfer, sale, stock_adjust, stock_entry, reset, waste |
| descripcion   | TEXT NOT NULL   | Descripción legible                  |
| product_id    | INTEGER nullable| ID del producto involucrado          |
| cantidad      | REAL nullable   | Cantidad involucrada                 |
| unidad_medida | TEXT nullable   | Unidad de medida                     |
| referencia_id | INTEGER nullable| ID de referencia                     |
| created_at    | TEXT NOT NULL   | Fecha de la operación                |

### Tabla: `sales` — Transacciones de venta

| Columna     | Tipo            | Descripción                          |
|-------------|-----------------|--------------------------------------|
| id          | INTEGER PK AUTO | Identificador único                  |
| total       | REAL NOT NULL   | Total de la venta                    |
| dependiente | TEXT DEFAULT '' | Nombre del dependiente/cajero        |
| created_at  | TEXT NOT NULL   | Fecha de la venta                    |

### Tabla: `sale_items` — Detalle (líneas) de cada venta

| Columna        | Tipo            | Descripción                          |
|----------------|-----------------|--------------------------------------|
| id             | INTEGER PK AUTO | Identificador único                  |
| sale_id        | INTEGER NOT NULL FK | Referencia a la venta           |
| product_id     | INTEGER NOT NULL FK | Referencia al producto          |
| cantidad       | REAL NOT NULL   | Cantidad vendida                     |
| precio_unitario| REAL NOT NULL   | Precio de venta unitario             |
| subtotal       | REAL NOT NULL   | Subtotal                             |
| precio_costo   | REAL DEFAULT 0  | Precio de costo al momento de la venta |
| ganancia       | REAL DEFAULT 0  | Ganancia = (precio_venta - precio_costo) * cantidad |

### Tabla: `day_closures` — Cierres de día

| Columna   | Tipo            | Descripción                          |
|-----------|-----------------|--------------------------------------|
| fecha     | TEXT PRIMARY KEY | Fecha del cierre                    |
| created_at| TEXT NOT NULL   | Fecha de creación                    |

### Tabla: `warehouses` — Almacenes/bodegas

| Columna   | Tipo            | Descripción                          |
|-----------|-----------------|--------------------------------------|
| id        | INTEGER PK AUTO | Identificador único                  |
| nombre    | TEXT NOT NULL UNIQUE | Nombre del almacén              |
| created_at| TEXT NOT NULL   | Fecha de creación                    |

### Tabla: `warehouse_inventory` — Productos dentro de almacenes

| Columna     | Tipo            | Descripción                          |
|-------------|-----------------|--------------------------------------|
| id          | INTEGER PK AUTO | Identificador único                  |
| warehouse_id| INTEGER NOT NULL FK | Referencia al almacén           |
| product_id  | INTEGER NOT NULL FK | Referencia al producto          |
| cantidad    | REAL NOT NULL DEFAULT 0 | Cantidad disponible          |
| created_at  | TEXT NOT NULL   | Fecha de creación                    |
| updated_at  | TEXT NOT NULL   | Fecha de última actualización        |

### Tabla: `app_config` — Configuración clave-valor

| Columna | Tipo           | Descripción                          |
|---------|----------------|--------------------------------------|
| key     | TEXT PRIMARY KEY | Clave de configuración              |
| value   | TEXT NOT NULL  | Valor                                |

### Tabla: `waste` — Registro de mermas/pérdidas/desperdicios

| Columna     | Tipo            | Descripción                          |
|-------------|-----------------|--------------------------------------|
| id          | INTEGER PK AUTO | Identificador único                  |
| product_id  | INTEGER NOT NULL FK | Referencia al producto          |
| cantidad    | REAL NOT NULL   | Cantidad perdida                     |
| precio_costo| REAL NOT NULL   | Precio de costo al momento           |
| destino     | TEXT NOT NULL DEFAULT '' | Destino/razón de la merma    |
| tipo_origen | TEXT NOT NULL DEFAULT 'tienda' | 'tienda' o 'general'    |
| created_at  | TEXT NOT NULL   | Fecha del registro                   |

---

## 4. COMANDOS DEL BACKEND (API IPC de Tauri)

### products.rs — Productos

| Comando              | Argumentos        | Retorna     | Descripción                                    |
|----------------------|-------------------|-------------|------------------------------------------------|
| `listar_productos`   | —                 | `Vec<Product>` | Lista productos activos del inventario general |
| `crear_producto`     | `input: ProductInput` | `Product` | Crea un nuevo producto                      |
| `editar_producto`    | `id, input`       | `Product`   | Actualiza un producto existente                |
| `eliminar_producto`  | `id`              | `()`        | Eliminación lógica (activo=0)                  |
| `listar_categorias`  | —                 | `Vec<String>` | Lista categorías no vacías distintas         |

### inventory.rs — Inventario y transferencias

| Comando                            | Argumentos                        | Retorna               | Descripción                                      |
|------------------------------------|-----------------------------------|-----------------------|--------------------------------------------------|
| `listar_inventario_general_disponible` | —                             | `Vec<GeneralInventoryItem>` | Productos con stock > 0 en inventario general |
| `listar_inventario_tienda`         | —                                 | `Vec<StoreItem>`      | Productos en tienda con stock > 0                |
| `transferir_a_tienda`              | `input: TransferInput`            | `StoreItem`           | Transfiere productos del general a la tienda     |
| `ajustar_stock_tienda`             | `id, cantidad, precio_venta?, stock_minimo?` | `StoreItem` | Ajusta stock, precio o mínimo de tienda      |
| `entrar_producto`                  | `input: EntryInput`               | `String`              | Agrega stock al inventario general (con costo opcional) |

### sales.rs — Ventas

| Comando       | Argumentos      | Retorna      | Descripción                                      |
|---------------|-----------------|--------------|--------------------------------------------------|
| `crear_venta` | `input: SaleInput` | `SaleResult` | Procesa venta: valida stock, descuenta, registra movimiento |

### movements.rs — Movimientos

| Comando              | Argumentos | Retorna          | Descripción                           |
|----------------------|------------|------------------|---------------------------------------|
| `listar_movimientos` | —          | `Vec<Movement>`  | Lista últimos 500 movimientos         |
| `limpiar_movimientos`| —          | `String`         | Elimina todos los movimientos         |

### history.rs — Historial de ventas

| Comando                | Argumentos   | Retorna             | Descripción                                |
|------------------------|--------------|---------------------|--------------------------------------------|
| `listar_resumen_dias`  | —            | `Vec<DaySummary>`   | Totales de ventas agrupados por fecha      |
| `listar_ventas_del_dia`| `fecha`      | `Vec<SaleSummary>`  | Ventas con detalle de una fecha específica |
| `listar_ventas_hoy`    | —            | `Vec<TodaySaleItem>`| Ventas de hoy agregadas por producto       |
| `limpiar_historial_ventas` | —        | `String`            | Elimina todas las ventas, items y cierres  |

### dashboard.rs — Panel principal

| Comando              | Argumentos | Retorna         | Descripción                                      |
|----------------------|------------|-----------------|--------------------------------------------------|
| `obtener_dashboard`  | —          | `DashboardData` | KPIs: valores de inventario, ventas/ganancias de hoy, estado de cierre, conteo de categorías, listas de stock bajo |
| `cerrar_dia`         | —          | `()`            | Inserta la fecha de hoy en day_closures          |
| `resetear_ventas_dia`| —          | `String`        | Revierte todas las ventas de hoy (restaura stock, elimina registros y cierre) |

### reports.rs — Reportes

| Comando           | Argumentos          | Retorna       | Descripción                                      |
|-------------------|---------------------|---------------|--------------------------------------------------|
| `obtener_reporte` | `params: ReporteParams` | `ReporteData` | Reporte de ventas filtrado por período (día/semana/mes), categoría y almacén |

### warehouses.rs — Almacenes

| Comando                            | Argumentos                    | Retorna                   | Descripción                                      |
|------------------------------------|-------------------------------|---------------------------|--------------------------------------------------|
| `listar_almacenes`                 | —                             | `Vec<Warehouse>`          | Lista todos los almacenes                        |
| `crear_almacen`                    | `nombre`                      | `Warehouse`               | Crea un nuevo almacén                            |
| `eliminar_almacen`                 | `id`                          | `()`                      | Elimina almacén y su inventario                  |
| `listar_inventario_almacen`        | `warehouse_id`                | `Vec<WarehouseInventoryItem>` | Productos en un almacén específico        |
| `transferir_desde_almacen`         | `input: WarehouseTransferInput` | `String`                | Transfiere productos del almacén a la tienda     |
| `entrar_a_almacen`                 | `input: WarehouseEntryInput`  | `String`                  | Agrega stock a un almacén                        |
| `listar_productos_para_almacen`    | `warehouse_id`                | `Vec<ProductoAlmacenDisponible>` | Productos disponibles para agregar al almacén |
| `crear_producto_en_almacen`        | `warehouse_id, input`         | `WarehouseProductResult`  | Crea producto directamente en un almacén         |
| `eliminar_producto_de_almacen`     | `product_id, warehouse_id`    | `()`                      | Elimina producto del almacén (desactiva si huérfano) |

### settings.rs — Configuración

| Comando               | Argumentos        | Retorna          | Descripción                                      |
|-----------------------|-------------------|------------------|--------------------------------------------------|
| `get_password_enabled`| —                 | `bool`           | ¿Está activada la protección por contraseña?     |
| `set_password_enabled`| `enabled`         | `()`             | Activa/desactiva la protección por contraseña    |
| `has_password`        | —                 | `bool`           | ¿Hay una contraseña almacenada?                  |
| `set_password`        | `password`        | `()`             | Almacena el hash SHA-256 de la contraseña        |
| `verify_password`     | `password`        | `bool`           | Verifica la contraseña contra el hash almacenado |
| `get_enter_key_action`| —                 | `EnterKeyConfig` | Obtiene la acción de la tecla Enter ("cobrar" o "imprimir_factura") |
| `set_enter_key_action`| `action`          | `()`             | Establece la acción de la tecla Enter            |

### license.rs — Licencia

| Comando                 | Argumentos | Retorna        | Descripción                                      |
|-------------------------|------------|----------------|--------------------------------------------------|
| `obtener_fingerprint`   | —          | `String`       | Obtiene la huella digital de la máquina          |
| `obtener_estado_licencia`| —         | `LicenseState` | Verifica el estado actual de la licencia         |
| `activar_licencia`      | `ruta`     | `LicenseState` | Valida y copia el archivo de licencia            |

### pdf.rs — Exportación PDF

| Comando       | Argumentos          | Retorna           | Descripción                                      |
|---------------|---------------------|-------------------|--------------------------------------------------|
| `exportar_pdf`| `input: ExportPdfInput` | `String` (ruta) | Exporta datos tabulares a PDF mediante diálogo nativo de guardado |

### backup.rs — Respaldos

| Comando            | Argumentos | Retorna           | Descripción                                      |
|--------------------|------------|-------------------|--------------------------------------------------|
| `crear_respaldo`   | —          | `String` (ruta)   | Crea respaldo de la base de datos (VACUUM INTO)  |
| `restaurar_respaldo`| —         | `String`          | Restaura la base de datos desde un respaldo      |

### waste.rs — Mermas

| Comando          | Argumentos      | Retorna       | Descripción                                |
|------------------|-----------------|---------------|--------------------------------------------|
| `registrar_merma`| `input: WasteInput` | `WasteEntry` | Registra merma desde general o tienda     |
| `listar_mermas`  | —               | `Vec<WasteEntry>` | Lista últimos 100 registros de merma   |

---

## 5. PÁGINAS / RUTAS DEL FRONTEND

| Ruta               | Componente         | Acceso    | Descripción                                      |
|--------------------|--------------------|-----------|--------------------------------------------------|
| `/`                | Dashboard / Ventas | Gerente   | Panel principal con KPIs y actividad reciente (si es dependiente, redirige a Ventas) |
| `/inventario-general` | InventarioGeneral | Gerente | CRUD de productos, filtro por categoría/almacén, imprimir/exportar PDF |
| `/entrantes`       | Entrantes          | Gerente   | Registrar entrada de stock a inventario general o almacén |
| `/almacenes`       | Almacenes          | Gerente   | Crear y eliminar almacenes/bodegas               |
| `/inventario-tienda`| InventarioTienda  | Gerente   | Ver inventario de tienda, transferir, ajustar stock, crear productos |
| `/ventas`          | Ventas             | Ambos     | POS: grid de productos, carrito, nombre del dependiente, cobrar con factura opcional |
| `/movimientos`     | Movimientos        | Gerente   | Registro de auditoría de todas las operaciones con filtros, imprimir/exportar PDF |
| `/historial`       | HistorialVentas    | Gerente   | Historial de ventas por día con detalle expandible, imprimir/exportar PDF por venta o día |
| `/reportes`        | Reportes           | Gerente   | Reportes de ventas por día/semana/mes, filtro por categoría/almacén |
| `/merma`           | Merma              | Gerente   | Registro de mermas y pérdidas, historial, imprimir/exportar PDF |
| `/menu-venta`      | MenuVenta          | Gerente   | Formulario de venta en blanco imprimible para uso manual |
| `/configuracion`   | Configuracion      | Gerente   | Gestión de contraseña, acción de tecla Enter, respaldo/restauración de BD, información de roles |

### Pantalla de Activación de Licencia

- Se muestra cuando no hay una licencia válida
- Muestra la huella digital de la máquina
- El usuario selecciona un archivo `.lic` mediante diálogo nativo
- Al activarse correctamente, carga la interfaz principal

### Pantalla de Autenticación por Contraseña

- Si la protección por contraseña está activada, aparece un modal al iniciar
- El gerente debe ingresar la contraseña correcta (hash SHA-256)
- El modo dependiente/cajero no requiere contraseña

---

## 6. COMPONENTES UI REUTILIZABLES

| Componente       | Archivo           | Variantes / Props                            |
|------------------|-------------------|----------------------------------------------|
| **Button**       | Button.jsx        | 6 variantes (primary, secondary, outline, ghost, danger, success), 4 tamaños (sm, md, lg, icon), estado de carga, soporte de íconos |
| **Input/Select/Textarea** | Inputs.jsx | Con etiqueta, estado de error, hint, atributos ARIA |
| **Badge**        | Badge.jsx         | 6 variantes de color, 3 tamaños, indicador de punto, soporte de íconos |
| **Card**         | Card.jsx          | Card, CardHeader, CardTitle, CardDescription, CardContent, CardFooter |
| **KpiCard**      | KpiCard.jsx       | Tarjeta de métrica con ícono, etiqueta, valor (moneda/número), tendencia, overlay bloqueado |
| **SectionCard**  | SectionCard.jsx   | Contenedor de sección con título, ícono, botón de acción y pie |
| **Table**        | Table.jsx         | Table, TableHeader, TableBody, TableFooter, TableRow, TableHead (Th), TableCell (Td) |
| **Modal**        | Modal.jsx         | Tamaños (sm, md, lg, xl, full), cierre con Escape, portal, foco atrapado |
| **ConfirmDialog**| ConfirmDialog.jsx | Modal de confirmación con variantes danger, warning, info |

---

## 7. CARACTERÍSTICAS DEL SISTEMA

### Diseño Visual

- **Tema oscuro** con tokens de color personalizados (surface-50 a 950, primary, success, danger, warning)
- **Fuente Inter** para UI general, **JetBrains Mono** para texto monoespaciado/números tabulares
- **Scrollbar personalizado**
- **Estilos de impresión** con clases `.print-area` y `.print-area-factura` para impresión limpia en blanco y negro
- **Animaciones**: fade-in, slide-in, scale-in, pulse-soft

### Barra Lateral (Sidebar)

- 12 enlaces de navegación para el modo gerente, 1 enlace ("Ventas") para dependiente
- Indicador de rol activo
- Botón de cambio "Modo Dependiente" / "Modo Gerente"
- Resaltado de ruta activa con borde izquierdo de acento
- Íconos de Lucide para cada elemento de navegación

### Atajos de Teclado

- **F5** — Recargar datos de la página actual
- **Ctrl+F** / **Cmd+F** — Enfocar campo de búsqueda
- **F11** — Alternar pantalla completa
- **Enter** (personalizable) — En Ventas: "Cobrar" o "Cobrar e Imprimir Factura"

### Sistema de Notificaciones Toast

- 4 tipos: success, error, warning, info
- Auto-descarte (4 segundos por defecto) o descarte manual
- Animación de deslizamiento
- Posición fija en la esquina inferior derecha
- Basado en contexto con hook `useToast()`

---

## 8. SISTEMA DE LICENCIAS

VentaBox utiliza un sistema de validación de licencias asimétrico basado en **Ed25519**.

### Generación de Llaves (license-cli/index.mjs)

```bash
node index.mjs generar-claves       # Genera private_key.txt + public_key.txt
node index.mjs generar --cliente <nombre> --fingerprint <huella> [--dias 365] --salida <archivo.lic>
```

### Formato del Archivo de Licencia (JSON)

```json
{
  "data": {
    "cliente": "Nombre del Cliente",
    "fingerprint": "hash-de-la-maquina",
    "emitida": "2026-01-01",
    "expira": "2026-12-31",
    "features": ["inventario", "reportes"]
  },
  "signature": "base64-ed25519-signature"
}
```

### Validación (Rust)

- La clave pública está almacenada como constante base64 `PUBLIC_KEY_B64`
- Lectura del archivo `.lic` desde el directorio de datos de la app
- Decodificación de la firma base64
- Verificación de la firma Ed25519 contra los datos JSON
- Verificación de que la huella digital coincida con la máquina actual
- Verificación de la fecha de expiración
- Tipos de error: ArchivoNoEncontrado, FormatoInvalido, FirmaInvalida, FingerprintNoCoincide, Expirada
- El archivo de licencia se almacena como `licencia.lic` en el directorio de datos de la app

### Huella Digital de la Máquina (fingerprint.rs)

- **Windows**: `vol C:` (serial), luego `wmic csproduct uuid`, luego `wmic diskdrive serial`
- **Linux**: `/etc/machine-id`, luego `/proc/sys/kernel/random/boot_id`
- **macOS**: `diskutil info /` (UUID), luego `system_profiler SPHardwareDataType` (serial)

---

## 9. GENERACIÓN DE PDF

Utiliza la crate `printpdf` de Rust. El comando `exportar_pdf`:

1. Abre un diálogo nativo de guardado (filtrado a `.pdf`)
2. Recibe título, subtítulo, definiciones de columnas (encabezado, alineación, proporción de ancho), datos de filas y datos de pie
3. Genera un PDF tamaño A4 (210x297mm) con:
   - Título en negrita + subtítulo normal
   - Fila de encabezado gris con etiquetas de columna
   - Filas de datos con ajuste de texto y alineación (izquierda/derecha)
   - Líneas separadoras entre filas
   - Sección de pie con línea separadora
   - Fuentes Helvetica/Bold

Se utiliza en 7 páginas: InventarioGeneral, InventarioTienda, Movimientos, Merma, Reportes, HistorialVentas y facturas individuales de venta.

---

## 10. SISTEMA DE RESPALDOS

- **Crear respaldo**: Abre diálogo de guardado, ejecuta `VACUUM INTO 'ruta'` para crear una copia compacta de la base de datos SQLite
- **Restaurar respaldo**: Abre diálogo de archivo, valida que el archivo sea una base de datos SQLite válida (verifica la existencia de la tabla `products`), luego utiliza la API de respaldo de `rusqlite` para restaurar sobre la base de datos actual

---

## 11. FLUJO DE INVENTARIO Y LÓGICA DE NEGOCIO

### Flujo de Inventario

1. **Inventario General** (`products.cantidad_general`): Stock maestro de todos los productos, registrado a precio de costo
2. **Almacenes** (`warehouse_inventory`): Ubicaciones de almacenamiento adicionales; los productos pueden crearse directamente en almacenes o transferirse desde el general
3. **Inventario de Tienda** (`store_inventory`): Productos disponibles para la venta, cada uno con precio de venta, seguimiento opcional del almacén de origen
4. **Transferencias**: Los productos se mueven de General → Tienda, o Almacén → Tienda (estableciendo su precio de venta)
5. **Ventas**: Descuentan del inventario de tienda, registran ganancia = (precio_venta - precio_costo) * cantidad
6. **Merma**: Descuenta del inventario general o de tienda, registra solo a precio de costo, con nota de destino
7. **Cierre de Día**: Marca el día como cerrado (oculta las ventas del día en el dashboard pero las mantiene en el historial). Se puede reiniciar.

### Sistema de Roles

- **Gerente**: Acceso completo a las 12 secciones
- **Dependiente/Cajero**: Solo la página de Ventas (POS)
- Protección opcional por contraseña para el modo gerente

### Alertas de Stock

- Los productos con `cantidad_general <= stock_minimo` (y `stock_minimo > 0`) se marcan como stock bajo
- Lo mismo para los artículos del inventario de tienda
- Se muestran en el Dashboard y en las páginas de inventario/ventas

---

## 12. CI/CD

### GitHub Actions

| Workflow          | Disparo     | Descripción                                      |
|-------------------|-------------|--------------------------------------------------|
| `build-windows.yml` | Manual    | Compila instalador NSIS para Windows y crea un draft release |
| `build-macos.yml`   | Manual    | Compila paquete DMG para macOS                   |
| `opencode.yml`      | Comentarios con `/oc` | Ejecuta revisión de código con OpenCode AI |

---

## 13. CONFIGURACIÓN DEL ENTORNO

### Archivos de Configuración

| Archivo                     | Propósito                                      |
|-----------------------------|------------------------------------------------|
| `package.json`              | Configuración de npm: scripts, dependencias    |
| `vite.config.js`            | Vite: plugin React, plugin Tailwind, puerto 1420 |
| `index.html`                | Punto de entrada HTML con div#root              |
| `tauri.conf.json`           | Tauri: ventana 1366x900 (mín. 1100x700), bundler NSIS, iconos, CSP deshabilitado |
| `tauri.macos.conf.json`     | Tauri: target DMG para macOS                    |
| `capabilities/default.json` | Permisos Tauri v2: core, opener, dialog         |
| `Cargo.toml`                | Dependencias Rust, optimizaciones (LTO, strip, opt-level=z) |
| `.gitignore`                | Artefactos de Node/Rust/build, archivos de licencia |

### Scripts de npm

| Script        | Comando                                      |
|---------------|----------------------------------------------|
| `dev`         | `tauri dev`                                  |
| `build`       | `vite build`                                 |
| `preview`     | `vite preview`                               |
| `tauri`       | `tauri`                                      |

---

## 14. FUNCIONALIDADES IMPLEMENTADAS (Roadmap)

| # | Funcionalidad                                    | Estado       |
|---|--------------------------------------------------|--------------|
| 1 | Sección de Merma con selección de producto, destino y costo | Implementado |
| 2 | Impresión de factura en Ventas (botón "Cobrar e Imprimir Factura") | Implementado |
| 3 | Nombre de dependiente fijo (bloqueable vía localStorage) | Implementado |
| 4 | Texto visible en campos de búsqueda              | Implementado |
| 5 | Crear producto desde Inventario Tienda           | Implementado |
| 6 | Pantalla completa con F11                        | Implementado |
| 7 | Exportar/Imprimir ventas individuales y diarias  | Implementado |
| 8 | Atajos de teclado globales                       | Implementado |
| 9 | Configuración de acción de tecla Enter           | Implementado |

---

## 15. RESUMEN DE CAPACIDADES

| Capacidad                    | Detalle                                      |
|------------------------------|----------------------------------------------|
| Gestión de productos         | CRUD completo con categorías, descripción, precio de costo, unidad de medida |
| Inventario general           | Stock maestro con alertas de stock mínimo    |
| Inventario de tienda         | Stock para venta con precio de venta, origen de almacén |
| Múltiples almacenes          | Creación, eliminación, inventario por almacén, transferencias a tienda |
| Entradas de stock            | A inventario general o a almacenes           |
| Transferencias               | General → Tienda, Almacén → Tienda           |
| Punto de venta (POS)         | Grid de productos, carrito, cobro, factura   |
| Historial de ventas          | Por día con detalle expandible, exportación PDF |
| Reportes de ventas           | Por día/semana/mes, filtro por categoría/almacén |
| Registro de mermas           | Desde tienda o general, con destino y costo  |
| Auditoría de movimientos     | Todas las operaciones registradas con filtros |
| Cierre de día                | Bloquea ventas del día, permite reinicio     |
| Roles de usuario             | Gerente (todo) / Dependiente (solo ventas)   |
| Protección por contraseña    | Hash SHA-256, activable/desactivable         |
| Licencias                    | Validación Ed25519 con huella de máquina     |
| Exportación PDF              | En 7 módulos diferentes                      |
| Respaldos de base de datos   | Crear y restaurar con VACUUM INTO            |
| Atajos de teclado            | F5, F11, Ctrl+F, Enter personalizable        |
| Multiplataforma              | Windows (NSIS), macOS (DMG), Linux           |
| Offline total                | Base de datos SQLite local, sin conexión requerida |

---

*Documento generado el 24 de julio de 2026 — VentaBox Inventario v1.0.0*
