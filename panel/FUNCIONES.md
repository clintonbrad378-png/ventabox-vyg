# VentaBox

**Referencia completa de funciones**

| Dato | Valor |
| --- | --- |
| Producto | VentaBox (paquete `ventaboxinventory`) |
| Versión visible | **v2.0.0** |
| Plataformas | Windows, macOS, Linux y Android |
| Shell | Tauri v2 (crate `ventaboxinventory_lib`) |
| Frontend | React 19, Vite 7, Tailwind CSS 4, React Router 7, Recharts, lucide-react y qrcode.react |
| Backend | Rust + SQLite embebida (rusqlite bundled), Ed25519, bcrypt, SHA-256, printpdf, ureq, csv, calamine, tokio (solo sincronización) |
| Nube (opcional) | Supabase (PostgREST + Edge Function de consulta) |
| Identificador de app | `com.jrr.ventaboxinventory` (migra desde `com.jrr.ventaboxinventary`) |
| Base de datos | `<app_data_dir>/ventaboxinventory.db` (modo WAL) |
| Fecha de este documento | 20 de diciembre de 2026 |

> Este documento describe **todas las funciones de VentaBox tal como existen hoy**, a partir del código del repositorio y de los inventarios verificados de frontend y backend. No es un plan de producto: es una referencia de lo implementado.

---

## Índice

- [1. Portada y resumen](#portada)
- [2. Visión general y características principales](#vision)
- [3. Primeros pasos y acceso](#inicio)
  - [3.1 Arranque y verificación de licencia](#inicio-licencia)
  - [3.2 Activación de licencia](#inicio-activacion)
  - [3.3 Selección de usuario y PIN](#inicio-usuarios)
  - [3.4 Roles y permisos](#inicio-roles)
  - [3.5 Idioma en el acceso](#inicio-idioma)
- [4. Los módulos de la aplicación](#modulos)
  - [4.1 Dashboard / Inicio](#mod-dashboard)
  - [4.2 Ventas (POS)](#mod-ventas)
  - [4.3 Ventas a Crédito (Fiados)](#mod-credito)
  - [4.4 Mi Caja](#mod-caja)
  - [4.5 Menú Venta](#mod-menu-venta)
  - [4.6 Inventario Tienda](#mod-inv-tienda)
  - [4.7 Inventario General](#mod-inv-general)
  - [4.8 Entrantes](#mod-entrantes)
  - [4.9 Almacenes](#mod-almacenes)
  - [4.10 Movimientos](#mod-movimientos)
  - [4.11 Historial de Ventas](#mod-historial)
  - [4.12 Almanaque](#mod-almanaque)
  - [4.13 Reportes](#mod-reportes)
  - [4.14 Mermas](#mod-mermas)
  - [4.15 Gastos](#mod-gastos)
  - [4.16 Mi Cadena](#mod-cadena)
  - [4.17 Negocios](#mod-negocios)
  - [4.18 Negocio Detalle](#mod-negocio-detalle)
  - [4.19 Empleados](#mod-empleados)
  - [4.20 Distribuidores](#mod-distribuidores)
  - [4.21 Configuración](#mod-configuracion)
    - [4.21.1 Apariencia](#cfg-apariencia)
    - [4.21.2 Mi negocio (nombre)](#cfg-negocio)
    - [4.21.3 Impresión](#cfg-impresion)
    - [4.21.4 Usuarios y acceso](#cfg-usuarios)
    - [4.21.5 Caja y cobro: Banco](#cfg-banco)
    - [4.21.6 Caja y cobro: Pagos y moneda](#cfg-pagos)
    - [4.21.7 Caja y cobro: Ponderación](#cfg-ponderacion)
    - [4.21.8 WiFi y conexión: WiFi](#cfg-wifi)
    - [4.21.9 WiFi y conexión: envío automático](#cfg-wifi-auto)
    - [4.21.10 WiFi y conexión: Sync](#cfg-sync)
    - [4.21.11 Copias y respaldo: Backup](#cfg-backup)
    - [4.21.12 Copias y respaldo: Importación](#cfg-import)
    - [4.21.13 Avanzado: Atajos](#cfg-atajos)
    - [4.21.14 Avanzado: Licencia](#cfg-licencia)
- [5. Funciones transversales](#transversales)
  - [5.1 Navegación](#tx-navegacion)
  - [5.2 Atajos de teclado](#tx-atajos)
  - [5.3 Temas](#tx-temas)
  - [5.4 Idiomas](#tx-idiomas)
  - [5.5 Usuarios y permisos](#tx-usuarios)
  - [5.6 Notificaciones toast](#tx-toasts)
  - [5.7 Impresión térmica ESC/POS](#tx-impresion)
  - [5.8 Exportación PDF](#tx-pdf)
  - [5.9 Respaldos manuales y automáticos](#tx-respaldos)
  - [5.10 Importación CSV/Excel/ODS](#tx-importacion)
  - [5.11 Sincronización con Supabase](#tx-sync)
  - [5.12 Ventas por WiFi/LAN](#tx-lan)
  - [5.13 Licencias y planes](#tx-licencias)
  - [5.14 Ponderación de costos](#tx-ponderacion)
  - [5.15 Redondeo a 2 decimales](#tx-redondeo)
  - [5.16 Registro de errores](#tx-errores)
- [6. Panel web remoto de consulta](#panel-web)
- [Anexo A: Arquitectura técnica](#anexo-a)
- [Anexo B: Base de datos SQLite](#anexo-b)
- [Anexo C: Catálogo de los 199 comandos Tauri](#anexo-c)
- [Anexo D: Formatos de licencia](#anexo-d)
- [Anexo E: Notas y convenciones](#anexo-e)

---

<a id="portada"></a>
## 1. Portada y resumen

**VentaBox** es una aplicación de escritorio y móvil para **vender, controlar el inventario y llevar la contabilidad básica** de un comercio o de una cadena de puntos de venta. Está pensada para funcionar **sin internet**: toda la operación vive en una base SQLite local. La nube es opcional y solo se usa para replicar datos y consultarlos desde el teléfono.

| Aspecto | Detalle |
| --- | --- |
| Qué es | Sistema de punto de venta (POS), inventario multinivel, caja, créditos ("fiados"), gastos, mermas, empleados, distribuidores y reportes. |
| Plataformas | Windows, macOS, Linux (Tauri v2 de escritorio) y Android (Tauri v2 móvil, con plugin nativo de impresora Bluetooth). |
| Stack | Tauri v2 + React 19 + Vite 7 + Tailwind CSS 4 + SQLite (rusqlite). |
| Offline-first | Sí: la app opera completa sin conexión. La sincronización con Supabase y las ventas por WiFi/LAN son funciones opcionales. |
| Versión visible | **v2.0.0** |
| Fecha | 20 de diciembre de 2026 |

---

<a id="vision"></a>
## 2. Visión general y características principales

VentaBox cubre el ciclo completo de un pequeño negocio y escala a una cadena de puntos de venta:

- **Punto de venta (POS)** con búsqueda de productos, carrito, cantidades editables, vendedor fijo opcional, cliente de crédito y múltiples formas de pago: efectivo, transferencia (o pago mixto), fiado y métodos electrónicos (Transferencia, Transfermóvil, EnZona, MLC, Zelle) con comisión, referencia obligatoria, moneda extranjera y tasa de cambio.
- **Inventario en capas**: Inventario General (existencias globales), Tienda (lo que se vende en el POS), Almacenes secundarios y puntos de venta de la cadena. Transferencias, entradas, ajustes y distribución entre todos ellos.
- **Ventas a crédito (fiados)** con abonos parciales, clientes con límite de crédito, edición y cancelación de créditos sin abonos, y recordatorio por WhatsApp.
- **Mi Caja**: arqueo de turno con apertura, ingresos, retiros, gastos, cierre por denominaciones e historial de cierres.
- **Historial de ventas** con impresión de ticket, exportación PDF, deshacer ventas y limpieza del historial.
- **Almanaque analítico** por día, período y 12 meses, con KPIs, top de productos y exportación PDF.
- **Reportes** por período, categoría y almacén, con gráficos, resumen de pagos, gastos, mermas y ganancia neta real.
- **Gastos y mermas** con gastos recurrentes, inclusión/exclusión opcional en el cálculo y ganancia neta.
- **Mi Cadena**: varios negocios/puntos de venta, consolidados, analítica global, ranking de prosperidad y asignación de teléfonos WiFi.
- **Empleados y salarios**, y **Distribuidores** con catálogo de costos, compras, historial y ranking.
- **Impresión térmica ESC/POS** (58/80 mm, logo, WiFi o Bluetooth Android) y **exportación PDF** de las vistas principales.
- **Respaldos** manuales y automáticos rotativos, restauración validada, e **importación** CSV/Excel/ODS/XLS.
- **Sincronización opcional con Supabase** para el panel web de consulta desde el celular, con PIN de consulta.
- **Licencias firmadas Ed25519** con planes Básico/Pro, demo de 7 días, cupo de cajas, huella del equipo y anti-rollback.
- **Acceso multiusuario** con gerente/dependiente, PIN bcrypt y permisos por sección.
- **Temas e idiomas**: 9 temas predefinidos más colores personalizados; español, inglés y portugués.

---

<a id="inicio"></a>
## 3. Primeros pasos y acceso

<a id="inicio-licencia"></a>
### 3.1 Arranque y verificación de licencia

1. Al abrir, el frontend inicializa el tema guardado **antes de renderizar** (`inicializarTema()`), de modo que no hay parpadeo de color.
2. `App` comprueba que la aplicación corre dentro de Tauri. Si se abre en un navegador común muestra un aviso en lugar de la app.
3. Mientras se verifica la licencia se muestra un **spinner**.
4. La licencia se consulta con `invoke("obtener_estado_licencia")` **al arrancar y cada hora**. Si no está activa, se muestra la pantalla de activación con el motivo del error.
5. Si la licencia es válida, se monta `AuthProvider` con la aplicación autenticada.

La validación real corre en Rust (`LicenseGuard`): firma Ed25519, huella del equipo, fechas y anti-rollback. El estado que ve la UI incluye `activa`, `cliente`, `emitida`, `expira`, `dias_restantes`, `es_demo`, `es_pro`, `demo_disponible` y `error`.

<a id="inicio-activacion"></a>
### 3.2 Activación de licencia

Pantalla `ActivacionLicencia`:

- Muestra la **huella del equipo** obtenida con `invoke("obtener_fingerprint")`, con **código QR copiable** y botón de copia.
- Permite **cargar un archivo `.lic`** mediante el plugin de diálogo e invoca `activar_licencia({ ruta })`. En Android la ruta puede llegar como URI.
- Ofrece la **prueba de 7 días** con `invoke("generar_licencia_demo")`, disponible **una sola vez por equipo** (si ya se usó, no aparece como opción válida). La demo reinicia el ancla anti-rollback.
- Si la activación falla por licencia inválida, el backend devuelve un estado con error (la UI lo muestra) en lugar de romper la pantalla; solo falla la llamada por errores de ruta/IO.

La huella se calcula a partir de varias fuentes candidatas según la plataforma (Windows, Linux, macOS, Android), y la licencia es válida si coincide con **alguna** de ellas.

<a id="inicio-usuarios"></a>
### 3.3 Selección de usuario y PIN

`UserGate` es la pantalla previa a la app cuando no hay sesión:

- Lista los **usuarios activos** con `invoke("listar_usuarios")`.
- Si el usuario tiene PIN, pide el PIN y lo valida con `invoke("verificar_pin_usuario", { id, pin })`; **Enter** confirma.
- Tras el PIN, obtiene los permisos con `invoke("obtener_accesos_usuario", { id })` e inicia sesión.
- Incluye el botón **"Cambiar de usuario"** y el **selector de idioma** en el propio login.

Hay tres comportamientos automáticos especiales:

- Si **no existe ningún usuario**, se concede un "acceso total temporal" como gerente.
- Si **no hay PINs configurados** y la contraseña global legacy está desactivada, entra directo como gerente sin pedir nada.
- Si el backend de acceso falla, `AuthContext` deja la sesión cerrada.

<a id="inicio-roles"></a>
### 3.4 Roles y permisos

- **Gerente**: acceso total a todas las secciones; no se le puede restringir permisos. El sistema impide borrar o desactivar al último gerente activo.
- **Dependiente**: ve solo las secciones que se le asignan. El catálogo de secciones es:

  `dashboard`, `ventas`, `ventas-credito`, `inventario-tienda`, `inventario-general`, `entrantes`, `almacenes`, `movimientos`, `historial`, `almanaque`, `reportes`, `merma`, `gastos`, `menu-venta`, `cadena`, `negocios`, `configuracion`, `empleados`, `distribuidores`, `mi-caja`.

  Son 20 secciones de permiso; la ruta `/` (Inicio) se muestra a todo usuario autenticado y las demás rutas exigen su sección en la tabla central de `App.jsx`, filtrada por `puedeVer()`.

- El PIN es opcional por usuario (4 a 32 caracteres), se guarda con bcrypt y puede cambiarse o retirarse. La gestión de usuarios ocurre en Configuración → Personas y acceso.
- Existe además una **contraseña global legacy** (`get_password_enabled`, `has_password`, `verify_password`, `set_password`) que el frontend mantiene por compatibilidad.

<a id="inicio-idioma"></a>
### 3.5 Idioma en el acceso

El selector de idioma está disponible en el login y en el pie del sidebar. Cambia entre **ES / EN / PT** al instante y persiste la elección en `localStorage` (`ventabox_lang`).

<a id="modulos"></a>
## 4. Los módulos de la aplicación

La app tiene **21 pantallas de primer nivel** (20 rutas declaradas en `App.jsx` más el Inicio en `/`). Las rutas se muestran u ocultan según los permisos del usuario (`puedeVer()`), el menú lateral se agrupa por tareas y cada ruta va envuelta en `ErrorBoundary`.

<a id="mod-dashboard"></a>
### 4.1 Dashboard / Inicio

**Ruta:** `/` · **Archivo:** `src/pages/Dashboard.jsx`

**Propósito.** Vista general del negocio principal: cómo va el día, qué se vendió, qué falta reponer y qué ha cambiado últimamente.

**Qué muestra.**

- KPIs de cabecera: **vendido hoy**, **ganancia de hoy** y **productos con poco stock**.
- **Ventas de hoy**: hasta 6 ventas, con enlace "Ver N más" si hay más; si el día está cerrado muestra **"Día cerrado"**.
- **Últimos cambios** con su fecha.
- **Bajo stock de almacén** y **bajo stock de tienda** (sección colapsable).
- Con "Ver más detalles" activo: resumen de tienda (gastos y ganancia neta del mes, número de productos, valor del inventario), **productos por categoría** y KPIs de almacén.

**Acciones.**

- **Recargar** los datos: `obtener_dashboard`, `listar_movimientos`, `listar_ventas_hoy` y `obtener_dashboard_cadena`.
- **Cerrar día** (solo gerente): `cerrar_dia`. Oculta las ventas de hoy **sin borrarlas** (inserta el cierre del día de forma idempotente).
- **Borrar ventas de hoy** (solo gerente, dentro de "Ver más detalles"): `resetear_ventas_dia` con confirmación modal. Elimina las ventas completadas de hoy restaurando el stock, borra ítems, ventas y movimientos, elimina el cierre del día y deja un movimiento de tipo reset.
- Alternar **"Ver más detalles" / "Ocultar detalles"**, que revela u oculta el resumen de tienda, las categorías, los KPIs de almacén y el botón de borrado.

**Validaciones y reglas.**

- Las dos acciones destructivas están limitadas al gerente y piden confirmación.
- `cerrar_dia` requiere licencia válida; `resetear_ventas_dia` devuelve error si no hubo ventas hoy.
- Tras cerrar el día, el dashboard reporta vendido/ganancia de hoy como 0.

**Atajos.** Sin atajos propios; aplican los globales (F11, Ctrl+B).

**Impresión/PDF.** No tiene impresión propia.

**Comandos backend.** `obtener_dashboard`, `listar_movimientos`, `listar_ventas_hoy`, `obtener_dashboard_cadena`, `cerrar_dia`, `resetear_ventas_dia`.

<a id="mod-ventas"></a>
### 4.2 Ventas (POS)

**Ruta:** `/ventas` · **Archivo:** `src/pages/Ventas.jsx`

**Propósito.** Cobrar una venta: buscar productos, armar el carrito, elegir la forma de pago y confirmar, con o sin impresión del comprobante.

**Qué muestra.** Buscador de productos y filtro por categoría a la izquierda; tarjetas de producto con stock y precio; carrito a la derecha con el total; campos discretos de cliente de crédito y de vendedor; y el panel de cobro.

**Acciones.**

- **Buscar** productos por nombre y **filtrar** por categoría.
- **Tocar una tarjeta** agrega el producto al carrito; la tarjeta se marca **"En lista"** y **"Poco"** si está bajo de stock.
- En el carrito: **+ / − cantidad**, **edición manual** de la cantidad (valida stock con Enter o al salir del campo) y **quitar** ítem.
- **Vendedor opcional** con botón de fijar/desbloquear; el valor se persiste en `ventabox_dependiente_fijo`.
- **Cliente de crédito** con `datalist` de clientes, saldo pendiente y límite de crédito.
- **Formas de pago**, reveladas tras "Otra forma de pago": **Efectivo**, **Transferencia (mixto)** y **Fiado**.
  - En **mixto**: método electrónico (Transferencia, Transfermóvil, EnZona, MLC, Zelle), **QR de pago ampliable** tocando la imagen, equivalencia en moneda extranjera y comisión estimada, **referencia de pago obligatoria según el método**, casilla **"Ya recibí el pago"**.
  - En **efectivo**: campo **"¿Con cuánto paga?"** y **cambio** calculado, o aviso **"Falta dinero"**.
- **Cobrar** y **Cobrar e imprimir comprobante**.
- **Modal de comprobante** con detalle de ítems, cambio, referencia, moneda extranjera y comisión, más el botón **Imprimir**.

**Validaciones.**

- Carrito no vacío.
- Cambio insuficiente en efectivo.
- Referencia de pago y tasa faltantes cuando el método las exige.
- Límite de crédito del cliente.
- **Confirmación extra** cuando el pago es mixto.
- El backend repite las validaciones: cantidades > 0, producto existente y con stock, montos de contado no negativos que sumen el total (±0.01), crédito con cliente resuelto por id o nombre y límite respetado.

**Atajos.** **F5** recarga los datos y **Ctrl+F** enfoca el buscador.

**Impresión.** `imprimir_ticket_escpos` (ticket térmico) o `window.print()` como fallback.

**Integración.**

- Carga catálogo y configuración con: `listar_inventario_tienda`, `listar_clientes`, `get_tarjeta_codigo`, `get_transferencia_limite`, `get_qr_image`, `get_business_name`, `obtener_config_pagos`, `obtener_config_moneda`.
- Cobra con `crear_venta({ items, dependiente, modo_pago, monto_transferencia, monto_efectivo, cliente, cliente_id, metodo_pago, referencia_pago })`.
- Alinea el carrito si el inventario cambia por WiFi y escucha los eventos `lan-ventas-recibidas` y `lan-catalogo-aplicado`.

<a id="mod-credito"></a>
### 4.3 Ventas a Crédito (Fiados)

**Ruta:** `/ventas-credito` · **Archivo:** `src/pages/VentasCredito.jsx`

**Propósito.** Gestionar las ventas a crédito: ver quién debe, cobrar abonos parciales o totales, administrar clientes y ajustar créditos aún intactos.

**Qué muestra.** Lista de créditos con estado (pendiente/completada), fecha, cliente, monto restante y monto pagado. Al expandir una venta se ven sus ítems (con precio de costo y ganancia) y la tabla de abonos.

**Acciones.**

- **Cobrar**: campo de abono con botón **"Todo"**, modo **Efectivo / Transferencia / Mixto**, método electrónico, QR y referencia; llama a `cobrar_venta_credito`.
- **Recordar por WhatsApp**: abre `wa.me` con el saldo (antecede `53` a los números de 8 dígitos) mediante el plugin opener.
- **Editar crédito** (solo si no tiene abonos): cambiar cantidades o eliminar productos con `editar_venta_credito`.
- **Cancelar crédito** (solo si no tiene abonos): restaura stock y elimina la venta con `cancelar_venta_credito`.
- **Clientes**: alta, edición y baja con límite de crédito, teléfono, dirección, notas y saldo pendiente (`crear_cliente`, `editar_cliente`, `eliminar_cliente`).

**Validaciones.** El backend exige que la venta esté pendiente, que el abono sea > 0 y ≤ al restante, que el reparto efectivo/transferencia cuadre y que la edición o cancelación no tenga abonos. El abono no puede exceder el saldo.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `listar_ventas_credito`, `listar_clientes`, `cobrar_venta_credito`, `editar_venta_credito`, `cancelar_venta_credito`, `crear_cliente`, `editar_cliente`, `eliminar_cliente`, además de la configuración de pagos, moneda y QR que comparte con Ventas.

<a id="mod-caja"></a>
### 4.4 Mi Caja

**Ruta:** `/mi-caja` · **Archivo:** `src/pages/MiCaja.jsx`

**Propósito.** Resumen del dinero del día y **arqueo del turno** de caja.

**Qué muestra.**

- Filtro por fecha y dependiente con el resumen del día.
- **Arqueo de caja / Turno**: fondo, ventas en efectivo, abonos, ingresos, retiros, gastos y **efectivo esperado**.
- **KPIs del día**: recaudado, efectivo, transferencias y fiado pendiente.
- **Tarjeta rápida de conexión WiFi/caja**.
- **Desglose por persona**, **productos vendidos**, **existencias del día** (filtro "Solo vendidas" y totales), **fiados pendientes** y **ventas del día** con estado.
- Badge **"Día cerrado"** cuando corresponde.
- **Historial de cierres**: últimas 20 sesiones.

**Acciones.**

- **Abrir turno** con fondo inicial (`abrir_caja`).
- **Registrar ingreso, retiro o gasto** (`registrar_movimiento_caja`).
- **Arqueo y cierre**: conteo por denominaciones de 1000 a 1, total automático o efectivo contado manual, cálculo de la diferencia (contado − esperado) y `cerrar_caja`.
- Consultar `estado_caja`, `resumen_caja`, `existencias_dia` y `listar_sesiones_caja`.
- Alternar el filtro "Solo vendidas" en las existencias.

**Validaciones.** Un turno abierto a la vez; monto de movimientos > 0; el efectivo contado no puede ser negativo; el cierre calcula la diferencia y la guarda.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `resumen_caja`, `existencias_dia`, `estado_caja`, `listar_sesiones_caja`, `abrir_caja`, `registrar_movimiento_caja`, `cerrar_caja`.

<a id="mod-menu-venta"></a>
### 4.5 Menú Venta

**Ruta:** `/menu-venta` · **Archivo:** `src/pages/MenuVenta.jsx`

**Propósito.** Generar un **formulario imprimible A4** para registrar ventas a mano usando el catálogo de la tienda.

**Qué muestra.** Tabla con producto, stock y columnas vacías **"Entrante"**, **"Cant. Vendida"** y **"Subtotal"**. La vista previa se abre en un modal con la fecha localizada.

**Acciones.**

- Cargar el catálogo con `listar_inventario_tienda`.
- Abrir la **vista previa** del formulario.
- **Imprimir en A4** con `window.print()`.

**Validaciones.** No captura datos: es una plantilla de impresión, por lo que no valida cantidades.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Impresión del navegador/A4 (`window.print()`).

**Comandos backend.** `listar_inventario_tienda`.

<a id="mod-inv-tienda"></a>
### 4.6 Inventario Tienda

**Ruta:** `/inventario-tienda` · **Archivo:** `src/pages/InventarioTienda.jsx`

**Propósito.** Ver y ajustar lo que está a la venta en la tienda, y traer mercancía desde el Inventario General o desde un almacén.

**Qué muestra.** Buscador y filtro por categoría; tarjetas con stock, precio de venta, costo, ganancia por unidad, stock mínimo, badge de stock bajo y origen de almacén cuando aplica.

**Acciones.**

- **Traer del almacén**: elegir origen (Inventario General o un almacén), buscar producto, indicar cantidad, precio de venta y stock mínimo.
- **Agregar producto**: crea el producto y lo transfiere a la tienda en un solo paso, con las categorías existentes en un desplegable.
- **Ajustar stock**: cantidad, precio de venta y stock mínimo.
- **Imprimir/Guardar**: vista previa A4 y exportación a PDF.

**Validaciones.** Las del backend: cantidad > 0 y precio > 0 al transferir; stock suficiente en el origen; cantidad ≥ 0 y precio > 0 al ajustar; producto activo y no duplicado al crear.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista previa A4 y exportación con `exportar_pdf`.

**Comandos backend.** `listar_inventario_tienda`, `listar_almacenes`, `listar_inventario_general_disponible`, `listar_inventario_almacen`, `listar_categorias`, `crear_producto_y_transferir_a_tienda`, `transferir_a_tienda`, `transferir_desde_almacen`, `ajustar_stock_tienda`, `exportar_pdf`.

<a id="mod-inv-general"></a>
### 4.7 Inventario General

**Ruta:** `/inventario-general` · **Archivo:** `src/pages/InventarioGeneral.jsx`

**Propósito.** Administrar el catálogo maestro y las existencias globales, ya sea en el Inventario General o en un almacén concreto.

**Qué muestra.** Selector de almacén ("Inventario General" o un almacén), buscador, filtro por categoría y un toggle **"Solo con stock / Mostrando todos"** persistido en `localStorage`.

**Acciones.**

- **Alta y edición de producto**: nombre, descripción, categoría con autocompletado, precio de costo, cantidad, stock mínimo y unidad.
- **Eliminar o descontinuar** producto, con `confirm()` nativo.
- **Limpiar sin stock**: descontinúa todos los productos sin existencias (`descontinuar_sin_stock`).
- **Imprimir/PDF** con vista previa A4.

**Validaciones.** Las del backend: nombre obligatorio, precio > 0, cantidad ≥ 0 y unidad válida; se rechazan duplicados activos por nombre; el alta en almacén exige que el almacén exista y sea operable.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista previa A4 y `exportar_pdf`.

**Comandos backend.** `listar_productos`, `listar_inventario_almacen`, `listar_almacenes`, `listar_categorias`, `crear_producto`, `crear_producto_en_almacen`, `editar_producto`, `eliminar_producto`, `eliminar_producto_de_almacen`, `descontinuar_sin_stock`, `exportar_pdf`.

<a id="mod-entrantes"></a>
### 4.8 Entrantes

**Ruta:** `/entrantes` · **Archivo:** `src/pages/Entrantes.jsx`

**Propósito.** Registrar entradas de stock en el Inventario General, la Tienda, un Almacén o los Puntos de venta de Mi Cadena, ya sea en modo directo o como traslado desde un almacén.

**Qué muestra.**

- Selector de **destino**.
- Tabla del inventario del destino con buscador; al hacer clic en una fila se selecciona el producto.
- **Formulario de entrada** con: producto (picker filtrable), cantidad, precio de venta (tienda/negocio), stock mínimo (negocio), **nuevo costo opcional** y **distribuidor opcional**.
- Para puntos de venta, **Modo de entrada**: "Directa" o "Desde almacén" (eligiendo el almacén o Inventario General de origen).

**Acciones.**

- Registrar la entrada con el comando correspondiente al destino.
- **Limpiar productos sin stock** del destino.
- **Descontinuar** un producto del destino.
- Cambiar el modo de entrada (directa / desde almacén) en puntos de venta.

**Validaciones.**

- Producto y cantidad obligatorios.
- Cantidad > 0.
- Stock disponible cuando el modo es "Desde almacén".
- Precio de venta > 0 para tienda/negocio.
- El producto debe estar activo en el destino.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `listar_almacenes`, `listar_negocios`, `listar_distribuidores`, `listar_productos`, `listar_inventario_negocio`, `listar_inventario_almacen`, `listar_inventario_tienda`, `listar_inventario_general_disponible`, `entrar_producto`, `entrar_a_tienda`, `entrar_a_almacen`, `entrar_a_negocio`, `transferir_a_negocio`, `transferir_desde_almacen_a_negocio`, `eliminar_producto_de_almacen`, `eliminar_de_tienda`, `eliminar_producto_de_negocio`, `descontinuar_sin_stock_almacen`, `descontinuar_sin_stock_tienda`, `descontinuar_sin_stock_negocio`.

<a id="mod-almacenes"></a>
### 4.9 Almacenes

**Ruta:** `/almacenes` · **Archivo:** `src/pages/Almacenes.jsx`

**Propósito.** Administrar los **almacenes secundarios** con los límites del plan: cada almacén tiene su propio inventario y desde ahí se distribuye a la tienda o a los negocios.

**Qué muestra.**

- Aviso del **Plan Pro/Básico** y bloqueo por licencia.
- Lista de almacenes; los bloqueados ofrecen **"Mantener activo"**.
- Inventario del almacén con búsqueda, filtro por categoría y **"Solo con stock"** persistido.

**Acciones.**

- **Crear almacén** y **eliminar almacén** con confirmación.
- **Mantener activo** un almacén bloqueado (`activar_almacen_plan`).
- **Ingresar stock** desde el catálogo completo.
- **Nuevo producto** o **editar producto** del almacén.
- **Distribuir** a negocio principal o a un punto de venta indicando cantidad, precio de venta y stock mínimo.
- **Quitar producto** del almacén o **limpiar sin stock**.
- **Imprimir/PDF** del inventario.

**Validaciones.** Nombre obligatorio; límite de almacenes según el plan; nombre único (error amigable si se duplica); stock suficiente al distribuir; cantidad y precio positivos; licencia válida para crear.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista imprimible y `exportar_pdf`.

**Comandos backend.** `obtener_estado_licencia`, `listar_almacenes`, `listar_negocios`, `listar_inventario_almacen`, `crear_almacen`, `activar_almacen_plan`, `eliminar_almacen`, `listar_productos_para_almacen`, `entrar_a_almacen`, `listar_categorias`, `editar_producto`, `crear_producto_en_almacen`, `transferir_desde_almacen`, `transferir_desde_almacen_a_negocio`, `eliminar_producto_de_almacen`, `descontinuar_sin_stock_almacen`, `exportar_pdf`.

<a id="mod-movimientos"></a>
### 4.10 Movimientos

**Ruta:** `/movimientos` · **Archivo:** `src/pages/Movimientos.jsx`

**Propósito.** Auditoría de las operaciones que la app registra: entradas, salidas, ajustes, transferencias, ventas, mermas, ediciones y bajas.

**Qué muestra.** Últimos 500 movimientos (`listar_movimientos`) con filtro por tipo y búsqueda por descripción.

**Acciones.**

- **Deshacer** movimientos de tipo `stock_entry` o `waste` con `deshacer_movimiento({ movementId })`.
- **Imprimir/PDF** la vista.

**Validaciones.** Solo se pueden deshacer entradas de stock y mermas; para cualquier otro tipo el backend devuelve error. Al deshacer se restaura el destino (general/tienda/almacén), se revierten costo/precio previos y `price_history`, y se registra un movimiento `undo`.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista imprimible y `exportar_pdf`.

**Comandos backend.** `listar_movimientos`, `deshacer_movimiento`, `exportar_pdf`.

<a id="mod-historial"></a>
### 4.11 Historial de Ventas

**Ruta:** `/historial` · **Archivo:** `src/pages/HistorialVentas.jsx`

**Propósito.** Consultar las ventas pasadas agrupadas por día y operar sobre ellas (reimprimir, exportar, deshacer o limpiar).

**Qué muestra.** Días con su resumen (`listar_resumen_dias`). Dentro de cada día, las ventas (`listar_ventas_del_dia`) con un filtro de estado: **todos, completadas o pendientes de crédito**.

**Acciones.**

- Por **venta**: imprimir ticket térmico, exportar PDF y **deshacer venta** (solo gerente, `deshacer_venta`).
- Por **día**: imprimir resumen y exportar PDF.
- **Vista general** imprimible/PDF de todo el historial.
- **Limpiar historial completo** con confirmación: `limpiar_historial_ventas`. **No** restaura stock.

**Validaciones.** Deshacer está limitado al gerente; el backend no permite deshacer un crédito ya cobrado y avisa si no pudo restaurar algún ítem. La limpieza es irreversible y pide confirmación.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Tres niveles: ticket térmico ESC/POS por venta, resumen por día y vista general; exportación PDF por venta, por día y general. Usa `get_business_name` para el encabezado.

**Comandos backend.** `listar_resumen_dias`, `listar_ventas_del_dia`, `deshacer_venta`, `limpiar_historial_ventas`, `get_business_name`, `imprimir_ticket_escpos`, `exportar_pdf`.

<a id="mod-almanaque"></a>
### 4.12 Almanaque

**Ruta:** `/almanaque` · **Archivo:** `src/pages/Almanaque.jsx`

**Propósito.** Calendario analítico por día y por punto de venta, con resúmenes de día, de período y de 12 meses.

**Qué muestra.**

- Selector de **punto de venta**: tienda principal más los negocios.
- **Calendario mensual navegable** con puntos verdes en los días con ventas.
- **Resumen del día** con KPIs de ingresos, egresos, mermas, ganancia neta, nº de ventas, ticket promedio, efectivo y transferencia, más tablas de ventas, gastos y mermas del día.
- **Resumen por período** (Semana / Mes / Año / Personalizado) con navegación, rango personalizado, KPIs y top de productos.
- **Análisis por mes** con gráfico compuesto (ventas, egresos, ganancia neta), KPIs y tabla de 12 meses.

**Acciones.**

- Navegar el calendario y los períodos; usar flechas de día anterior/siguiente, entrada de fecha directa, **"Hoy"** y **"Ayer"**.
- Cambiar de punto de venta y de período.
- **Exportar PDF** del período y **imprimir/PDF** del día.

**Validaciones.** El rango personalizado se valida en el backend (desde ≤ hasta).

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Impresión/PDF del día y exportación PDF del período.

**Comandos backend.** `listar_negocios`, `get_business_name`, `listar_resumen_dias`, `listar_ventas_negocio`, `listar_ventas_del_dia`, `obtener_ganancia_neta_periodo`, `listar_gastos`, `listar_mermas`, `obtener_resumen_pagos_negocio`, `obtener_resumen_gastos_negocio`, `listar_gastos_negocio`, `listar_mermas_negocio`, `obtener_evolucion_mensual_negocio`, `obtener_reporte`, `exportar_pdf`.

<a id="mod-reportes"></a>
### 4.13 Reportes

**Ruta:** `/reportes` · **Archivo:** `src/pages/Reportes.jsx`

**Propósito.** Analizar qué se vendió, cuánto dejó y cómo se pagó en un período.

**Qué muestra.**

- Pestañas **Hoy / Esta Semana / Este Mes / Este Año / Personalizado**.
- Filtros por **categoría** y **almacén**; rango personalizado con botón **"Aplicar"**.
- **Tabla** de producto, unidad, cantidad vendida, total recaudado y ganancia neta; totales; gastos operativos; mermas; y **ganancia neta real**.
- **Resumen de pagos**: nº de ventas, solo efectivo, mixto/transferencia, total transferido y total en efectivo.
- **Gráficos**: evolución de ventas (barras + línea), efectivo vs transferencia (pie) y top de productos.

**Acciones.**

- Cambiar pestaña, categoría y almacén.
- Aplicar un rango personalizado.
- **Vista previa imprimible** y **exportación PDF**.

**Validaciones.** Rango personalizado válido (desde ≤ hasta), validado por el backend.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista previa imprimible y `exportar_pdf`.

**Comandos backend.** `obtener_reporte` (con `params`: período, categoría, almacén, desde, hasta), `listar_categorias`, `listar_almacenes` y `exportar_pdf`.

<a id="mod-mermas"></a>
### 4.14 Mermas

**Ruta:** `/merma` · **Archivo:** `src/pages/Merma.jsx`

**Propósito.** Registrar y auditar las pérdidas de producto (dañado, vencido, robado, etc.) y decidir si cuentan como gasto.

**Qué muestra.** Listado **paginado de 50 en 50** con `listar_mermas({ page, pageSize })` y filtro por destino.

**Acciones.**

- **Registrar Merma**: origen (Tienda o Inventario General), producto, cantidad, destino y casilla **"Incluir en cálculo de gastos"**.
- **Incluir/excluir del cálculo** una merma existente con el checkbox de cada fila (`toggle_incluir_en_calculo_merma`).
- **Imprimir/PDF** el listado.

**Validaciones.** Cantidad > 0; producto activo; stock suficiente en el origen; el valor de inclusión es 0/1.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Vista imprimible y `exportar_pdf`.

**Comandos backend.** `listar_mermas`, `registrar_merma`, `toggle_incluir_en_calculo_merma`, `listar_inventario_general_disponible`, `listar_inventario_tienda`, `exportar_pdf`.

<a id="mod-gastos"></a>
### 4.15 Gastos

**Ruta:** `/gastos` · **Archivo:** `src/pages/Gastos.jsx` + componentes `ExpenseForm`, `ExpenseTable`, `ExpenseKpis`, `ExpenseCharts`, `RecurringExpenses`

**Propósito.** Controlar los gastos operativos, las mermas y la **ganancia neta real**, incluyendo gastos recurrentes.

**Qué muestra.**

- Períodos **Hoy / Semana / Mes / Año / Personalizado**.
- Pestañas **Resumen / Detalle / Recurrentes**.
- **Resumen**: tarjetas de ventas, gastos y ganancia neta; desplegable **"Ver más números"**; salarios del período; atajo **"Ver en el detalle"**; gráficos (evolución mensual, gastos por categoría/tipo, comparativo período actual vs anterior).
- **Detalle**: tabla de gastos **y mermas** con filtros, orden por columnas, paginación de 25 y totales.
- **Recurrentes**: plantillas mensuales/trimestrales/anuales, generación de un mes y borrado.

**Acciones.**

- Crear y editar gastos con `ExpenseForm`: tipo **puntual o recurrente**, categoría, descripción, monto, fecha, frecuencia y fecha fin.
- Generar los gastos recurrentes de un mes.
- Eliminar plantillas recurrentes.
- Marcar un gasto o una merma como incluido/excluido del cálculo.
- Consultar los KPIs de ganancia y margen.

**Validaciones.** Monto > 0; categoría de hasta 60 caracteres; fechas válidas; frecuencia válida para recurrentes; el backend evita duplicados al generar el mes por categoría + fecha + descripción + monto.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `listar_gastos`, `listar_mermas`, `obtener_ganancia_neta_periodo` (período actual y anterior), `obtener_evolucion_mensual`, `obtener_resumen_gastos`, `resumen_salarios`, `crear_gasto`, `editar_gasto`, `eliminar_gasto`, `toggle_incluir_en_calculo_gasto`, `toggle_incluir_en_calculo_merma`, `obtener_gastos_recurrentes_activos`, `generar_gastos_recurrentes_mes`.

<a id="mod-cadena"></a>
### 4.16 Mi Cadena

**Ruta:** `/cadena` · **Archivo:** `src/pages/MiCadena.jsx`

**Propósito.** Consolidado y analítica global de todos los negocios de la cadena.

**Qué muestra.**

- **KPIs consolidados**: ventas de hoy, ganancia de hoy, gastos del mes, ganancia neta del mes y valor del inventario.
- **Analítica Global**: período Hoy / Semana / Mes / Año / Personalizado, checkbox **"Incluir principal"** y rango personalizado.
- **Tarjeta colapsable del negocio principal** con ventas, ganancia neta/bruta, gastos y efectivo/transferencia.
- Distintivos **"Negocio más próspero"** y **"Negocio con más ventas"**.
- **Gráficos de cadena**: flujo de caja, ventas/ganancia por negocio, efectivo vs transferencia y gastos por categoría (`CadenaCharts`).
- **Panel de Puntos de venta por WiFi** (`WifiPuntos`).

**Acciones.**

- Cambiar período, rango e inclusión del negocio principal.
- Expandir/colapsar la tarjeta del principal.
- Consultar los gráficos y el panel WiFi.

**Validaciones.** El rango personalizado debe ser válido; el backend acepta el flag `incluir_principal`.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `obtener_dashboard_cadena`, `obtener_analitica_cadena`, `listar_negocios`.

<a id="mod-negocios"></a>
### 4.17 Negocios

**Ruta:** `/negocios` · **Archivo:** `src/pages/Negocios.jsx`

**Propósito.** Administrar los negocios/puntos de venta de la cadena y entrar a operar cada uno.

**Qué muestra.**

- **Tarjetas por negocio** con ventas y ganancia de hoy, gastos y ganancia neta del mes, valor del inventario y bajo stock.
- Secciones colapsables del negocio principal y del resto.
- Límite del Plan Básico visible.
- Panel de puntos WiFi.

**Acciones.**

- **Operar negocio**: navega a `/cadena/:id`, o a `/ventas` si es el principal.
- **Crear/editar negocio** con nombre y descripción.
- **Eliminar negocio** con confirmación.
- **"Mantener activo"** en negocios bloqueados por plan.
- **Nuevo Negocio** (deshabilitado si se alcanzó el límite del Plan Básico).

**Validaciones.** Nombre obligatorio; se rechazan duplicados con un mensaje amigable; crear negocios requiere plan Pro; el límite del plan se respeta sin borrar datos existentes.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `obtener_dashboard_cadena`, `listar_negocios`, `obtener_estado_licencia`, `crear_negocio`, `editar_negocio`, `eliminar_negocio`, `activar_negocio_plan`.

<a id="mod-negocio-detalle"></a>
### 4.18 Negocio Detalle

**Ruta:** `/cadena/:negocioId` · **Archivo:** `src/pages/NegocioDetalle.jsx`

**Propósito.** Operar un punto de venta completo desde una sola pantalla con **6 pestañas**. Si el negocio no existe o está bloqueado, un guard redirige a `/cadena`.

**Pestañas y funciones.**

1. **Inventario.** Tarjetas con stock, mínimo, precio de venta/costo y badge. **Reabastecer** desde Inventario General, Tienda principal, Almacén o **Mixto** (general + tienda con desglose), validando disponibilidad. La transferencia usa la familia de comandos de negocio (`transferir_a_negocio` para general/tienda/mixto y `transferir_desde_almacen_a_negocio` para almacén).
2. **Ventas.** Buscador y carrito con cantidades; dependiente y notas opcionales; modo **Efectivo / Transferencia / Mixto** con el tope de transferencia configurable del negocio; se registra con `registrar_venta_negocio`. Debajo, **historial del período** (día o mes) agrupado por día con resumen de pagos, impresión/PDF por venta y por día, edición de dependiente/notas (`editar_venta_negocio`) y deshacer venta (`deshacer_venta_negocio`).
3. **Gastos.** Filtro por mes, total, alta (`registrar_gasto_negocio`) y eliminación (`eliminar_gasto_negocio`).
4. **Mermas.** Filtro por mes, total, registro con descuento de stock y gasto automático (`registrar_merma_negocio`), y eliminación con restauración de stock (`eliminar_merma_negocio`).
5. **Resumen.** KPIs de ventas/ganancia de hoy, gastos y ganancia neta del mes, valor del inventario a costo y a venta, ganancias potenciales, productos y bajo stock; tabla resumen; pagos del período; gráficos (`NegocioCharts`) y top de productos (`NegocioTopProductos`).
6. **Configuración.** Límite de transferencia por venta (`obtener_config_negocio` / `guardar_config_negocio`; 0 = sin límite).

**Acciones adicionales.** Registrar/eliminar gastos y mermas, editar metadatos de ventas, deshacer ventas, reabastecer el inventario y configurar el tope de transferencia.

**Validaciones.**

- Carrito no vacío y stock suficiente en el punto de venta.
- El límite de transferencia del negocio se aplica a las ventas.
- Cantidad > 0 y categoría obligatoria en gastos; cantidad > 0 y stock suficiente en mermas.
- Límite de transferencia ≥ 0.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** Impresión A4 y ticket térmico; exportaciones PDF por resumen, por venta y por día. La edición de una venta solo permite metadatos.

**Comandos backend.** `listar_inventario_negocio`, `transferir_a_negocio`, `transferir_desde_almacen_a_negocio`, `registrar_venta_negocio`, `listar_ventas_negocio`, `editar_venta_negocio`, `deshacer_venta_negocio`, `registrar_gasto_negocio`, `listar_gastos_negocio`, `eliminar_gasto_negocio`, `registrar_merma_negocio`, `listar_mermas_negocio`, `eliminar_merma_negocio`, `obtener_resumen_pagos_negocio`, `obtener_resumen_gastos_negocio`, `obtener_evolucion_mensual_negocio`, `obtener_top_productos_negocio`, `obtener_config_negocio`, `guardar_config_negocio`, `exportar_pdf`.

<a id="mod-empleados"></a>
### 4.19 Empleados

**Ruta:** `/empleados` · **Archivo:** `src/pages/Empleados.jsx`

**Propósito.** Administrar la plantilla y generar los salarios del mes como gastos.

**Qué muestra.**

- KPIs de **salarios generados del mes**, empleados activos con nómina mensual y el **mes seleccionado**.
- Selector de mes.
- **Plantilla en tarjetas**: activo/inactivo, salario y frecuencia, negocio asignado, con acciones de editar y dar de baja.
- **Tabla de salarios del mes**.

**Acciones.**

- **Alta/edición** de empleado: nombre, puesto, salario, frecuencia (mensual/trimestral/anual), fecha de ingreso y lugar de trabajo.
- **Generar salarios del mes** con confirmación; no duplica los ya existentes.
- **Dar de baja** conservando el historial.

**Validaciones.** Nombre de 2 a 60 caracteres; salario > 0; frecuencia válida; fecha válida; negocio válido y no bloqueado; se rechaza un duplicado activo. La generación es idempotente por empleado + mes y respeta la frecuencia y la fecha de ingreso.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `listar_empleados`, `listar_negocios`, `listar_salarios_periodo`, `resumen_salarios`, `crear_empleado`, `editar_empleado`, `eliminar_empleado`, `generar_salarios_mes`.

<a id="mod-distribuidores"></a>
### 4.20 Distribuidores

**Ruta:** `/distribuidores` · **Archivo:** `src/pages/Distribuidores.jsx`

**Propósito.** Gestionar proveedores, sus precios de costo, las compras y su análisis.

**Qué muestra.**

- Chips de distribuidores.
- Tres pestañas:
  - **Catálogo**: productos y precios de costo del distribuidor.
  - **Análisis**: KPIs de lo más comprado por monto, lo más frecuente y el total comprado; ranking con ticket promedio y última compra.
  - **Historial**: compras del período.
- Filtros de rango de fechas y presets **"Este mes"** / **"Este año"**.

**Acciones.**

- **Crear/editar distribuidor** (nombre, contacto, teléfono, notas).
- **Registrar compra** multi-producto: fecha, factura, notas, filas de producto/cantidad/costo y total estimado.
- **Dar de baja** un distribuidor conservando catálogo e historial.

**Validaciones.** Nombre de 2 a 60; textos de hasta 120; duplicado activo rechazado; la compra se guarda en una transacción. Una compra **no mueve stock**: solo registra la compra y actualiza el último costo del distribuidor.

**Atajos.** Sin atajos propios.

**Impresión/PDF.** No se documenta impresión en esta pantalla.

**Comandos backend.** `listar_distribuidores`, `catalogo_distribuidor`, `ranking_distribuidores`, `historial_compras`, `listar_productos`, `crear_distribuidor`, `editar_distribuidor`, `eliminar_distribuidor`, `registrar_compra`.

<a id="mod-configuracion"></a>
### 4.21 Configuración

**Ruta:** `/configuracion` · **Archivo:** `src/pages/Configuracion.jsx` + `src/pages/configuracion/`

**Propósito.** Centralizar los ajustes de la app en **13 subsecciones agrupadas en 7 secciones colapsables**: Apariencia; Mi negocio (nombre e Impresión); Personas y acceso; Caja y cobro (Banco, Pagos y moneda, Ponderación); WiFi y conexión (WiFi, Sync); Copias y respaldo (Backup, Importación); y Avanzado (Atajos, Licencia). El control de **envío automático** de WiFi se documenta aparte (4.21.9) por su extensión, aunque forma parte de la sección WiFi.

<a id="cfg-apariencia"></a>
#### 4.21.1 Apariencia (`ThemeSection`)

- **9 temas**: Azul clásico, Violeta, Esmeralda, Ámbar, Rosa, Cian, Rojo, Grafito y Claro.
- Colores **personalizados** de color principal y de fondo.
- Se aplica **al instante** y se guarda en `localStorage` (`ventabox_tema`); al arrancar, `inicializarTema()` lo aplica antes de renderizar.

<a id="cfg-negocio"></a>
#### 4.21.2 Mi negocio (`NegocioSection`)

- Nombre del negocio que aparece en facturas y tickets. **Solo gerente**.
- Comandos: `get_business_name`, `set_business_name`.
- Validación del backend: no vacío y máximo 60 caracteres. Valor por defecto: "VentaBox Inventario".

<a id="cfg-impresion"></a>
#### 4.21.3 Impresión (`PrintSection`)

- **Ancho de papel térmico 58/80 mm** con guardado automático (`vb_ticket_width` y `print_width` en `app_config`).
- **Previsualización fiel del ticket ESC/POS**.
- **Logo del ticket** PNG/JPG de máximo 2 MB.
- **Probar impresora**.
- **Impresora Bluetooth** en Android.
- **Impresora WiFi** con IP y puerto ESC/POS.
- Comandos: `get_print_width`, `set_print_width`, `get_ticket_logo`, `set_ticket_logo`, `probar_impresora_escpos`, `ble_listar_impresoras`, `get_ticket_printer`, `set_ticket_printer_bt`, `set_ticket_printer`.
- Validaciones: ancho solo 58 u 80; el logo debe ser una imagen decodificable en data URL/base64 de ≤ 2 MB (vacío lo borra); puerto entre 1 y 65535 (9100 por defecto); Bluetooth con formato de MAC `AA:BB:…` y solo en Android.

<a id="cfg-usuarios"></a>
#### 4.21.4 Personas y acceso (`UsuariosSection`)

- **CRUD de usuarios**: el gerente tiene acceso total.
- **Lista dual de secciones permitidas** para dependientes.
- **PIN opcional**: crearlo, cambiarlo o retirarlo.
- **Activar/desactivar** usuarios (solo gerente).
- Comandos: `listar_usuarios`, `crear_usuario`, `editar_usuario`, `establecer_pin_usuario`, `eliminar_usuario`, `obtener_permisos_usuario`, `guardar_permisos_usuario`.
- La **contraseña global legacy** se expone a través del contexto de autenticación (`get_password_enabled`, `set_password_enabled`, `has_password`, `set_password`, `verify_password`).
- Validaciones: nombre de 2 a 40; PIN de 4 a 32; siempre debe quedar al menos un gerente activo; solo se aceptan las 20 secciones conocidas; el gerente conserva todas.

<a id="cfg-banco"></a>
#### 4.21.5 Caja y cobro: Banco (`BankSection`)

- **Número de tarjeta** y **límite de transferencia**.
- **Subir, cambiar o eliminar** la imagen del QR de pago.
- Las operaciones sensibles piden **confirmación con el PIN del gerente**.
- Comandos: `get_tarjeta_codigo`, `set_tarjeta_codigo`, `get_transferencia_limite`, `set_transferencia_limite`, `save_qr_image`, `get_qr_image`, `delete_qr_image`, `verificar_pin_usuario`.
- Validaciones: tarjeta no vacía; límite no negativo (1500 por defecto); la imagen QR se acepta por firma PNG/JPG/GIF/WEBP.

<a id="cfg-pagos"></a>
#### 4.21.6 Caja y cobro: Pagos y moneda (`PagosMonedaSection`)

- **Comisiones por método**: Transferencia, Transfermóvil, EnZona, MLC y Zelle.
- **Moneda base**: CUP, USD, MLC o EUR, y **tasas** de USD, MLC y EUR.
- Comandos: `obtener_config_pagos`, `guardar_config_pagos`, `obtener_config_moneda`, `guardar_config_moneda`.
- Validaciones: comisión entre 0 y 100, finita y redondeada a 2 decimales; moneda base dentro del conjunto; tasas entre 0 y 1 000 000 000 con 6 decimales. La moneda base por defecto es CUP.

<a id="cfg-ponderacion"></a>
#### 4.21.7 Caja y cobro: Ponderación (`PonderacionSection`)

- **Activar el costo promedio móvil** y **recalcular costos desde el historial**.
- Comandos: `get_ponderar_costo`, `set_ponderar_costo`, `recalcular_costos_ponderados` (y `historial_costos`, sin uso en la UI actual).
- Validación: el recálculo exige que la ponderación esté activa; devuelve cuántos productos se actualizaron y cuántos no tenían historial.

<a id="cfg-wifi"></a>
#### 4.21.8 WiFi y conexión: WiFi (`WifiSection`)

- Modo **"Recibir en computadora"** o **"Enviar desde teléfono"**.
- **Iniciar/detener el servidor LAN**.
- **IP, puerto y PIN** del servidor, y **QR de conexión** con el formato `ventabox-wifi|ip|puerto|pin`.
- **Dispositivos detectados**.
- **Envío de ventas pendientes**.
- **Sincronización de catálogo**.
- **Descubrimiento UDP** de la PC.
- **Guardar servidor**.
- Comandos: `lan_servidor_estado`, `lan_servidor_iniciar`, `lan_servidor_detener`, `lan_obtener_servidor`, `lan_guardar_servidor`, `lan_probar_conexion`, `lan_ventas_pendientes`, `lan_enviar_ventas`, `lan_sincronizar_catalogo`, `lan_descubrir_servidor`, `lan_dispositivos_conectados`, `lan_listar_puntos`, `lan_asignar_punto`, `activar_wifi_punto_plan`, `lan_eliminar_punto`.
- El hook `useLanWifi` mantiene el estado del servidor, pendientes, destino, conexión, envío automático y dispositivos, y escucha los eventos LAN.

<a id="cfg-wifi-auto"></a>
#### 4.21.9 WiFi y conexión: envío automático (`WifiAutoControls`)

- Control dentro de la sección WiFi que permite **enviar automáticamente al conectar** o **cada 1, 5, 10, 15, 30 o 60 minutos**.
- Muestra el estado **WiFi conectado / en espera**.
- Comandos: `lan_obtener_auto`, `lan_guardar_auto` (el backend acepta intervalos de 1 a 1440 minutos, 5 por defecto), además de `lan_ventas_pendientes` y `lan_enviar_ventas` que dispara el hook.
- Evento asociado: `lan-envio-auto`.

<a id="cfg-sync"></a>
#### 4.21.10 WiFi y conexión: Sync (`SyncSection`)

- **Supabase**: URL y service key.
- **Activar/desactivar** la sincronización.
- **Intervalo**: 1, 5, 15, 30 o 60 minutos.
- **"Sincronizar ahora"**.
- **Estado del último sync**.
- **Limpieza del historial** en nube y app, por día, mes o todo.
- **PIN de consulta del celular** y **URL del panel web con QR**.
- Comandos: `sync_status`, `sync_configure`, `sync_set_enabled`, `sync_set_interval`, `sync_now`, `sync_limpiar_historial`, `get_panel_url`, `set_panel_url`, `remote_set_pin`.
- Validaciones: URL y clave obligatorias; HTTPS salvo localhost; se prueba una conexión real a `products`; intervalo entre 30 y 3600 segundos; PIN de consulta de al menos 4 dígitos numéricos; URL del panel vacía, HTTPS o HTTP en localhost.

<a id="cfg-backup"></a>
#### 4.21.11 Copias y respaldo: Backup (`BackupSection`)

- **Respaldo manual** (`crear_respaldo`).
- **Restauración** (`restaurar_respaldo`).
- **Respaldo automático configurable**: activo, cada N horas y copias a conservar.
- **"Respaldar ahora"**.
- **Lista de respaldos** con acciones de restaurar y eliminar.
- Comandos: `crear_respaldo`, `restaurar_respaldo`, `obtener_config_respaldo_auto`, `guardar_config_respaldo_auto`, `crear_respaldo_auto_ahora`, `listar_respaldos_auto`, `eliminar_respaldo_auto`, `restaurar_respaldo_auto`.
- Validaciones: intervalo de 1 a 168 horas y retención de 1 a 60; restaurar valida que el archivo no sea la BD viva, pasa `quick_check`, exige las tablas esenciales, guarda una copia previa y migra después.

<a id="cfg-import"></a>
#### 4.21.12 Copias y respaldo: Importación (`ImportSection`)

- Importación de **CSV, Excel u ODS** hacia **Inventario General** o **Tienda**, con las columnas requeridas y un resultado con los errores por fila.
- Comando: `importar_productos`.
- Validaciones: para general se exigen `nombre`, `precio_unitario` y `cantidad`; para tienda también `precio_venta`. Cada fila se valida con un savepoint; los errores se acumulan; si todas las filas fallan, se hace rollback completo.

<a id="cfg-atajos"></a>
#### 4.21.13 Avanzado: Atajos (`ShortcutsSection`)

- Referencia de atajos: **F5** (recargar), **Ctrl+F** (buscar) y **F11** (pantalla completa). El sidebar además responde a **Ctrl+B** (ver 5.2).

<a id="cfg-licencia"></a>
#### 4.21.14 Avanzado: Licencia (`LicenseSection`)

- **Estado, plan y días restantes** de la licencia.
- **Cajas extra** y **bloqueos por licencia**.
- **Errores registrados** (`errores.log`).
- **Fingerprint con QR**.
- **Renovar licencia** y **prueba de 7 días**.
- Comandos: `obtener_estado_licencia`, `estado_cajas`, `obtener_fingerprint`, `activar_licencia`, `generar_licencia_demo`, `obtener_errores_recientes`.

<a id="transversales"></a>
## 5. Funciones transversales

<a id="tx-navegacion"></a>
### 5.1 Navegación

- **Shell autenticado**: `UserGate` si no hay sesión; si la hay, una tabla central de rutas con la sección requerida, filtrada por `puedeVer()`, y el catálogo de secciones en `src/utils/permisos.js`.
- **Sidebar agrupado por tareas**: Inicio, Inventario, Dinero, Cadena y Ajustes. Filtra por permisos y por el **"modo fácil"**, tiene **grupos plegables** cuyo estado se persiste en `ventabox_nav_grupos`, un toggle de **"Modo fácil"** (persistido en `ventabox_menu_simple`, activo por defecto) y un **indicador de sincronización Supabase** que consulta `sync_status` cada 30 s.
- En el pie del sidebar: cambio de usuario, selector de idioma y la versión **v2.0.0**.
- **Responsive real**: el sidebar es fijo en escritorio y **drawer** por debajo de 1024 px (móvil/tablet). Los inputs usan 16 px en esas resoluciones.
- **Ctrl+B** oculta/muestra el sidebar y lo recuerda en `ventabox_sidebar_oculto`.
- Cada ruta y la app completa van envueltas en `ErrorBoundary`.
- No hay gestor de estado global tipo Redux: `AuthContext`, `LanguageProvider` y `ToastProvider` cubren el estado compartido, y cada pantalla refresca invocando al backend.

<a id="tx-atajos"></a>
### 5.2 Atajos de teclado

| Atajo | Efecto |
| --- | --- |
| **F5** | Recargar los datos de la pantalla actual (donde la página lo define). |
| **Ctrl+F** | Enfocar el buscador de la pantalla (donde la página lo define). |
| **Ctrl+N** | El hook `useKeyboardShortcuts` lo soporta, pero ninguna pantalla de `src/` lo registra hoy. |
| **F11** | Pantalla completa (el hook exporta `toggleFullscreen` y el capability `core:window:allow-set-fullscreen` está habilitado). |
| **Ctrl+B** | Ocultar/mostrar el sidebar. |
| **Enter** | Confirmar el PIN en el login de usuario. |

El hook `useKeyboardShortcuts` permite registrar atajos por página; Ventas usa F5 y Ctrl+F.

<a id="tx-temas"></a>
### 5.3 Temas

- **9 presets**: Azul clásico, Violeta, Esmeralda, Ámbar, Rosa, Cian, Rojo, Grafito y Claro.
- **Personalización**: color principal y color de fondo propios.
- El cambio se aplica de inmediato y se guarda en `localStorage` (`ventabox_tema`); al arrancar se aplica antes del primer render.

<a id="tx-idiomas"></a>
### 5.4 Idiomas

- Idiomas: **ES** (fuente), **EN** y **PT**.
- Diccionarios en `src/i18n/translations.js`, con más de **1300 claves por idioma**.
- `t(clave, params)` busca la clave literal y sustituye `{param}`; `tr(msg)` traduce los mensajes dinámicos construidos en Rust.
- Locale de fechas: `es-MX`, `en-US` y `pt-BR`.
- Persistencia en `ventabox_lang`; el idioma se cambia en el login y en el pie del sidebar.

<a id="tx-usuarios"></a>
### 5.5 Usuarios y permisos

- **`AuthContext`** expone: `usuario`, `secciones`, `autenticado`, `loading`, `usuarioTienePin` y compatibilidad legacy (`passwordEnabled` / `tienePassword`); funciones `puedeVer(seccion)`, `iniciarSesion`, `cerrarSesion`, `setModo` (que envuelve a `cambiarModo`), `verificarPassword` y `verificarPinActual`; y el modo **"gerente"/"dependiente"**.
- `puedeVer` da acceso total si `secciones === null` o si el usuario es gerente.
- Al arrancar obtiene usuarios, `get_password_enabled` y `has_password`.
- Casos automáticos: sin usuarios → acceso total temporal; sin PINs y contraseña global desactivada → entra como gerente; si el backend falla → sesión cerrada.
- **PIN con bcrypt** (4 a 32 caracteres) y **permisos por sección**; los gerentes no se pueden restringir y no se permite quedarse sin gerente activo.
- La **contraseña global legacy** convive con el sistema de usuarios (hash SHA-256 migrado a bcrypt al verificar).

<a id="tx-toasts"></a>
### 5.6 Notificaciones toast

`ToastProvider` mantiene una cola de notificaciones **success / error / warning / info**, con duración configurable (**4 s por defecto**), autocierre y botón de cierre.

<a id="tx-impresion"></a>
### 5.7 Impresión térmica ESC/POS

- **Comandos**: reset `ESC @`, negrita `ESC E`, doble ancho `GS !`, imagen raster `GS v 0` y corte parcial `GS V 66 0`.
- **Anchos**: 58 mm = 32 columnas / 384 puntos; 80 mm = 48 columnas / 576 puntos.
- **Logo**: data URL/base64 → imagen → escala → dithering Floyd-Steinberg a 1 bit, con altura máxima de 128 puntos.
- **Transporte**: Bluetooth si hay dirección MAC y el puente nativo está disponible (solo Android); si no, TCP al puerto **9100** con **timeout de 4 s**. En escritorio, el plugin propio `impresora_bt` no tiene puente.
- **Configuración** en `app_config`: `ticket_printer_ip`, `ticket_printer_port`, `ticket_printer_bt`, `ticket_printer_bt_nombre`, `print_width` y `ticket_logo`.
- El ticket incluye logo opcional, ítems, total, pagos, referencia, comisión, moneda extranjera y cambio.
- Hay fallback al diálogo de impresión del sistema (`window.print()`) cuando corresponde.

<a id="tx-pdf"></a>
### 5.8 Exportación PDF

- `generate_pdf` produce **A4 (595 × 842 pt, márgenes de 50)** con Helvetica, cabecera repetida en cada página, ajuste de texto por columna, paginación, pie y **"Página X de Y"**.
- Estructura de columnas: `PdfColumn { header, align, width }`.
- `exportar_pdf` pide el destino con diálogo, **valida `%PDF`**, escribe con el plugin fs (soporta URI en Android) y devuelve la ruta o el nombre.
- Lo usan Reportes, Movimientos, Historial, Almanaque, Merma, Almacenes, Inventario General/Tienda, NegocioDetalle y MiCaja (Existencias del día).
- **No existe exportación CSV en el backend**: además de `exportar_pdf`, `exportar_excel` genera un XLSX real con el mismo payload (`title`, `subtitle`, `columns`, `rows`, `footer`), y el frontend ofrece PDF y Excel en los mismos puntos de exportación (la importación sí acepta CSV/Excel/ODS).

<a id="tx-respaldos"></a>
### 5.9 Respaldos manuales y automáticos

- Los respaldos se crean con **`VACUUM INTO`** a un archivo temporal y reemplazo atómico; en Android se usa el plugin fs.
- **Automáticos**: `backup_auto_activo`, `backup_auto_intervalo_horas`, `backup_auto_retencion` y `backup_auto_ultimo_ts` (intervalo 1-168 h, retención 1-60). Un hilo revisa cada 60 s.
- **Restauración**: valida que el archivo no sea la BD viva, ejecuta `quick_check` y exige las tablas esenciales; guarda una copia de seguridad previa; restaura con la API de backup de SQLite conservando `app_config`; reinicializa y migra; y dispara la sincronización si está activa.
- La lista de respaldos automáticos (`respaldo_auto_*.db`) se muestra del más reciente al más antiguo, y se pueden restaurar o eliminar.

<a id="tx-importacion"></a>
### 5.10 Importación CSV/Excel/ODS

- `importar_productos` acepta **CSV, XLSX, ODS y XLS**, detectando el formato por **firma** (ZIP/OLE) y no por extensión.
- Lee el archivo o URI, exige `nombre`, `precio_unitario`, `cantidad` y, para Tienda, `precio_venta`.
- Corre en **transacción** con snapshot y **savepoint por fila**; crea producto, stock de tienda cuando aplica y movimiento; acumula los errores de cada fila.
- Devuelve `ImportResult { imported, errors }`; si todas las filas fallan, hace rollback.

<a id="tx-sync"></a>
### 5.11 Sincronización con Supabase

- Es una **subida periódica de la BD local a Supabase**, un **espejo de solo lectura** para el panel. **No hay descarga** de datos de la nube hacia la app.
- **Upsert** de `products`, `movements`, `sales`, `sale_items`, `day_closures`, `warehouses` y `waste`.
- **Reemplazo completo** de `store_inventory` y `warehouse_inventory`: primero upsert y luego se borran en la nube los ids que ya no existen localmente.
- **Tombstones** para `sale_items`, `sales`, `movements`, `waste` y `day_closures`.
- **Planificador** en un hilo propio que revisa cada **30 s** si toca sincronizar; también se ejecuta manualmente (`sync_now`), al activar, tras restaurar un respaldo y al guardar la configuración.
- **Transporte**: PostgREST con cabeceras `apikey` y `Bearer service_key`. La URL y la clave viven en `app_config`. La configuración se verifica con `GET /rest/v1/products?select=id&limit=1` y el DNS tiene timeout de 10 s.
- **Conflictos**: no hay merge bidireccional; upsert con `on_conflict=id` (o `fecha` en `day_closures`) y `resolution=merge-duplicates`. Gana la última escritura; los borrados se aplican después de los upserts.
- **Estado**: `SyncStatus { last_sync, last_error, synced_rows, last_ok }`, expuesto por `sync_status`. `sync_state.last_sync` en la nube solo se marca si todo fue bien.
- **Limpieza del historial**: `sync_limpiar_historial` limpia primero en la nube y luego en local el rango `[desde, hasta)`.
- La carpeta `supabase/` contiene `migration.sql` (tablas espejo, `sync_state`, `consulta_pin`, `consulta_sessions`, índices y RLS activado), la Edge Function `functions/consulta/index.ts`, `config.toml` (`verify_jwt=false`), `reset.sql` y el README.

<a id="tx-lan"></a>
### 5.12 Ventas por WiFi/LAN

**Servidor (PC o dispositivo que recibe).**

- `lan_servidor_iniciar` abre TCP en `0.0.0.0:14551` o en un puerto libre, genera un **PIN de 6 dígitos**, lanza los hilos HTTP y de descubrimiento UDP, y es idempotente. `lan_servidor_detener` lo apaga.
- HTTP propio sobre TCP, protegido por PIN en la cabecera `X-VB-Pin`, con endpoints:
  - `POST /api/ping` → identidad del negocio, versión, punto y flags de bloqueo.
  - `POST /api/ventas` → importa un lote con idempotencia por `wifi_imports(origen, folio)` o `wifi_imports_negocio`.
  - `POST /api/catalogo` → foto del inventario/configuración para el teléfono.
- **Descubrimiento UDP** en el puerto 14552 con la sonda `ventabox-descubrir`.
- Límites de seguridad: cuerpo de 8 MB y cabecera de 64 KB.

**Cliente (teléfono).**

- `lan_guardar_servidor`/`lan_obtener_servidor` guardan IP, puerto y PIN; `lan_probar_conexion` valida contra `/api/ping`.
- `lan_ventas_pendientes` lista las ventas con `subida_lan=0`; `lan_enviar_ventas` marca como enviadas solo las confirmadas y devuelve enviadas, fallidas, ya importadas y detalles.
- `lan_sincronizar_catalogo` primero empuja pendientes y luego descarga `/api/catalogo`, aplicándolo en una transacción (crea, actualiza, reactiva, desactiva y ajusta stock) y emite `lan-catalogo-aplicado`.
- `lan_descubrir_servidor` busca la PC por UDP y devuelve `{ip, puerto, pin, negocio}`.

**Cola y envío automático.** Las ventas hechas en Android se guardan con `subida_lan=0` y las de escritorio con `subida_lan=1`. El hilo de envío automático y `lan_obtener_auto`/`lan_guardar_auto` permiten enviar al conectar o cada cierto intervalo.

**Puntos y cajas.** `wifi_puntos` guarda los dispositivos vistos; `lan_listar_puntos` y `lan_dispositivos_conectados` los muestran (puntos persistentes más dispositivos de la sesión, con flags de bloqueo y en línea). `lan_asignar_punto` valida el negocio destino, exige cupo si el dispositivo es nuevo y asigna negocio/alias; `activar_wifi_punto_plan` ("Mantener activa") desbloquea un punto intercambiándolo con la caja activa más antigua si el cupo está lleno; `lan_eliminar_punto` lo borra.

**Eventos LAN**: `lan-dispositivo-conectado`, `lan-ventas-recibidas`, `lan-catalogo-aplicado`, `lan-punto-asignado`, `lan-conexion-cambiada`, `lan-servidor-encontrado`, `lan-envio-auto`.

<a id="tx-licencias"></a>
### 5.13 Licencias y planes

- **Licencia**: JSON `.lic` con `data` + `signature` (Ed25519 en base64). La firma cubre la serialización compacta de `data`; la clave pública de producción está embebida.
- **Validación**: firma Ed25519 → la huella del equipo coincide con **alguna** de las candidatas → fechas → `emitida <= expira` → no vencida contra la fecha local. Los errores son tipados (`ArchivoNoEncontrado`, `FormatoInvalido`, `FirmaInvalida`, `FingerprintNoCoincide`, `Expirada`, …).
- **Huellas candidatas**: Windows (CIM/WMIC/vol/hostname), Linux (machine-id, DMI, id persistente), macOS (diskutil/serial), Android (UUID persistido).
- **Anti-rollback**: se guarda la fecha máxima vista en `.license_state`; retroceder más de 7 días bloquea salvo que el reloj se haya reiniciado. `reiniciar_reloj` reancla al activar licencia o demo. La validación se cachea 60 s.
- **Demo**: 7 días, una vez por equipo, con hash SHA-256 atado a fingerprint + fechas + sal y marca `.demo_usada`.
- **LicenseGuard**: las escrituras sensibles llaman a `LicenseGuard::validar()`; no todas lo hacen (ver E.10). Los errores se deduplican en el log una vez por hora.
- **Planes**: Básico/Demo permite 1 negocio extra y 1 almacén extra; Pro no tiene esos límites. Las **cajas WiFi** usan `cajas_extra` firmado (`None` = legacy sin límite; `Some(n)` = PC + (n+1) móviles, es decir, n móviles extra).
- **Dos bloqueos independientes**: `bloqueado` (plan/negocio) y `bloqueado_licencia` (cupo). Códigos: `CAJAS_LIMITE`, `CAJA_BLOQUEADA_LICENCIA`, `WIFI_BLOQUEADO`.
- Las **funciones de escritura** (crear productos, ventas, almacenes, negocios, cierre de día, etc.) pasan por el guard de licencia.
- **Herramientas**: la CLI Node `license-cli/index.mjs` genera claves (`generar-claves` → `private_key.txt` y `public_key.txt`) y licencias (`generar --cliente … --fingerprint … [--dias 365] [--plan basico|pro] [--cajas-extra 0] --salida …`). La app **"VentaBox Licencias"** (`license-cli/mobile`, Tauri v2) firma licencias desde el móvil: clave privada cifrada con Argon2id (PIN) + XChaCha20-Poly1305 en `clave.json`, historial local de hasta 2000 elementos y 10 comandos (`estado_clave`, `importar_clave`, `desbloquear`, `bloquear`, `cambiar_pin`, `borrar_clave`, `crear_licencia`, `validar_licencia`, `listar_historial`, `borrar_historial`).

<a id="tx-ponderacion"></a>
### 5.14 Ponderación de costos

- Costo promedio móvil opcional (`get_ponderar_costo` / `set_ponderar_costo`).
- Al entrar stock se calcula el costo ponderado **antes** de sumar la nueva cantidad; al editar el costo de un producto se registra una observación en `price_history` y se aplica la ponderación si está activa.
- `recalcular_costos_ponderados` exige la ponderación activa y aplica el último costo promedio a los productos activos con historial. `historial_costos` expone las últimas 50 observaciones (sin uso en la UI actual).

<a id="tx-redondeo"></a>
### 5.15 Redondeo a 2 decimales

Los importes monetarios (precios de costo y venta, comisiones, totales) se normalizan a **2 decimales** en el backend; las comisiones y los precios se redondean al guardarse, y las tasas de moneda conservan 6 decimales. La UI muestra los valores con el formato de moneda del idioma.

<a id="tx-errores"></a>
### 5.16 Registro de errores

- Los errores se escriben en **`errores.log`** con el prefijo `APP/<origen>` (`registrar_error_app`).
- El archivo rota a `.1` al llegar a **512 KB**.
- `obtener_errores_recientes` devuelve las últimas líneas (30 por defecto, máximo 200).
- `ErrorBoundary` captura los crashes del frontend y los registra; también lo hacen el fallo de fingerprint y los comandos que usan el guard de licencia (deduplicado una vez por hora).

<a id="panel-web"></a>
## 6. Panel web remoto de consulta

`panel/` es una **web estática sin build** para consultar desde el celular los datos que la app sincroniza a Supabase. Es **solo lectura**.

- **Acceso**: login por **PIN**. La sesión dura **12 h** y se guarda en `localStorage` (`vb_token` y `vb_exp`); incluye cierre de sesión.
- **Resumen**: KPIs de valor de inventario, productos en tienda/almacén, ventas de hoy, ganancia neta de hoy y stock bajo; desglose de inventario (tienda, almacén, general), productos activos, unidades, ventas del día (total, ganancia, efectivo, transferencias, tickets) y lista de productos por reponer.
- **Inventario**: búsqueda por nombre y filtro por categoría. Por producto: precio de venta, origen de almacén, stock en tienda (badge bajo/ok), stock general y stock de almacén.
- **Ventas**: selector de fecha; total del día, ganancia, tickets con sus ítems (cantidad × precio, nombre y ganancia por ítem) y modo de pago.
- **Reporte**: se elige la fecha y se genera un documento **imprimible** (Guardar como PDF) con total vendido, ganancia neta, efectivo, transferencias, nº de tickets, detalle por ticket y firmas del gerente/cajero.
- **Modo sin conexión**: cachea inventario y ventas del día en `localStorage` (hasta **40 fechas**), muestra el banner **"Sin conexión · mostrando la última información guardada"** (y en otros casos "Sin conexión · datos guardados el …") y refresca al reconectar.
- **Configuración**: `SUPABASE_URL`, `FUNCTION_URL` derivada y `ANON_KEY` pública en `panel/config.js`. Se despliega en GitHub Pages, Netlify o Vercel.
- **Seguridad**:
  - La Edge Function `consulta` valida el PIN contra el hash `consulta_pin` y crea una sesión de 12 h.
  - Solo permite **9 tablas de una lista blanca**: `products`, `store_inventory`, `movements`, `sales`, `sale_items`, `day_closures`, `warehouses`, `warehouse_inventory` y `waste`.
  - El query string tiene un máximo de **300 caracteres**.
  - La `service_role` **nunca** llega al navegador.

---

<a id="anexo-a"></a>
## Anexo A: Arquitectura técnica

### A.1 Stack

| Capa | Tecnología |
| --- | --- |
| Shell de escritorio/móvil | Tauri v2 (crate `ventaboxinventory_lib`; `main.rs` llama a `run()` en `lib.rs`) |
| UI | React 19 + Vite 7 + Tailwind CSS 4 + React Router 7 |
| Gráficos e iconos | Recharts, lucide-react, qrcode.react |
| Persistencia | SQLite embebida (rusqlite con feature bundled + backup), WAL, `foreign_keys=ON`, `busy_timeout` de 10 s; archivo `<app_data_dir>/ventaboxinventory.db` |
| Criptografía | Ed25519 (licencias), bcrypt (PIN/contraseñas), SHA-256 (hashes legacy y demo) |
| Otros crates | printpdf (PDF), image, ureq (HTTP Supabase y LAN), csv + calamine (importación), tokio (solo sync), chrono, serde, serde_json, base64, rand, sha2 |
| Plugins Tauri | `opener`, `dialog`, `fs` y el plugin propio `impresora_bt` |

### A.2 Estructura de carpetas

| Ruta | Contenido |
| --- | --- |
| `src/` | Frontend React: `pages/` (pantallas), `pages/components/` y `pages/configuracion/` (subcomponentes), `components/` y `components/ui/` (reutilizables), `hooks/`, `context/`, `utils/`, `i18n/`. |
| `src-tauri/` | Backend Rust. En `src-tauri/src/`: `database.rs` (conexión, transacciones, migraciones), `sync.rs`, `license.rs`, `pdf.rs`, `plan.rs`, `fingerprint.rs`, `applog.rs`, `archivos.rs` y otros módulos. En `src-tauri/src/commands/`: `escpos.rs`, `lan.rs`, `pricing.rs`, `settings.rs`, `history.rs`, `caja.rs`, `access.rs`, `distribuidores.rs`, `empleados.rs`, `sales.rs` y el resto de comandos por dominio. Además: `capabilities/` y `tauri.conf.json`. |
| `panel/` | Web estática de consulta remota (sin build). |
| `supabase/` | `migration.sql`, Edge Function `consulta`, `config.toml`, `reset.sql` y guía. |
| `license-cli/` | CLI Node de licencias y app móvil "VentaBox Licencias". |
| `scripts/`, `public/`, `dist/` | Utilidades, recursos públicos y build del frontend. |

Alias de Vite: `@hooks`, `@components` y `@pages`.

### A.3 Plugins y capabilities

- Plugins registrados: **opener**, **dialog**, **fs** y el plugin propio **impresora_bt**. En móvil, `impresora_bt` registra el plugin nativo Android `com.jrr.ventaboxinventory/ImpresoraBtPlugin`; en escritorio es `MotorBt { puente: None }`.
- **No** hay plugins de updater, notificaciones, shell, tray ni proceso.
- Capabilities del frontend: `core:default`, `core:window:allow-set-fullscreen`, `opener:default` y `dialog:default`.
- `tauri.conf.json`: una sola ventana, `csp: null` y assets limitados a `$APPDATA/**`; bundle NSIS para Windows.

### A.4 Arranque del backend

1. Se exporta `VENTABOX_DATA_DIR`.
2. `Database::new(app_dir)` crea o migra la base.
3. Se captura el snapshot de stock del inicio del día (`history::capturar_inicio_dia`).
4. Se crea el `SyncManager` y se lanza su planificador.
5. Se registran como estado gestionado `Database`, `SyncManager` y `LanServerState`.
6. Se lanzan los hilos de **envío automático WiFi** y de **respaldo automático**.

### A.5 Estado compartido

| Estado | Contenido |
| --- | --- |
| `Database` | `{ conn: Mutex<Connection>, licencia: LicenseGuard }` |
| `SyncManager` | `Arc<SyncInner>` |
| `LanServerState` | `{ servidor: Mutex<Option<ServidorActivo>>, dispositivos: Mutex<HashMap<String, DispositivoVisto>> }` |
| `MotorBt` | Puente de impresora Bluetooth (nativo en Android, `None` en escritorio) |

Las transacciones usan `with_transaction`: bloquea el Mutex y abre una transacción **IMMEDIATE** con commit en `Ok` y rollback en `Err`.

### A.6 Registro de comandos

El `invoke_handler` de `lib.rs` registra **199 comandos únicos** (200 atributos `#[tauri::command]` porque `ble_listar_impresoras` tiene variantes `cfg` para Android y escritorio). Tauri v2 convierte los argumentos **snake_case de Rust a camelCase en JS** (`negocio_id` → `negocioId`, `warehouse_id` → `warehouseId`, `sale_id` → `saleId`, `page_size` → `pageSize`, `duracion_ms` → `duracionMs`, `source_path` → `sourcePath`, `solo_activos` → `soloActivos`, etc.).

### A.7 Eventos LAN

`lan-dispositivo-conectado`, `lan-ventas-recibidas`, `lan-catalogo-aplicado`, `lan-punto-asignado`, `lan-conexion-cambiada`, `lan-servidor-encontrado`, `lan-envio-auto`.

### A.8 Claves de localStorage

| Clave | Uso |
| --- | --- |
| `ventabox_lang` | Idioma (ES/EN/PT). |
| `ventabox_tema` | Tema visual. |
| `vb_ticket_width` | Ancho de ticket 58/80 mm. |
| `ventabox_sidebar_oculto` | Sidebar oculto/mostrado. |
| `ventabox_menu_simple` | Modo fácil del menú (por defecto activo). |
| `ventabox_nav_grupos` | Grupos de navegación plegados. |
| `ventabox_dependiente_fijo` | Vendedor fijado en Ventas. |
| `vb_inventario_general_solo_stock` | Filtro "solo con stock" en Inventario General. |
| `vb_almacen_solo_stock` | Filtro "solo con stock" en Almacenes. |
| `vb_caja_existencias` | Filtro de existencias en Mi Caja. |
| `vb_token`, `vb_exp`, `vb_cache`, `vb_sales_cache` | Sesión y caché offline del panel web. |

<a id="anexo-b"></a>
## Anexo B: Base de datos SQLite

### B.1 Ficha general

| Aspecto | Detalle |
| --- | --- |
| Motor | SQLite embebida con `rusqlite` (feature `bundled` + `backup`). |
| Archivo | `<app_data_dir>/ventaboxinventory.db`. |
| Modo | **WAL** (Write-Ahead Logging), con archivos `-wal` y `-shm`. |
| PRAGMAs | `foreign_keys=ON`, `busy_timeout` de 10 s. |
| Migraciones | Tabla `schema_migrations` (`version`, `applied_at`); se aplican una a una y solo se registran si se aplican; un fallo detiene el arranque. |
| Tablas esperadas | `EXPECTED_TABLES` declara **35** tablas operativas; `schema_migrations` es la tabla de control de migraciones. |
| Historial | `roles` y `role_permisos` existieron solo entre las migraciones v30 y v33. |

### B.2 Inventario de tablas

#### Catálogo e inventario

**`products`** — catálogo maestro de productos.
Columnas: `id`, `nombre`, `descripcion`, `categoria`, `precio_unitario` (**es el COSTO**), `cantidad_general`, `unidad_medida`, `stock_minimo`, `activo`, `created_at`, `updated_at`.

**`store_inventory`** — existencias y precio de venta de la tienda (POS).
Columnas: `id`, `product_id` (UNIQUE, FK), `cantidad`, `stock_minimo`, `precio_venta`, `unidad_medida`, `origen_almacen`, `updated_at`.

**`warehouses`** — almacenes secundarios.
Columnas: `id`, `nombre` (UNIQUE), `bloqueado`, `created_at`.

**`warehouse_inventory`** — existencias por almacén.
Columnas: `id`, `warehouse_id` (FK), `product_id` (FK), `cantidad`, `created_at`, `updated_at`; índice único `warehouse_id + product_id` desde la migración v25.

**`stock_snapshots`** — foto del stock al inicio de cada día (local, **no se sincroniza**).
Columnas: `fecha`, `product_id`, `cantidad`, `created_at`; PK `(fecha, product_id)`.

**`movements`** — bitácora de operaciones de inventario.
Columnas: `id`, `tipo`, `descripcion`, `product_id`, `cantidad`, `unidad_medida`, `referencia_id`, `data` (JSON), `created_at`.

**`waste`** — mermas.
Columnas: `id`, `product_id` (FK), `cantidad`, `precio_costo`, `destino`, `tipo_origen` (`tienda`/`general`/`almacen`), `incluir_en_calculo`, `created_at`.

**`price_history`** — observaciones de costo/precio para la ponderación.
Columnas: `id`, `product_id` (FK), `precio`, `cantidad`, `costo_promedio`, `stock_antes`, `created_at`.

#### Ventas y crédito

**`sales`** — cabecera de ventas de la tienda.
Columnas: `id`, `total`, `dependiente`, `modo_pago`, `monto_transferencia`, `monto_efectivo`, `estado` (`completada`/`pendiente`), `cliente`, `created_at`, `subida_lan`, `cliente_id`, `monto_pagado`, `metodo_pago`, `referencia_pago`, `comision_pago`, `moneda_pago`, `tasa_cambio`, `monto_moneda_extranjera`.

**`sale_items`** — ítems de cada venta.
Columnas: `id`, `sale_id` (FK), `product_id` (FK), `cantidad`, `precio_unitario`, `subtotal`, `precio_costo`, `ganancia`.

**`day_closures`** — cierres de día.
Columnas: `fecha` (PK), `created_at`.

**`clientes`** — clientes de crédito.
Columnas: `id`, `nombre`, `telefono`, `direccion`, `notas`, `limite_credito`, `activo`, `created_at`, `updated_at`.

**`credit_payments`** — abonos de crédito.
Columnas: `id`, `sale_id` (FK CASCADE), `cliente_id`, `dependiente`, `monto`, `modo_pago`, `monto_efectivo`, `monto_transferencia`, `created_at`, `metodo_pago`, `referencia_pago`, `comision_pago`, `moneda_pago`, `tasa_cambio`, `monto_moneda_extranjera`.

#### Caja

**`caja_sesiones`** — turnos de caja.
Columnas: `id`, `usuario`, `fondo_inicial`, `estado`, `abierta_at`, `cerrada_at`, `efectivo_esperado`, `efectivo_contado`, `diferencia`, `notas`.

**`caja_movimientos`** — ingresos, retiros y gastos del turno.
Columnas: `id`, `sesion_id` (FK CASCADE), `tipo`, `monto`, `descripcion`, `created_at`.

#### Cadena de negocios

**`negocios`** — puntos de venta de la cadena.
Columnas: `id`, `nombre` (UNIQUE), `descripcion`, `activo`, `bloqueado`, `created_at`.

**`negocio_inventory`** — inventario de cada negocio.
Columnas: `id`, `negocio_id` (FK CASCADE), `product_id` (FK), `cantidad`, `precio_venta`, `stock_minimo`, `unidad_medida`, `updated_at`; UNIQUE `(negocio_id, product_id)`.

**`negocio_sales`** — ventas de los puntos de venta.
Columnas: `id`, `negocio_id` (FK CASCADE), `total`, `dependiente`, `notas`, `modo_pago`, `monto_transferencia`, `monto_efectivo`, `created_at`.

**`negocio_sale_items`** — ítems de esas ventas.
Columnas: `id`, `negocio_sale_id` (FK CASCADE), `product_id` (FK), `cantidad`, `precio_unitario`, `subtotal`, `precio_costo`, `ganancia`.

**`negocio_gastos`** — gastos por negocio.
Columnas: `id`, `negocio_id` (FK CASCADE), `categoria`, `descripcion`, `monto`, `fecha`, `created_at`.

**`negocio_mermas`** — mermas por negocio.
Columnas: `id`, `negocio_id` (FK CASCADE), `product_id`, `cantidad`, `precio_costo`, `precio_venta`, `destino`, `gasto_id`, `created_at`.

**`negocio_config`** — configuración por negocio.
Columnas: `negocio_id` (PK, FK CASCADE), `limite_transferencia`, `updated_at`.

#### Gastos, empleados y distribuidores

**`business_expenses`** — gastos operativos y recurrentes.
Columnas: `id`, `tipo`, `categoria`, `descripcion`, `monto`, `fecha`, `fecha_fin`, `frecuencia`, `activo`, `incluir_en_calculo`, `created_at`, `updated_at`, `empleado_id` (FK).

**`empleados`** — plantilla.
Columnas: `id`, `nombre`, `puesto`, `salario`, `frecuencia`, `fecha_ingreso`, `negocio_id` (FK SET NULL), `activo`, `created_at`, `updated_at`.

**`distribuidores`** — proveedores.
Columnas: `id`, `nombre`, `contacto`, `telefono`, `notas`, `activo`, `created_at`, `updated_at`.

**`distribuidor_productos`** — costo por distribuidor y producto.
Columnas: `id`, `distribuidor_id` (FK CASCADE), `product_id` (FK), `precio_costo`, `updated_at`; UNIQUE `(distribuidor_id, product_id)`.

**`compras`** — cabecera de compras a distribuidores.
Columnas: `id`, `distribuidor_id` (FK RESTRICT), `negocio_id` (FK SET NULL), `fecha`, `factura`, `notas`, `total`, `created_at`.

**`compra_items`** — líneas de esas compras.
Columnas: `id`, `compra_id` (FK CASCADE), `product_id` (FK), `cantidad`, `precio_costo`, `subtotal`.

#### Acceso

**`usuarios`** — cuentas locales.
Columnas: `id`, `nombre` (UNIQUE), `pin_hash`, `activo`, `created_at`, `updated_at`, `es_gerente`.

**`usuario_permisos`** — secciones permitidas por usuario.
Columnas: `id`, `usuario_id` (FK CASCADE), `seccion`, UNIQUE `(usuario_id, seccion)`.

#### WiFi, sincronización y configuración

**`wifi_imports`** — idempotencia de ventas importadas por LAN.
Columnas: `id`, `origen`, `folio`, `sale_id` (FK CASCADE), `created_at`; UNIQUE `(origen, folio)`.

**`wifi_puntos`** — dispositivos/puntos WiFi vistos.
Columnas: `dispositivo_id` (PK), `negocio_id` (FK SET NULL), `nombre`, `nombre_equipo`, `ip`, `ultima_conexion`, `veces`, `bloqueado`, `bloqueado_licencia`, `created_at`.

**`wifi_imports_negocio`** — idempotencia de ventas importadas a un negocio.
Columnas: `id`, `origen`, `folio`, `negocio_sale_id` (FK CASCADE), `created_at`; UNIQUE `(origen, folio)`.

**`sync_tombstones`** — borrados pendientes de replicar a Supabase.
Columnas: `tabla`, `clave`, `created_at`; PK `(tabla, clave)`.

**`app_config`** — configuración clave/valor.
Columnas: `key` (PK), `value`.

**`schema_migrations`** — control de migraciones.
Columnas: `version` (PK), `applied_at`.

### B.3 Migraciones v1–v37

| Versión | Contenido |
| --- | --- |
| v1–v23 | `ALTER TABLE` históricos sobre el esquema original. |
| v24 | Reconstrucción de `products` para quitar un UNIQUE: el `PRAGMA foreign_keys=OFF` se ejecuta fuera de la transacción y la reconstrucción ocurre dentro de una transacción propia. |
| v25 | Deduplicación de `warehouse_inventory` + índice único. |
| v26 | Índices de `business_expenses`. |
| v27 | Índices de `movements`. |
| v28 | Índices de `sales`. |
| v29 | Índices de `negocio_sales`. |
| v30 | Roles base + usuario Gerente y migración del hash legacy. |
| v31 | `business_expenses.empleado_id` y normalización `mermas` → `merma`. |
| v32 | Permiso `mi-caja` a roles no sistema. |
| v33 | Permisos por usuario, `usuarios.es_gerente`, materialización y **eliminación de `roles`**. |
| v34 | FK `ON DELETE CASCADE` de `wifi_imports`. |
| v35 | Índices de clientes, abonos y caja. |
| v36 | Índices de `metodo_pago` (ventas y abonos): `idx_sales_metodo_pago` y `idx_credit_payments_metodo`. |
| v37 | Índice de `wifi_puntos.bloqueado_licencia`. |

### B.4 WAL y transacciones

- La base usa **WAL**: las lecturas no bloquean a las escrituras y hay dos archivos auxiliares (`-wal` y `-shm`) que forman parte del estado de la base.
- `with_transaction` toma el Mutex de la conexión y abre una transacción **IMMEDIATE**: commit si la operación devuelve `Ok`, rollback si devuelve `Err`. Esto serializa las escrituras y evita condiciones de carrera entre comandos.

### B.5 Recuperación ante corrupción

- Al arrancar se ejecuta `PRAGMA quick_check`. La base **solo se recrea si ese chequeo falla**.
- La base original **nunca se borra**: se renombra a `*.corrupt-<fecha>.bak` junto con sus archivos WAL/SHM.
- Si falta una tabla, la app lo avisa pero **no lo trata como corrupción** (hay rutinas que la crean si falta).
- Migración desde instalaciones antiguas: identifier `com.jrr.ventaboxinventary` y archivo `ventaboxinventary.db` (se migran también WAL/SHM y la licencia).

### B.6 Respaldos

Los respaldos se generan con `VACUUM INTO` en un temporal y reemplazo atómico (o el plugin fs en Android); los automáticos se rotan según la configuración y la restauración se valida con `quick_check`, tablas esenciales y copia previa. Se detalla en [5.9](#tx-respaldos).

<a id="anexo-c"></a>
## Anexo C: Catálogo de los 199 comandos Tauri

El `invoke_handler` de `lib.rs` registra **199 comandos únicos**. Los argumentos se muestran con su nombre en JavaScript (**camelCase**); en Rust son snake_case. Se omiten los estados inyectados por Tauri (`db`, `app`, `motor`, `manager`, `state`), que no se pasan desde el frontend. Todos los comandos que devuelven `Result<T, String>` entregan `Err(String)` con un mensaje de error en español cuando fallan.

**Distribución por dominio**

| Dominio | Comandos |
| --- | ---: |
| Productos | 6 |
| Inventario general/tienda | 9 |
| Ventas y crédito | 6 |
| Movimientos | 3 |
| Historial y Mi Caja | 6 |
| Dashboard | 3 |
| Reportes | 1 |
| Licencia | 5 |
| Errores | 2 |
| Almacenes | 12 |
| Configuración | 19 |
| PDF | 1 |
| ESC/POS | 6 |
| Respaldos | 8 |
| Clientes | 4 |
| Caja | 5 |
| Mermas | 2 |
| Importación | 1 |
| QR | 3 |
| Sync | 9 |
| Gastos | 11 |
| Mi Cadena | 28 |
| Acceso | 9 |
| Empleados | 7 |
| Distribuidores | 8 |
| Ponderación | 4 |
| LAN/WiFi | 17 |
| **Total** | **195** |

### C.1 Productos (6)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_productos` | — | `Vec<Product>` | Lista los productos activos ordenados por nombre. No exige licencia. |
| `crear_producto` | `input: ProductInput` | `Product` | Crea un producto (exige licencia). Redondea a 2 decimales y valida nombre, precio > 0, cantidad ≥ 0 y unidad. Capitaliza la primera letra, usa transacción, rechaza un duplicado activo por nombre e inserta el producto, un movimiento `create` y una observación de costo. |
| `editar_producto` | `id: i64`, `input: ProductInput` | `Product` | Edita con las mismas validaciones. Error "Producto no encontrado"; controla duplicados excluyendo el propio id; si cambia el costo registra una observación y aplica la ponderación; movimiento `edit`. |
| `eliminar_producto` | `id: i64` | `()` | Borrado lógico (`activo=0`) con movimiento `delete`; error si no existe. |
| `descontinuar_sin_stock` | — | `i64` | Desactiva los productos activos sin stock en general, tienda, almacenes y negocios; movimiento `bulk_delete`; devuelve cuántos desactivó. |
| `listar_categorias` | — | `Vec<String>` | Devuelve las categorías distintas no vacías de productos activos, ordenadas. |

### C.2 Inventario general/tienda (9)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_inventario_general_disponible` | — | `Vec<GeneralInventoryItem>` | Lista los productos activos con `cantidad_general > 0`; el campo `id` es el `product_id` por compatibilidad. |
| `listar_inventario_tienda` | — | `Vec<StoreItem>` | Lista las filas de `store_inventory` con cantidad > 0 unidas a productos activos. |
| `transferir_a_tienda` | `input: TransferInput` | `StoreItem` | Pasa stock del inventario general a la tienda (exige licencia). Valida cantidad > 0, precio > 0 y stock general; descuenta general, hace upsert en tienda y registra el movimiento `transfer`, todo en transacción con snapshot. |
| `ajustar_stock_tienda` | `id: i64`, `cantidad: f64`, `precioVenta?: f64`, `stockMinimo?: f64` | `Option<StoreItem>` | Ajusta una fila de tienda (cantidad ≥ 0, precio > 0 si se da). Toma snapshot, registra el delta como `stock_adjust` y, si la cantidad queda en 0, elimina la fila y devuelve `None`. |
| `entrar_a_tienda` | `input: StoreEntryInput` | `String` | Entrada de stock a la tienda (cantidad > 0, snapshot, producto activo). Calcula el costo ponderado **antes** de sumar, hace upsert y registra `stock_entry` con datos; si hay distribuidor, registra la compra. |
| `entrar_producto` | `input: EntryInput` | `String` | Entrada al inventario general con costo ponderado; suma a `cantidad_general`, registra `stock_entry` con destino general y, si aplica, la compra del distribuidor. |
| `descontinuar_sin_stock_tienda` | — | `i64` | Borra las filas de tienda con cantidad ≤ 0, registra `bulk_delete` y devuelve cuántas eliminó. |
| `eliminar_de_tienda` | `productId: i64` | `()` | Borra la fila de tienda indicada y registra el movimiento `delete`; error si no existe. |
| `crear_producto_y_transferir_a_tienda` | `input: CreateProductAndTransferInput` | `StoreItem` | Crea el producto y lo pasa a la tienda en una transacción atómica: controla duplicados, inserta el producto con `cantidad_general=0`, fija el costo inicial, registra `create` y `transfer` e inserta la fila de tienda. |

### C.3 Ventas y crédito (6)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `crear_venta` | `input: SaleInput` | `SaleResult` | Registra una venta completa: carrito no vacío, snapshot, `subida_lan=0` en móvil y `1` en escritorio. Valida por ítem cantidad > 0, producto y stock; modos efectivo/transferencia/mixto/crédito; el crédito resuelve cliente por id o nombre, valida límite y exige nombre; el contado valida montos no negativos que sumen el total (±0.01). Resuelve método, referencia, comisión, moneda, tasa y monto extranjero; inserta `sales` + `sale_items`, descuenta tienda, registra movimientos `sale` y devuelve la venta y sus ítems. |
| `deshacer_venta` | `saleId: i64` | `String` | No permite deshacer un crédito ya cobrado. Restaura el stock de cada ítem (recrea la fila si falta; avisa con un movimiento `warning` si no pudo), borra ítems, venta y movimientos `sale`, deja tombstones y, si era de hoy, reabre el cierre. Registra `undo`. |
| `cobrar_venta_credito` | `input: CobrarCreditoInput` | `CobrarCreditoResult` | Cobra un abono (efectivo/transferencia/mixto): venta pendiente, abono > 0 y ≤ restante, reparto válido; guarda metadatos, inserta `credit_payments`, actualiza `monto_pagado` y, al completar, estado/montos/metadatos; movimiento `credit_payment`. |
| `listar_ventas_credito` | — | `Vec<VentaCredito>` | Lista las ventas a crédito pendientes con sus ítems y abonos; resuelve el cliente por id o por nombre legacy y devuelve teléfono y restante. |
| `editar_venta_credito` | `input: EditarCreditoInput` | `SaleResult` | Edita ítems de un crédito sin abonos: ítems no vacíos y sin duplicados, venta pendiente. Ajusta stock por diferencias, restaura los quitados y recalcula el total; movimientos `credit_edit` / `credit_edit_restore`. |
| `cancelar_venta_credito` | `saleId: i64` | `String` | Cancela un crédito pendiente y sin abonos: restaura stock, borra ítems, venta y movimientos `sale`, deja tombstones y registra `credit_cancel`. |

### C.4 Movimientos (3)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_movimientos` | — | `Vec<Movement>` | Devuelve los últimos 500 movimientos. |
| `limpiar_movimientos` | — | `String` | Borra todos los movimientos (exige licencia) y devuelve un mensaje con el número eliminado. |
| `deshacer_movimiento` | `movementId: i64` | `String` | Deshace solo movimientos `waste` o `stock_entry`: restaura el destino (general/tienda/almacén), revierte costo/precio previos y `price_history`, borra el registro y su movimiento e inserta `undo`. Error para otros tipos. |

### C.5 Historial y Mi Caja (6)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_resumen_dias` | — | `Vec<DaySummary>` | Agrupa las ventas por día con total y número de transacciones. |
| `listar_ventas_del_dia` | `fecha: String` | `Vec<SaleSummary>` | Lista las ventas de una fecha `YYYY-MM-DD` con ítems y metadatos. |
| `listar_ventas_hoy` | — | `Vec<TodaySaleItem>` | Productos vendidos hoy (solo ventas completadas), agrupados. |
| `limpiar_historial_ventas` | — | `String` | Deja tombstones de `sale_items`/`sales`/`day_closures` y borra `wifi_imports`, `sale_items`, `sales`, `day_closures` y `stock_snapshots`; devuelve los conteos. |
| `resumen_caja` | `fecha: String`, `dependiente?: String` | `ResumenCaja` | Valida la fecha y devuelve los KPIs (recaudado/efectivo/transferencia), ventas, pendientes, desglose por dependiente, productos vendidos, ventas y créditos pendientes; marca `dia_cerrado`. |
| `existencias_dia` | `fecha: String`, `dependiente?: String` | `Vec<ExistenciaDia>` | Calcula las existencias del día desde `stock_snapshots`; si no hay snapshot, estima revirtiendo ventas, mermas, entradas y ajustes. Devuelve vendidas, restantes, importe, por cobrar y `es_estimado`. |

### C.6 Dashboard (3)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `obtener_dashboard` | — | `DashboardData` | Devuelve valores de inventario general y tienda, productos en almacén, vendido/ganancia de hoy (0 si el día está cerrado), productos por categoría y listas de bajo stock. |
| `cerrar_dia` | — | `()` | Cierra el día de hoy insertando un registro idempotente en `day_closures` (exige licencia). |
| `resetear_ventas_dia` | — | `String` | Elimina las ventas completadas de hoy restaurando stock, borra ítems/ventas/movimientos, deja tombstones, elimina el cierre y registra un movimiento `reset`; error si no hubo ventas hoy. |

### C.7 Reportes (1)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `obtener_reporte` | `params: ReporteParams` (`periodo`, `categoria?`, `warehouseId?`, `desde?`, `hasta?`) | `ReporteData` | Valida el rango personalizado, filtra por fecha, categoría y almacén y devuelve los ítems por producto, el resumen de pagos, la evolución diaria, el top 20, los gastos, las mermas y la ganancia neta real. |

### C.8 Licencia (5)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `obtener_fingerprint` | — | `String` | Devuelve la huella primaria del equipo; si falla, registra el error. |
| `obtener_estado_licencia` | — | `LicenseState` | Valida la licencia y sincroniza los bloqueos de plan/cupo. Devuelve `activa`, `cliente`, `emitida`, `expira`, `dias_restantes`, `es_demo`, `es_pro`, `demo_disponible` y `error`. |
| `activar_licencia` | `ruta: String` | `LicenseState` | Lee el archivo (o URI en Android), valida firma/huella/vigencia, instala la licencia atómicamente, borra `demo.json`, reinicia el anti-rollback, sincroniza bloqueos y registra el log. Una licencia inválida devuelve un estado con error; solo falla por ruta/IO. |
| `generar_licencia_demo` | — | `LicenseState` | Genera la demo de 7 días (una sola vez por equipo), reinicia el reloj y sincroniza bloqueos. |
| `estado_cajas` | — | `EstadoCajas` | Devuelve el cupo de cajas: permitidas, usadas, disponibles y bloqueadas por plan o licencia. |

### C.9 Errores (2)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `registrar_error_app` | `origen: String`, `mensaje: String` | `()` | Escribe el error en `errores.log` con el prefijo `APP/<origen>`. |
| `obtener_errores_recientes` | `limite?: usize` | `Vec<String>` | Devuelve las últimas líneas del log (30 por defecto, máximo 200). |

### C.10 Almacenes (12)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_almacenes` | — | `Vec<Warehouse>` | Lista los almacenes con su indicador de bloqueo. |
| `crear_almacen` | `nombre: String` | `Warehouse` | Crea un almacén (exige licencia): nombre obligatorio, transacción, límite del plan y error amigable si ya existe. |
| `activar_almacen_plan` | `id: i64` | `()` | En Plan Básico, elige qué almacén queda activo (desbloquea uno intercambiándolo con el activo más antiguo si el cupo está lleno). |
| `eliminar_almacen` | `id: i64` | `()` | Borra el inventario y el almacén, registra el movimiento `delete` y resincroniza bloqueos. |
| `listar_inventario_almacen` | `warehouseId: i64` | `Vec<WarehouseInventoryItem>` | Lista las filas > 0 de un almacén operable. |
| `transferir_desde_almacen` | `input: WarehouseTransferInput` | `String` | Pasa stock del almacén a la tienda (cantidad/precio, snapshot, stock suficiente, descuenta el almacén, upsert en tienda con `origen_almacen`, movimiento `transfer`). |
| `transferir_desde_almacen_a_negocio` | `input: WarehouseToNegocioInput` | `String` | Pasa stock del almacén a un negocio: descuenta el almacén, hace upsert en `negocio_inventory` y registra `transfer_negocio`. |
| `entrar_a_almacen` | `input: WarehouseEntryInput` | `String` | Entrada de stock al almacén (cantidad > 0, costo ponderado, upsert, movimiento `stock_entry` con destino almacén) y compra del distribuidor si viene. |
| `listar_productos_para_almacen` | `warehouseId: i64` | `Vec<ProductoAlmacenDisponible>` | Lista **todos** los productos activos con su cantidad general y la existencia en ese almacén (LEFT JOIN: incluye los que tienen cantidad 0). |
| `crear_producto_en_almacen` | `warehouseId: i64`, `input: ProductInput` | `WarehouseProductResult` | Crea el producto con `cantidad_general=0`, fija el costo inicial, inserta stock en el almacén y registra `create`. |
| `eliminar_producto_de_almacen` | `productId: i64`, `warehouseId: i64` | `()` | Si queda existencia la registra como merma `tipo_origen='almacen'`; borra la fila; si no queda en ningún almacén desactiva el producto; movimiento `delete`. |
| `descontinuar_sin_stock_almacen` | `warehouseId: i64` | `i64` | Borra las filas ≤ 0 del almacén, registra `bulk_delete` y devuelve cuántas fueron. |

### C.11 Configuración (19)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `get_password_enabled` | — | `bool` | Indica si la contraseña global legacy está activada. |
| `set_password_enabled` | `enabled: bool` | `()` | Activa/desactiva la contraseña global (exige licencia). Sin uso en la UI actual. |
| `has_password` | — | `bool` | Indica si existe una contraseña global guardada. |
| `set_password` | `password: String` | `()` | Guarda la contraseña global (4 a 72 caracteres) con hash bcrypt. Sin uso en la UI actual. |
| `verify_password` | `password: String` | `bool` | Verifica la contraseña global con bcrypt y migra el hash SHA-256 legacy a bcrypt si coincide. |
| `get_tarjeta_codigo` | — | `Option<String>` | Devuelve el número de tarjeta configurado. |
| `set_tarjeta_codigo` | `codigo: String` | `()` | Guarda el número de tarjeta (no vacío). |
| `get_transferencia_limite` | — | `i64` | Devuelve el límite de transferencia (1500 por defecto). |
| `set_transferencia_limite` | `limite: i64` | `()` | Guarda el límite de transferencia (no negativo). |
| `get_business_name` | — | `String` | Devuelve el nombre del negocio ("VentaBox Inventario" por defecto). |
| `set_business_name` | `name: String` | `()` | Guarda el nombre del negocio (no vacío, ≤ 60). |
| `get_ticket_logo` | — | `Option<String>` | Devuelve el logo del ticket como data URL, si existe. |
| `set_ticket_logo` | `logo?: String` | `()` | Guarda el logo (data URL/base64 ≤ 2 MB, imagen decodificable); `None` o vacío lo borra. |
| `get_print_width` | — | `i64` | Devuelve el ancho de impresión (80 por defecto). |
| `set_print_width` | `width: i64` | `()` | Guarda el ancho: solo 58 u 80. |
| `obtener_config_pagos` | — | `ConfigPagos` | Devuelve las comisiones de Transferencia, Transfermóvil, EnZona, MLC y Zelle. |
| `guardar_config_pagos` | `config: ConfigPagos` | `ConfigPagos` | Guarda las comisiones (0-100, finitas, redondeadas a 2 decimales). |
| `obtener_config_moneda` | — | `ConfigMoneda` | Devuelve la moneda base (CUP por defecto) y las tasas de USD/MLC/EUR. |
| `guardar_config_moneda` | `config: ConfigMoneda` | `ConfigMoneda` | Guarda moneda base (CUP/USD/MLC/EUR) y tasas (0…1e9, 6 decimales). |

### C.12 PDF (1)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `exportar_pdf` | `input: ExportPdfInput` (`title`, `subtitle`, `columns[]` con `header`/`align`/`width`, `rows`, `footer`) | `String` | Abre el diálogo de guardado, genera el PDF A4, valida la firma `%PDF`, lo escribe con el plugin fs (soporta URI en Android) y devuelve la ruta o el nombre del archivo. |

### C.13 ESC/POS (6)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `imprimir_ticket_escpos` | `venta: TicketPayload` | `String` | Imprime un ticket con logo opcional, ítems, total, pagos, referencia, comisión, moneda extranjera y cambio. Usa Bluetooth si hay dirección y puente; si no, TCP al puerto 9100 con timeout de 4 s. |
| `probar_impresora_escpos` | — | `String` | Envía una impresión de prueba a la impresora configurada. |
| `ble_listar_impresoras` | — | `Vec<BtDispositivo>` | En Android lista las impresoras Bluetooth emparejadas; en escritorio devuelve el error "Solo disponible en la app de Android". Tiene dos variantes `cfg` (200 atributos en total). |
| `get_ticket_printer` | — | `ImpresoraConfig` | Devuelve `{ ip, port, bt, bt_nombre }` de la impresora configurada. |
| `set_ticket_printer_bt` | `direccion?: String`, `nombre?: String` | `()` | Guarda la impresora Bluetooth con formato de MAC `AA:BB:…`. |
| `set_ticket_printer` | `ip?: String`, `port?: u32` | `()` | Guarda la impresora WiFi: IP y puerto entre 1 y 65535 (9100 por defecto). |

### C.14 Respaldos (8)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `obtener_config_respaldo_auto` | — | `BackupAutoConfig` | Devuelve activo, intervalo, retención y último respaldo. |
| `guardar_config_respaldo_auto` | `config: BackupAutoConfigInput` | `BackupAutoConfig` | Guarda la configuración del respaldo automático (intervalo 1-168 h, retención 1-60). |
| `crear_respaldo_auto_ahora` | — | `String` | Crea un respaldo automático inmediato y devuelve su nombre/ruta. |
| `listar_respaldos_auto` | — | `Vec<BackupAutoItem>` | Lista los `respaldo_auto_*.db`, del más reciente al más antiguo. |
| `eliminar_respaldo_auto` | `nombre: String` | `()` | Elimina un respaldo automático por nombre. |
| `crear_respaldo` | — | `String` | Abre el diálogo, hace `VACUUM INTO` a un temporal y reemplaza el destino de forma atómica (en Android usa el plugin fs). Devuelve la ruta del respaldo. |
| `restaurar_respaldo` | — | `String` | Pide el archivo, valida que no sea la BD viva, ejecuta `quick_check` y exige las tablas esenciales; guarda una copia previa, restaura con la API backup conservando `app_config`, reinicializa y migra, y dispara la sincronización si está activa. |
| `restaurar_respaldo_auto` | `nombre: String` | `String` | Igual que la restauración manual, pero desde un respaldo automático validado por nombre. |

### C.15 Clientes (4)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_clientes` | — | `Vec<Cliente>` | Lista los clientes activos con saldo pendiente y número de ventas pendientes. |
| `crear_cliente` | `input: ClienteInput` | `Cliente` | Crea un cliente validando nombre de 2 a 80 y límite de crédito ≥ 0 y finito. |
| `editar_cliente` | `id: i64`, `input: ClienteInput` | `Cliente` | Edita un cliente con las mismas validaciones. |
| `eliminar_cliente` | `id: i64` | `String` | Si el cliente tiene ventas, lo desactiva conservando el historial; si no, lo borra. Devuelve el resultado. |

### C.16 Caja (5)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `estado_caja` | — | `Option<SesionCaja>` | Devuelve la sesión abierta con sus totales en vivo (ventas en efectivo, abonos, ingresos, retiros, gastos y esperado), o `None`. |
| `abrir_caja` | `fondoInicial: f64`, `usuario?: String` | `SesionCaja` | Abre el turno con un fondo finito ≥ 0; rechaza si ya hay una caja abierta. |
| `registrar_movimiento_caja` | `tipo: String`, `monto: f64`, `descripcion?: String` | `SesionCaja` | Registra un ingreso, retiro o gasto (monto > 0) exigiendo una caja abierta. |
| `cerrar_caja` | `efectivoContado: f64`, `notas?: String` | `SesionCaja` | Cierra el turno con el efectivo contado (≥ 0), calcula la diferencia y guarda el cierre. |
| `listar_sesiones_caja` | `limite?: i64` | `Vec<SesionCaja>` | Devuelve el historial de sesiones cerradas (1-200; 30 por defecto). |

### C.17 Mermas (2)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `registrar_merma` | `input: WasteInput` | `WasteEntry` | Registra una merma (cantidad > 0, origen general/tienda, incluir 0/1, snapshot, producto activo, valida stock): descuenta, inserta `waste` y un movimiento `waste` con referencia. |
| `listar_mermas` | `page?: i64`, `pageSize?: i64` | `WastePage` | Lista mermas paginadas (1-5000 por página, 50 por defecto) con total, de la más reciente a la más antigua. |

### C.18 Importación (1)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `importar_productos` | `ruta: String`, `destino: String` | `ImportResult` | Importa a Inventario General o Tienda: lee el archivo o URI, detecta CSV o Excel/ODS por firma, exige `nombre`, `precio_unitario`, `cantidad` y `precio_venta` para tienda. Usa transacción + snapshot y un savepoint por fila: crea producto, stock de tienda si aplica y movimiento; acumula errores por fila; si todas fallan hace rollback. Devuelve `{ imported, errors }`. |

### C.19 QR (3)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `save_qr_image` | `sourcePath: String` | `String` | Acepta PNG/JPG/GIF/WEBP por firma, guarda `qr_images/qr_image.<ext>`, borra versiones anteriores y persiste `qr_image_path`. |
| `get_qr_image` | — | `Option<String>` | Devuelve la ruta o el contenido de la imagen QR guardada, si existe. |
| `delete_qr_image` | — | `()` | Elimina la imagen QR y su referencia de configuración. |

### C.20 Sync (9)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `sync_status` | — | `SyncStateView` | Devuelve la configuración y el estado del sync; limpia el residuo legacy `consulta_pin_plain`. |
| `sync_configure` | `input: SupabaseConfigInput` | `SyncStateView` | Exige URL y clave, valida HTTPS salvo localhost, prueba la conexión real a `products` por PostgREST y guarda/reconfigura. |
| `sync_set_enabled` | `enabled: bool` | `SyncStateView` | Activa o desactiva el sync; al activar ejecuta una sincronización inmediata. |
| `sync_set_interval` | `seconds: u64` | `SyncStateView` | Ajusta el intervalo entre 30 y 3600 segundos. |
| `sync_now` | — | `SyncStatus` | Sincronización manual en un hilo bloqueante; no valida licencia ni recibe la base. |
| `sync_limpiar_historial` | `desde: String`, `hasta: String` | `String` | Limpia en la nube primero y luego en local el rango `[desde, hasta)`; error si el sync no está configurado o el rango es inválido. |
| `get_panel_url` | — | `Option<String>` | Devuelve la URL del panel web configurada. |
| `set_panel_url` | `url: String` | `()` | Guarda la URL del panel (vacía, HTTPS o HTTP en localhost). |
| `remote_set_pin` | `pin: String` | `()` | Fija el PIN de consulta remota (≥ 4 dígitos numéricos), valida el hash legacy y lo migra a bcrypt local, y sube el hash a `consulta_pin` en Supabase si está configurado. Si falla la subida, el PIN local queda guardado y devuelve error. |

### C.21 Gastos (11)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `crear_gasto` | `input: ExpenseInput` | `Expense` | Crea un gasto (monto > 0, tipo `recurring`/`one_time`, categoría ≤ 60, fechas y frecuencia) en transacción sobre `business_expenses`. |
| `editar_gasto` | `id: i64`, `input: ExpenseInput` | `Expense` | Edita un gasto con las mismas validaciones. |
| `eliminar_gasto` | `id: i64` | `String` | Borrado lógico del gasto con movimiento `expense_delete`. |
| `listar_gastos` | `filters?: ExpenseFilters`, `page?: i64`, `pageSize?: i64` | `ExpensePage` | Lista gastos con filtros de fechas/categoría/tipo/activos y paginación 1-5000 mediante SQL dinámico con placeholders. |
| `obtener_resumen_gastos` | `desde: String`, `hasta: String` | `ExpenseSummary` | Totales por categoría y tipo, solo de gastos activos e incluidos en el cálculo. |
| `obtener_gastos_recurrentes_activos` | — | `Vec<Expense>` | Lista las plantillas de gastos recurrentes activas. |
| `generar_gastos_recurrentes_mes` | `mes: String` | `String` | Para un mes `AAAA-MM`, crea gastos `one_time` según la frecuencia mensual/trimestral/anual, evitando duplicados por categoría + fecha + descripción + monto. |
| `obtener_ganancia_neta_periodo` | `desde: String`, `hasta: String`, `incluirMermas?: bool` | `NetProfitData` | Devuelve ganancia bruta, ventas, gastos, mermas, ganancia neta y margen del período. |
| `obtener_evolucion_mensual` | `meses: i64` | `Vec<MonthlyEvolution>` | Serie mensual de hasta 120 meses. |
| `toggle_incluir_en_calculo_gasto` | `id: i64`, `valor: i32` | `String` | Incluye (1) o excluye (0) un gasto del cálculo. |
| `toggle_incluir_en_calculo_merma` | `id: i64`, `valor: i32` | `String` | Incluye (1) o excluye (0) una merma del cálculo. |

### C.22 Mi Cadena (28)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_negocios` | — | `Vec<Negocio>` | Lista los negocios activos con su indicador de bloqueo. |
| `crear_negocio` | `input: NegocioInput` | `Negocio` | Crea un negocio (exige plan Pro): nombre obligatorio, límite del plan y mensaje amigable si se duplica. |
| `activar_negocio_plan` | `id: i64` | `()` | En Plan Básico, elige cuál negocio queda activo. |
| `editar_negocio` | `id: i64`, `input: NegocioInput` | `()` | Edita nombre/descripción del negocio. |
| `eliminar_negocio` | `id: i64` | `()` | Elimina el negocio en cascada (inventario, ventas y gastos), registra el movimiento `delete` y resincroniza plan y puntos WiFi. |
| `listar_inventario_negocio` | `negocioId: i64` | `Vec<NegocioInventoryItem>` | Lista el inventario con cantidad > 0 del negocio. |
| `transferir_a_negocio` | `input: TransferirANegocioInput` | `String` | Transfiere stock al negocio desde Inventario General, Tienda o Mixto: valida y descuenta solo ese origen, hace upsert en `negocio_inventory` y registra `transfer_negocio`. |
| `registrar_venta_negocio` | `input: NegocioSaleInput` | `NegocioSale` | Registra una venta del punto de venta: carrito no vacío, negocio operable, stock del punto, efectivo/transferencia/mixto, límite de transferencia del negocio; inserta la venta y sus ítems, descuenta y devuelve la venta. |
| `listar_ventas_negocio` | `negocioId: i64`, `fecha?: String`, `desde?: String`, `hasta?: String` | `Vec<NegocioSale>` | Lista ventas por fecha exacta o por rango. |
| `entrar_a_negocio` | `input: NegocioEntryInput` | `String` | Entrada de stock al negocio con costo ponderado; upsert; exige precio para productos nuevos; movimiento `stock_entry`; compra opcional. |
| `eliminar_producto_de_negocio` | `negocioId: i64`, `productId: i64` | `()` | Si queda existencia, la registra en `negocio_mermas`; borra la fila y registra `delete`. |
| `descontinuar_sin_stock_negocio` | `negocioId: i64` | `i64` | Borra las filas ≤ 0 del negocio y registra `bulk_delete`; devuelve cuántas. |
| `editar_venta_negocio` | `negocioSaleId: i64`, `dependiente?: String`, `notas?: String` | `String` | Edita solo los metadatos (dependiente y notas) de una venta del negocio. |
| `deshacer_venta_negocio` | `negocioSaleId: i64` | `String` | Restaura el stock y borra los ítems y la venta del negocio. |
| `registrar_gasto_negocio` | `input: NegocioGastoInput` | `NegocioGasto` | Crea un gasto del negocio (monto > 0, categoría obligatoria). |
| `listar_gastos_negocio` | `negocioId: i64`, `mes?: String` | `Vec<NegocioGasto>` | Lista los gastos del negocio por mes `AAAA-MM`. |
| `eliminar_gasto_negocio` | `id: i64` | `()` | Elimina un gasto del negocio. |
| `registrar_merma_negocio` | `input: NegocioMermaInput` | `NegocioMerma` | Registra una merma del negocio (cantidad > 0, valida stock): descuenta, crea un gasto "Mermas", inserta la merma y un movimiento `waste_negocio`. |
| `listar_mermas_negocio` | `negocioId: i64`, `mes?: String` | `Vec<NegocioMerma>` | Lista las mermas del negocio por mes. |
| `eliminar_merma_negocio` | `id: i64` | `String` | Elimina una merma restaurando stock y borrando el gasto asociado. |
| `obtener_config_negocio` | `negocioId: i64` | `NegocioConfig` | Devuelve el límite de transferencia (0 = sin límite). |
| `guardar_config_negocio` | `negocioId: i64`, `limiteTransferencia: f64` | `NegocioConfig` | Guarda el límite de transferencia (≥ 0). |
| `obtener_resumen_pagos_negocio` | `negocioId: i64`, `desde: String`, `hasta: String` | `NegocioResumenPagos` | Resume ventas, efectivo y transferencia del rango. |
| `obtener_resumen_gastos_negocio` | `negocioId: i64`, `desde: String`, `hasta: String` | `NegocioResumenGastos` | Resume gastos por categoría separando las mermas. |
| `obtener_evolucion_mensual_negocio` | `negocioId: i64`, `meses: i64` | `Vec<NegocioEvolucionMensual>` | Serie mensual del negocio (1-36 meses). |
| `obtener_analitica_cadena` | `desde: String`, `hasta: String`, `incluirPrincipal?: bool` | `CadenaAnalitica` | Ranking por negocio, evolución diaria, gastos por categoría y totales de la cadena. |
| `obtener_dashboard_cadena` | — | `CadenaDashboard` | KPI por negocio (incluye la tienda principal como `negocio_id=0`) y los totales. |
| `obtener_top_productos_negocio` | `negocioId: i64`, `desde: String`, `hasta: String`, `limite?: i64` | `Vec<NegocioTopProducto>` | Top de productos por cantidad vendida (1-100; 20 por defecto). |

### C.23 Acceso (9)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_usuarios` | — | `Vec<UsuarioResumen>` | Lista usuarios con si son gerente, si tienen PIN, si están activos y cuántas secciones tienen. |
| `crear_usuario` | `nombre: String`, `pin?: String`, `esGerente: bool` | `i64` | Crea un usuario (nombre 2-40; PIN opcional 4-32 con bcrypt); error si ya existe. |
| `editar_usuario` | `id: i64`, `nombre: String`, `activo: bool`, `esGerente: bool` | `()` | Edita un usuario con anti-bloqueo: siempre debe quedar al menos un gerente activo. |
| `establecer_pin_usuario` | `id: i64`, `pin?: String` | `bool` | Fija (4-32, hasheado) o quita el PIN; devuelve si el usuario quedó con PIN. |
| `eliminar_usuario` | `id: i64` | `()` | Elimina permisos y usuario; impide borrar al último gerente activo. |
| `verificar_pin_usuario` | `id: i64`, `pin: String` | `bool` | Devuelve `true` si el usuario no tiene PIN; verifica con bcrypt y migra SHA-256 legacy. |
| `obtener_permisos_usuario` | `usuarioId: i64` | `Vec<String>` | Devuelve las secciones del usuario; si es gerente, todas. |
| `guardar_permisos_usuario` | `usuarioId: i64`, `secciones: Vec<String>` | `Vec<String>` | Reemplaza los permisos validando las 20 secciones conocidas; el gerente conserva todas. |
| `obtener_accesos_usuario` | `id: i64` | `AccesosUsuario` | Devuelve el usuario activo y sus secciones para iniciar sesión. |

### C.24 Empleados (7)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_empleados` | `soloActivos?: bool` | `Vec<Empleado>` | Lista empleados con el nombre de su negocio y filtro opcional de activos. |
| `crear_empleado` | `input: EmpleadoInput` | `i64` | Crea un empleado (nombre 2-60; salario > 0; frecuencia y fecha válidas; negocio válido y no bloqueado; rechaza duplicado activo). |
| `editar_empleado` | `id: i64`, `input: EmpleadoInput` | `()` | Edita un empleado con las mismas validaciones. |
| `eliminar_empleado` | `id: i64` | `()` | Baja lógica (conserva el historial). |
| `generar_salarios_mes` | `mes: String` | `String` | Para un mes `AAAA-MM`, genera un gasto `one_time` de categoría salarios por cada empleado activo, si la frecuencia corresponde y el mes no es anterior al ingreso; idempotente por empleado + mes. |
| `resumen_salarios` | `desde: String`, `hasta: String`, `negocioId?: i64` | `ResumenSalarios` | Resume los salarios del rango, opcionalmente por negocio. |
| `listar_salarios_periodo` | `desde: String`, `hasta: String`, `negocioId?: i64` | `Vec<GastoSalario>` | Lista los gastos de salario del período. |

### C.25 Distribuidores (8)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `listar_distribuidores` | `soloActivos?: bool` | `Vec<Distribuidor>` | Lista distribuidores con su número de productos. |
| `crear_distribuidor` | `input: DistribuidorInput` | `i64` | Crea un distribuidor (nombre 2-60; textos ≤ 120; rechaza duplicado activo). |
| `editar_distribuidor` | `id: i64`, `input: DistribuidorInput` | `()` | Edita un distribuidor con las mismas validaciones. |
| `eliminar_distribuidor` | `id: i64` | `()` | Baja lógica del distribuidor. |
| `catalogo_distribuidor` | `distribuidorId: i64` | `Vec<ProductoDistribuidor>` | Lista los productos del distribuidor con su último costo. |
| `registrar_compra` | `input: CompraInput` | `CompraResumen` | En transacción guarda cabecera e ítems en `compras`/`compra_items` y actualiza `distribuidor_productos`. **No mueve stock**; devuelve el resumen. |
| `historial_compras` | `distribuidorId?: i64`, `desde?: String`, `hasta?: String`, `negocioId?: i64`, `page?: i64`, `pageSize?: i64` | `Vec<CompraResumen>` | Historial de compras con filtros opcionales y paginación 1-1000. |
| `ranking_distribuidores` | `desde: String`, `hasta: String`, `negocioId?: i64` | `Vec<RankingDistribuidor>` | Totales, número de compras, ticket promedio y última compra por distribuidor en el rango. |

### C.26 Ponderación (4)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `get_ponderar_costo` | — | `PonderacionConfig` | Indica si la ponderación de costo está activa. |
| `set_ponderar_costo` | `activa: bool` | `()` | Activa/desactiva la ponderación y elimina la configuración antigua `ponderar_costo_modo`. |
| `recalcular_costos_ponderados` | — | `RecalcularResultado` | Exige ponderación activa y aplica el último costo promedio a los productos activos con historial; devuelve actualizados y sin historial. |
| `historial_costos` | `input: HistorialInput` | `Vec<ObservacionCosto>` | Devuelve las últimas 50 observaciones de costo. **Sin uso en la UI actual.** |

### C.27 LAN/WiFi (17)

| Comando | Argumentos (JS) | Retorno | Qué hace |
| --- | --- | --- | --- |
| `lan_servidor_estado` | — | `EstadoServidor` | Devuelve `{ activo, puerto, pin, ips }` del servidor LAN. |
| `lan_servidor_iniciar` | — | `EstadoServidor` | Inicia el servidor TCP en `0.0.0.0:14551` o un puerto libre, con PIN de 6 dígitos, hilos HTTP y descubrimiento UDP; es idempotente. |
| `lan_servidor_detener` | — | `()` | Detiene el servidor LAN. |
| `lan_guardar_servidor` | `destino: ServidorDestino` | `()` | Valida IP, puerto y PIN y guarda `lan_cliente_ip`/`puerto`/`pin`. |
| `lan_obtener_servidor` | — | `Option<ServidorDestino>` | Devuelve el servidor configurado para el cliente. |
| `lan_probar_conexion` | `destino: ServidorDestino` | `PingResultado` | Hace `POST /api/ping` con cabeceras de dispositivo y devuelve negocio, versión, punto y `negocio_id`. |
| `lan_ventas_pendientes` | — | `VentasPendientes` | Lista las ventas con `subida_lan=0` con ítems, total y `dispositivo_id`. |
| `lan_enviar_ventas` | `destino: ServidorDestino` | `EnvioResultado` | Marca `subida_lan=1` solo las confirmadas; devuelve enviadas, fallidas, ya importadas y detalles. |
| `lan_sincronizar_catalogo` | `destino: ServidorDestino` | `SincroResultado` | Primero empuja pendientes y luego descarga `/api/catalogo` y lo aplica en transacción (crea, actualiza, reactiva, desactiva, ajusta stock); emite `lan-catalogo-aplicado`. |
| `lan_descubrir_servidor` | `duracionMs?: u64` | `Vec<ServidorDescubierto>` | Busca servidores por UDP (difusión al 14552) y devuelve `{ip, puerto, pin, negocio}`. |
| `lan_dispositivos_conectados` | — | `Vec<DispositivoVisto>` | Devuelve los puntos persistentes más los dispositivos de la sesión, con flags de bloqueo y en línea. |
| `lan_listar_puntos` | — | `Vec<DispositivoVisto>` | Lista los puntos WiFi registrados. |
| `lan_asignar_punto` | `dispositivoId: String`, `negocioId?: i64`, `alias?: String` | `()` | Valida el negocio destino, exige cupo si el dispositivo es nuevo y asigna negocio/alias; resincroniza y emite `lan-punto-asignado`. |
| `activar_wifi_punto_plan` | `dispositivoId: String` | `()` | "Mantener activa": desbloquea el punto elegido intercambiándolo con la caja activa más antigua si el cupo está lleno. |
| `lan_eliminar_punto` | `dispositivoId: String` | `bool` | Borra el punto de `wifi_puntos`, resincroniza si la licencia es válida y emite el evento. |
| `lan_obtener_auto` | — | `AutoEnvioConfig` | Devuelve `{activo, intervalo}` del envío automático (1-1440 min; 5 por defecto). |
| `lan_guardar_auto` | `config: AutoEnvioConfig` | `()` | Guarda la configuración de envío automático (valida 1-1440; no valida licencia). |

<a id="anexo-d"></a>
## Anexo D: Formatos de licencia

### D.1 Estructura del archivo `.lic`

Una licencia es un JSON con dos miembros:

```json
{
  "data": {
    "cliente": "Nombre del cliente",
    "fingerprint": "huella del equipo",
    "emitida": "fecha de emisión",
    "expira": "fecha de vencimiento",
    "features": ["inventario", "reportes"],
    "fingerprint_method": "opcional",
    "cajas_extra": 0
  },
  "signature": "firma Ed25519 en base64"
}
```

`LicenseData` contiene: `cliente`, `fingerprint`, `emitida`, `expira`, `features` (`Vec<String>`), `fingerprint_method?` y `cajas_extra?` (`u32`). La firma cubre la **serialización compacta de `data`**, de modo que cualquier cambio en los campos invalida la licencia. La clave pública de producción está embebida en la app.

### D.2 Firma y claves

- Algoritmo: **Ed25519**.
- La CLI de licencias firma con la clave privada (`private_key.txt`, seed en base64) y la app verifica con la clave pública (`public_key.txt`).
- La app móvil de licencias guarda la clave privada cifrada con **Argon2id (PIN) + XChaCha20-Poly1305** en `clave.json` y la mantiene bloqueada al arrancar.

### D.3 Features

| Plan | Features |
| --- | --- |
| Básico | `["inventario", "reportes"]` |
| Pro | las del Básico más `"pro"` |

`LicenseState.es_pro` es verdadero si `features` contiene `"pro"`.

### D.4 Estados y errores de validación

`LicenseState` expone:

| Campo | Significado |
| --- | --- |
| `activa` | La licencia es válida y no está vencida. |
| `cliente` | Nombre del cliente de la licencia. |
| `emitida` / `expira` | Fechas de emisión y vencimiento. |
| `dias_restantes` | Días que quedan hasta `expira`. |
| `es_demo` | Es la demo de 7 días. |
| `es_pro` | Incluye la feature `pro`. |
| `demo_disponible` | La demo aún se puede generar en este equipo. |
| `error` | Motivo por el que no está activa. |

Errores tipados: `ArchivoNoEncontrado`, `FormatoInvalido`, `FirmaInvalida`, `FingerprintNoCoincide`, `Expirada` y otros del mismo tipo para fechas o formato.

La validación se **cachea 60 s**; las escrituras sensibles llaman a `LicenseGuard::validar()` (no todas lo hacen; ver E.10) y los errores se deduplican en el log una vez por hora.

### D.5 Planes y cupos

| Límite | Básico / Demo | Pro |
| --- | --- | --- |
| Negocios extra | 1 | Sin límite |
| Almacenes extra | 1 | Sin límite |
| Cajas WiFi | `cajas_extra` firmado: PC + (n+1) móviles (n móviles extra) | Igual (lo define la licencia) |

- Si `cajas_extra` es `None` (licencia legacy), no hay límite de cajas; si es `Some(n)`, el cupo es PC + (n+1) móviles (`max_moviles = n + 1`, total permitido `n + 2`). El CLI lo documenta como «0 = PC + 1 móvil».
- Hay **dos bloqueos independientes**: `bloqueado` (por plan/negocio) y `bloqueado_licencia` (por cupo).
- Códigos de bloqueo: `CAJAS_LIMITE`, `CAJA_BLOQUEADA_LICENCIA`, `WIFI_BLOQUEADO`.
- Los datos que exceden el plan **no se borran**: se marcan como bloqueados y se ofrece "Mantener activo" para elegir cuál queda habilitado.

### D.6 Demo de 7 días

- Dura 7 días y solo se puede generar **una vez por equipo**.
- Se guarda un hash SHA-256 atado a fingerprint + fechas + sal, y una marca `.demo_usada`.
- Al generarla se reinicia el reloj anti-rollback.

### D.7 Anti-rollback

- La fecha máxima vista se guarda en `.license_state`.
- Retroceder el reloj más de **7 días** bloquea la app, salvo que el sistema indique que el reloj se reinició.
- Activar una licencia o la demo reancla el reloj (`reiniciar_reloj`).

### D.8 Herramientas de licencias

**CLI Node** (`license-cli/index.mjs`):

- `node index.mjs generar-claves` → `private_key.txt` (seed base64) y `public_key.txt`.
- `node index.mjs generar --cliente <nombre> --fingerprint <fp> [--dias 365] [--plan basico|pro] [--cajas-extra 0] --salida <archivo>` → firma con `private_key.txt` del directorio, usa fechas locales, aplica las features del plan y tiene una guardia de duración exacta.

**App "VentaBox Licencias"** (`license-cli/mobile`, Tauri v2): backend Rust con 10 comandos: `estado_clave`, `importar_clave`, `desbloquear`, `bloquear`, `cambiar_pin`, `borrar_clave`, `crear_licencia`, `validar_licencia`, `listar_historial` y `borrar_historial`. Historial local máximo de 2000; la validación local reutiliza la serialización de VentaBox; el frontend está en `license-cli/mobile/src/`.

---

<a id="anexo-e"></a>
## Anexo E: Notas y convenciones

### E.1 Argumentos camelCase en JS vs snake_case en Rust

Tauri v2 convierte los argumentos snake_case del backend a camelCase en el frontend. Ejemplos reales:

| Rust | JavaScript |
| --- | --- |
| `warehouse_id` | `warehouseId` |
| `negocio_id` | `negocioId` |
| `sale_id` / `negocio_sale_id` | `saleId` / `negocioSaleId` |
| `page_size` | `pageSize` |
| `duracion_ms` | `duracionMs` |
| `source_path` | `sourcePath` |
| `solo_activos` | `soloActivos` |
| `movement_id` | `movementId` |
| `limite_transferencia` | `limiteTransferencia` |
| `incluir_principal` | `incluirPrincipal` |

Los estados inyectados (`db`, `app`, `motor`, `manager`, `state`) no se pasan desde JS. La conversión aplica solo a los argumentos del comando: los campos internos de los structs no pasan por ella y conservan el nombre definido con serde (en `SaleInput`, por ejemplo, el frontend envía `modo_pago`, `monto_transferencia`, `monto_efectivo`, `cliente_id`, `metodo_pago` y `referencia_pago`).

### E.2 El costo vive en `products.precio_unitario`

`products.precio_unitario` es el **costo** del producto, a pesar del nombre. El **precio de venta** vive en `store_inventory.precio_venta` (tienda) y en `negocio_inventory.precio_venta` (punto de venta). La ganancia se calcula como precio de venta − costo en las ventas y en los listados.

### E.3 Comandos sin uso en la UI actual

`set_password_enabled`, `set_password`, `limpiar_movimientos` y `historial_costos` están registrados en el backend pero no se invocan desde el frontend actual.

### E.4 Dinero y fechas

- Los montos son números flotantes y se **redondean a 2 decimales** al guardarse; las tasas de cambio conservan 6 decimales.
- Fechas de negocio: cadenas `YYYY-MM-DD` y meses `AAAA-MM`.
- Marcas de tiempo: texto local con formato `%Y-%m-%d %H:%M:%S` (por ejemplo, `2026-12-20 14:30:00`).
- Identificadores: enteros de 64 bits (`i64`).

### E.5 Offline-first y espejo en la nube

La app es la fuente de verdad local. El sync con Supabase es **unidireccional** (app → nube), sin merge ni descarga; el panel web solo lee. Por eso el panel puede mostrar datos desactualizados hasta el próximo sync y tiene su propio modo offline con caché.

### E.6 Semántica de `subida_lan`

- Las ventas creadas en **Android/móvil** se guardan con `subida_lan=0` (pendientes de enviar por LAN).
- Las creadas en **escritorio** se guardan con `subida_lan=1`.
- `lan_enviar_ventas` solo marca como enviadas las que el servidor confirma, con idempotencia por folio.

### E.7 Negocio principal y cascadas

- La tienda principal se representa como `negocio_id=0` en los KPI de la cadena.
- `negocio_inventory`, `negocio_sales`, `negocio_gastos`, `negocio_mermas` y `negocio_config` usan `ON DELETE CASCADE`: eliminar un negocio borra sus datos. Por eso la eliminación pide confirmación.

### E.8 Estados de producto y mermas

- Los productos y muchas entidades usan **borrado lógico** (`activo=0`) para conservar el historial; las variantes `descontinuar_sin_stock_*` desactivan lo que ya no tiene existencias.
- Una merma puede incluirse o no en el cálculo de gastos (`incluir_en_calculo`), tanto en la tabla `waste` como en las mermas de negocio (que generan un gasto "Mermas" automático).

### E.9 Día cerrado

`day_closures` marca un día como cerrado. Con el día cerrado, el dashboard muestra vendido/ganancia de hoy como 0 y la UI indica "Día cerrado". Cerrar el día **no borra** ventas; borrarlas es una acción aparte (`resetear_ventas_dia`) que sí restaura stock.

### E.10 Licencia en escrituras

No todos los comandos exigen licencia. Las lecturas y funciones como `lan_guardar_auto` no la validan; las escrituras sensibles (productos, ventas, almacenes, negocios, cierre de día, limpieza de movimientos…) sí pasan por `LicenseGuard`.

### E.11 Conteos que conviene precisar

- **199 comandos únicos** registrados (200 atributos por la variante `cfg` de `ble_listar_impresoras`).
- **35 tablas** en `EXPECTED_TABLES`, más `schema_migrations` como tabla de control.
- **146 funciones `#[test]`** inline en 22 módulos del backend. El dato de "84 tests" que circula en documentación previa está desactualizado.
- **21 rutas de pantalla** en la app (20 en `App.jsx` más el Inicio en `/`), 20 secciones de permiso y 13 subsecciones de Configuración agrupadas en 7 secciones colapsables.

### E.12 Limitaciones conocidas

- La exportación del backend es PDF y Excel (XLSX): no hay exportación CSV.
- No hay updater, notificaciones del sistema, tray ni procesos secundarios.
- La sincronización no resuelve conflictos: la última escritura gana y no se descargan cambios desde la nube.
- La impresión Bluetooth solo funciona en la app Android; en escritorio queda la impresión WiFi ESC/POS o el diálogo del sistema.
- El panel web es de solo lectura y depende del último sync.

