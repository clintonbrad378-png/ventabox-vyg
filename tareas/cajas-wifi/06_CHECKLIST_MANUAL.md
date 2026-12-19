# Checklist manual de entrega — Tarea 06

**Instrucciones:** marcar `[x]` solo con evidencia (pantalla o nota). Debajo de cada ítem anotar `Evidencia:` con la captura, pantalla o nota que demuestre el resultado. Dejar `[ ]` y el campo vacío si no se ha probado.

## Checklist manual de negocio (PC + teléfono)

- [ ] 1. **Demo nueva**: activar demo en equipo limpio; verificar Plan Básico, `cajas_extra=0`, PC + 1 móvil permitido; el segundo móvil nuevo se rechaza con `CAJAS_LIMITE` y no queda registrado.
  Evidencia:

- [ ] 2. **Negocio extra vacío**: crear negocio extra en PC; asignar el primer teléfono a ese negocio (sin productos); sincronizar teléfono; comprobar que su inventario queda sin stock (conserva historial de ventas/movimientos), que no ve productos de la tienda principal y que puede registrar/sincronizar sin descontar la tienda principal.
  Evidencia:

- [ ] 3. **Negocio extra con stock**: transferir productos al negocio en PC; sincronizar teléfono; comprobar que ve solo esos productos con cantidades/precios del negocio; vender en teléfono; enviar ventas por WiFi y verificar que entran a `negocio_sales`/`negocio_inventory` y no a la caja/inventario principal.
  Evidencia:

- [ ] 4. **Teléfono sin asignar / principal**: comportamiento clásico de ventas/catálogo de tienda principal intacto.
  Evidencia:

- [ ] 5. **Bloqueo por licencia**: con 2 móviles registrados y `cajas_extra=0`, verificar que el más nuevo queda `bloqueado_licencia`; sus ventas se rechazan con mensaje claro y no caen a la tienda principal; “Mantener activa” intercambia el bloqueo con el activo más antiguo y el bloqueado anterior deja de operar; el nuevo activo vende a su negocio/principal según asignación.
  Evidencia:

- [ ] 6. **Renovación con menos cupo (Opción A)**: activar licencia con `cajas_extra` menor; comprobar que no se borran cajas/ventas/inventario, que las más antiguas quedan activas, que la UI avisa cuántas quedaron bloqueadas y que se pide mayor `cajas_extra` o nueva licencia.
  Evidencia:

- [ ] 7. **Subir cupo**: activar licencia con mayor `cajas_extra`; comprobar que se desbloquean automáticamente las cajas bloqueadas por licencia más antiguas hasta llenar cupo.
  Evidencia:

- [ ] 8. **Plan Pro**: licencia Pro con `cajas_extra=0` mantiene límite de 1 móvil; con `cajas_extra=1` permite 2 móviles y quita límites de negocios/almacenes. Plan Básico con `cajas_extra=2` permite 3 móviles pero mantiene límite de 1 negocio/almacén extra.
  Evidencia:

- [ ] 9. **Legacy**: licencia vieja sin `cajas_extra` sigue funcionando con móviles ilimitados; al renovar por una nueva con `cajas_extra` se aplica el nuevo cupo conservando datos.
  Evidencia:

- [ ] 10. **Licencia vencida/inválida**: no debe alterar bloqueos existentes ni permitir operaciones fuera del comportamiento actual.
  Evidencia:

## Resultado de pruebas automáticas

- Fecha: 2026-12-19
- `cargo test` (src-tauri): 130 passed; 0 failed
- `cargo test` (license-cli/mobile): 19 passed; 0 failed
- `node --check license-cli/index.mjs`: OK (exit 0)
- `npm run build`: OK (exit 0; advertencia preexistente de chunk > 500 kB)
- APK por GitHub Actions: pendiente (requiere push autorizado)
- Checklist manual de negocio: pendiente de completar en PC + teléfono
