# Tarea 06 — Pruebas, build, APK por GitHub Actions y checklist manual

## Objetivo
Verificar de punta a punta que no se rompió ninguna licencia existente ni flujo previo, que el backend Rust y emisores móviles compilan/pasan pruebas, que el frontend compila y que el APK se valida mediante GitHub Actions (sin instalar Android localmente).

## 1. Pruebas automáticas locales
Ejecutar y documentar resultados:
```bash
cd src-tauri && cargo test --offline
cd license-cli/mobile/src-tauri && cargo test --offline
node --check license-cli/index.mjs
npm run build
```
- Advertencia preexistente conocida: `ExpenseFilters::incluir_mermas` (Rust). No confundir con errores nuevos; documentar si aparece.
- Si `cargo test --offline` falla por dependencias no cacheadas, registrar el error exacto y coordinar con el entorno; no saltar pruebas sin avisar.

## 2. Casos de prueba backend imprescindibles
Confirmar que existan y pasen (agregar los que falten en las tareas 01–04):
### Licencias / firma
- [ ] Demo generada y validada: `cajas_extra == Some(0)`, `es_pro() == false`, límite PC + 1 móvil.
- [ ] Licencia nueva `Some(0)` y `Some(n)` firmadas por CLI Node, app móvil y app de escritorio; JSON incluye `cajas_extra` al final.
- [ ] Licencia legacy (sin `cajas_extra`): válida y sin límite de cajas.
- [ ] Alterar `cajas_extra` (agregar/quitar/cambiar) invalida la firma.
- [ ] Vectores `SIG_B64`, `SIG2_B64`, `SIG_PRO_B64` siguen idénticos (legacy).
- [ ] `--cajas-extra` en CLI Node: default 0, acepta enteros >= 0, rechaza negativos/decimales/texto.

### Base de datos / plan / cupo
- [ ] Migración v37 agrega `bloqueado_licencia`; base v36 existente migra sin perder datos.
- [ ] Cupo `Some(0)` = máximo 1 móvil (PC + 1 total 2); `Some(n)` = máximo `1+n` móviles / total `2+n`.
- [ ] Cupo aplica igual en Básico y Pro; `es_pro` solo cambia límites de negocios/almacenes.
- [ ] Bajar cupo conserva todas las filas/ventas/inventario; bloquea por licencia el excedente (más nuevos) y mantiene los más antiguos activos.
- [ ] Subir cupo o liberar una caja desbloquea por licencia las más antiguas hasta llenar cupo.
- [ ] “Mantener activa” con cupo lleno intercambia con la caja activa más antigua; con cupo libre desbloquea; no toca `bloqueado` plan/negocio.
- [ ] Puntos de tienda principal consumen cupo y pueden quedar `bloqueado_licencia=1`.
- [ ] Negocio bloqueado/inactivo marca `bloqueado=1` en sus puntos; principal siempre `bloqueado=0`.
- [ ] `estado_cajas`: usadas, disponibles, bloqueadas_licencia, bloqueadas_plan, bloqueadas, registradas, legacy, cajas_extra, total/moviles.
- [ ] Licencia vencida/inválida no modifica bloqueos existentes.

### Registro y operación LAN
- [ ] Dispositivo nuevo con cupo lleno: `/api/ping`, `/api/ventas`, `/api/catalogo` (y `lan_asignar_punto`) rechazan con código `CAJAS_LIMITE` y mensaje claro; no se crea fila `wifi_puntos` ni entrada en memoria/evento.
- [ ] Dispositivo existente bloqueado por licencia: registro/contacto se actualiza; `/api/ventas` rechaza cada venta con `CAJA_BLOQUEADA_LICENCIA`; no se descuenta tienda principal; `subida_lan` queda pendiente (0); `/api/catalogo` devuelve 400 con código/mensaje.
- [ ] Punto bloqueado por plan/negocio: venta rechazada con `WIFI_BLOQUEADO`, no cae a principal.
- [ ] Punto asignado a negocio activo: venta importa a `negocio_sales`/`negocio_inventory` y no toca `sales`/`store_inventory` principal; catálogo trae solo su negocio.
- [ ] Punto de tienda principal: comportamiento actual de ventas/catálogo principal.
- [ ] `http_post_json`/`enviar_ventas_interno` propagan código y mensaje en errores/detalles.
- [ ] `lan_eliminar_punto` libera cupo y desbloquea la caja bloqueada por licencia más antigua.
- [ ] `lan_asignar_punto` usa `dispositivoId` correcto y no aplica límites viejos de “1 punto extra Básico”.

### Catálogo / teléfono
- [ ] `/api/catalogo` devuelve `ambito` (`negocio`/`principal`), `negocio_id` y `negocio`.
- [ ] Negocio vacío en teléfono con productos/stock previos de tienda principal: tras sincronizar, productos locales inactivos, `store_inventory.cantidad = 0` en todas las filas, sin borrar filas/productos/ventas/historial.
- [ ] Negocio con stock: el teléfono refleja exactamente cantidades/precios del negocio; productos ausentes quedan inactivos y stock 0; no conserva stock principal.
- [ ] Productos del negocio con cantidad 0 o precio 0 se aplican correctamente (no se omite el ajuste).
- [ ] Ámbito principal conserva el comportamiento actual (catálogo vacío no vacía base local).
- [ ] `SincroResultado` y evento `lan-catalogo-aplicado` incluyen ámbito/metadatos.
- [ ] En teléfono, la sincronización posterior tras asignación a negocio vacío deja la tienda sin stock principal.

### Frontend / UI
- [ ] `WifiPuntos.jsx`: `estado_cajas` visible, distingue legacy vs licencia con cupo, muestra usadas/bloqueadas/registradas, botón “Mantener activa” solo cuando corresponde (`bloqueado_licencia && !bloqueado_plan`), refresca tras acciones.
- [ ] Aviso de renovación con menos cupo en `WifiPuntos` y `LicenseSection`: indica cuántas cajas quedaron bloqueadas y que se requiere mayor `cajas_extra`/nueva licencia; no dice que se borraron datos.
- [ ] `LicenseSection` muestra cajas extra/total/usadas/bloqueadas y demo con `cajas_extra=0`.
- [ ] `WifiSection`/`WifiCajaCard` muestran en línea correctamente usando `d.en_linea` del backend; resumen de sincronización indica negocio cuando ámbito = negocio.
- [ ] No hay textos nuevos en inglés; no se modificaron traducciones EN/PT innecesariamente.
- [ ] `npm run build` sin errores.

## 3. Validación del APK mediante GitHub Actions
- No instalar toolchains Android ni Gradle localmente.
- Verificar que el workflow `.github/workflows/build-android.yml` exista y dispare la compilación del APK (push/manual según corresponda).
- Hacer commit/push de los cambios a la rama correspondiente (solo cuando el usuario lo autorice) y monitorear el run en GitHub Actions; si falla, leer logs y corregir, sin intentar build Android local.
- Confirmar que el APK generado incluya los cambios de licencia/WiFi y que la app móvil emisora de licencias (si aplica workflow propio) compile.

## 4. Checklist manual de negocio (en PC + teléfono)
1. **Demo nueva**: activar demo en equipo limpio; verificar Plan Básico, `cajas_extra=0`, PC + 1 móvil permitido; segundo móvil nuevo se rechaza con `CAJAS_LIMITE` y no queda registrado.
2. **Negocio extra vacío**: crear negocio extra en PC; asignar el primer teléfono a ese negocio (sin productos en él); sincronizar teléfono; comprobar que su inventario de tienda queda vacío de stock (conserva historial de ventas/movimientos), que no ve productos de la tienda principal y que puede seguir registrando/sincronizando sin descontar la tienda principal.
3. **Negocio extra con stock**: transferir productos al negocio en PC; sincronizar teléfono; comprobar que ve solo esos productos con cantidades/precios del negocio; vender en teléfono; enviar ventas por WiFi y verificar que entran a `negocio_sales`/`negocio_inventory` y no a la caja/inventario principal.
4. **Teléfono sin asignar / principal**: comportamiento clásico de ventas/catálogo de tienda principal intacto.
5. **Bloqueo por licencia**: con 2 móviles registrados y `cajas_extra=0`, verificar que el más nuevo queda `bloqueado_licencia`; sus ventas se rechazan con mensaje claro y no caen a la tienda principal; “Mantener activa” intercambia el bloqueo con el activo más antiguo y el bloqueado anterior deja de operar; el nuevo activo vende a su negocio/principal según asignación.
6. **Renovación con menos cupo (Opción A)**: activar licencia con `cajas_extra` menor; comprobar que no se borran cajas/ventas/inventario, que las más antiguas quedan activas, que la UI avisa cuántas quedaron bloqueadas y que se pide mayor `cajas_extra` o nueva licencia.
7. **Subir cupo**: activar licencia con mayor `cajas_extra`; comprobar que se desbloquean automáticamente las cajas bloqueadas por licencia más antiguas hasta llenar cupo.
8. **Plan Pro**: licencia Pro con `cajas_extra=0` mantiene límite de 1 móvil; con `cajas_extra=1` permite 2 móviles y quita límites de negocios/almacenes. Plan Básico con `cajas_extra=2` permite 3 móviles pero mantiene límite de 1 negocio/almacén extra.
9. **Legacy**: licencia vieja sin `cajas_extra` sigue funcionando con móviles ilimitados; al renovar por una nueva con `cajas_extra` se aplica el nuevo cupo conservando datos.
10. **Licencia vencida/inválida**: no debe alterar bloqueos existentes ni permitir operaciones fuera del comportamiento actual.

## Criterios de aceptación
- Todos los comandos de prueba locales pasan o sus fallos están justificados como preexistentes/entorno.
- Workflow de APK ejecutado y exitoso (o incidencia documentada con logs).
- Checklist manual completada por el usuario/tester con evidencia (pantallas o notas).
