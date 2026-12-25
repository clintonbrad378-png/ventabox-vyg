# AGENTS.md: Parche "Vuelve y gana" (VentaBox)

Módulo opcional de puntos (nombre editable) para **un solo cliente**. Stack: Tauri v2, Rust, React, TypeScript, Tailwind, SQLite.

## Antes de programar

1. Revisa el proyecto y respeta su estructura y estilos.
2. Muestra un plan corto, con los puntos de enganche en el código existente, y **espera aprobación**.

## Git

- Si hay cambios sin guardar, detente y avisa.
- Trabaja y haz commits solo en `parche/vuelve-y-gana`, creada desde `main`.
- Nunca modifiques `main`, ni hagas merge o push hacia `main`.
- La versión del cliente se genera desde esta rama.

## Aislamiento

- Código del módulo en `src-tauri/src/vuelve_y_gana/` y `src/features/vuelve-y-gana/`.
- En código existente, solo enganches mínimos: registro de comandos, ruta o menú, venta y anulación.
- Solo tablas nuevas con prefijo `vyg_`. No alteres las tablas actuales.
- Migraciones con control propio (`vyg_migraciones`), sin borrar datos.
- Con el módulo desactivado, la app se comporta igual que antes.
- Funciona sin internet.
- Prueba siempre sobre una **copia** de la base de datos, con un `identifier` de desarrollo distinto (`tauri.vyg-dev.conf.json`). No cambies el `identifier` de producción.
- `tauri.conf.json` genera NSIS. Si se genera `.msi`, la versión no puede llevar sufijos con letras.

## Reglas de puntos

- 2 puntos por cada 100 CUP **completos** de productos que suman.
- Mismo precio y puntos en efectivo y transferencia.
- Los productos "sin puntos" no suman, y se avisa desde el principio de la venta.
- Vencen a los 15 días. Cada compra reinicia el plazo.
- Los puntos vencidos se eliminan antes de sumar los nuevos.
- Se cambian por premios, nunca por dinero.

| Puntos | Compras aprox. de 1.000 CUP | Costo máximo del premio |
|---|---|---|
| 100 | 5 | 100 CUP |
| 250 | 13 | 250 CUP |
| 500 | 25 | 500 CUP |

## Flujo de venta

1. Buscar al cliente por teléfono (único) o registrarlo desde la venta.
2. Tomar monto y método de pago. Si es transferencia, confirmar que entró.
3. Sumar puntos y calcular el vencimiento.
4. Mostrar a quién avisar tres días antes de vencer.
5. Desde 100 puntos, permitir "Canjear" y descontar los puntos del premio.

## Anulación con puntos ya canjeados

- La anulación procede y revierte los puntos de esa venta. El saldo puede quedar negativo.
- El caso queda **pendiente de revisión** y bloquea nuevos canjes de ese cliente hasta que el dueño lo resuelva.
- Avisa en el momento a quien anula y muestra el aviso en el panel del dueño hasta resolverlo.
- El aviso explica qué pasó: cliente, venta anulada, puntos revertidos, premio canjeado, saldo actual, usuario y fecha.
- Solo el dueño corrige. Se guarda quién, cuándo, cuánto y por qué.

## Integridad

- Venta y puntos en **la misma transacción**. Usa `with_transaction` y pasa la conexión al módulo. No anides transacciones.
- Índice único sobre `(venta_id, tipo)`: una venta no suma ni se revierte dos veces.
- Cada movimiento (suma, canje, vencimiento, reversión, corrección) guarda fecha y usuario.
- Revisa `resetear_ventas_dia` y cualquier otra ruta que borre ventas. Propón en el plan qué pasa con sus puntos.
- Los permisos del dueño se validan en Rust, no solo en la interfaz.

## Panel del dueño

- Clientes que volvieron y clientes por vencer.
- Puntos sin canjear y máximo a deber en premios (1 CUP por punto).
- Efectivo y saldo de transferencia por separado.
- Pérdida estimada al sacar ese saldo (25 %, editable).
- Avisos pendientes de revisión.
- Activar o desactivar el módulo y editar su nombre.

## Pruebas requeridas

- Cálculo de puntos, incluidos productos "sin puntos".
- Vencimiento y reinicio del plazo.
- Canje.
- Anulación, incluida la de puntos ya canjeados y su aviso.
- Permisos del dueño.
- Migraciones sobre una copia con datos, y app con el módulo desactivado.

## Trabajo por fases

- Las fases están en `docs/vyg/fase-N.md` y el avance en `docs/vyg/PLAN-VYG.md`.
- Al empezar, lee este archivo, `PLAN-VYG.md` y **solo** la fase que te pidan.
- No empieces la siguiente fase por tu cuenta.
- No toques código fuera del plan sin avisar.
- No avances si la fase anterior no está aprobada.
- Al terminar: ejecuta los tests, anota en `PLAN-VYG.md` lo hecho, lo pendiente y las decisiones, haz commit y detente.

## Prueba piloto del cliente (aplica a las fases 2, 4 y 5)

- Primer mes: 20 clientes y solo el premio de 100 puntos.
- Cada premio se puede activar o desactivar. Al inicio, los de 250 y 500 están desactivados.
- El panel muestra clientes inscritos (de 20) y cuántos volvieron. El 20 es una meta, no un bloqueo.
- "Volvió": tiene una segunda compra, en un día distinto, dentro de los 15 días de la anterior. Confirmar en el plan.
- Los productos "sin puntos" son los de muy poca ganancia. Los elige el dueño.

## Hallazgos del código (verificar en la fase 1)

Rutas relativas a `src-tauri/src/`. Este apartado concreta las reglas anteriores.

| Qué | Dónde | Qué hacer |
|---|---|---|
| Venta | `commands/sales.rs` `crear_venta` | Sumar puntos en su transacción |
| Anulación | `commands/sales.rs` `deshacer_venta` | Revertir |
| Reset del día | `commands/dashboard.rs` `resetear_ventas_dia` | Revertir: restaura stock, es una anulación |
| Limpiar historial | `commands/history.rs` `limpiar_historial_ventas`, `sync.rs` (borrado por fechas) | No revertir: es limpieza, los puntos se conservan |
| Crédito | `cobrar_venta_credito`, `editar_venta_credito`, `cancelar_venta_credito` | Por ahora no da puntos, ni al vender ni al cobrar |
| Ventas por WiFi | `commands/lan.rs` `importar_venta` | Fuera de la primera versión (aprobado) |
| Mi Cadena | `commands/cadena.rs` `registrar_venta_negocio` | Fuera de la primera versión (aprobado) |

- Las tablas `vyg_` no llevan clave foránea hacia `sales`, para no bloquear los borrados.
- Dueño = usuario activo con `es_gerente=1`. El PIN se pide solo al entrar a la sección «Vuelve y gana» y se verifica en Rust; Rust crea la sesión y las correcciones usan esa sesión, sin volver a pedir el PIN. Al salir se cierra la sesión. Exigir que el dueño tenga PIN.
- "Puntos" ya se usa para los puntos de venta WiFi (`WifiPuntos`). Usar siempre el prefijo `vyg` en código.
- Migraciones actuales: `schema_migrations` (hasta la 39). No usar esa numeración.
- Comprobar si el respaldo y la sincronización en la nube incluyen las tablas `vyg_`.
