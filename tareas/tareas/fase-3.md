# Fase 3: Ventas y anulaciones

## Tareas
- Sumar puntos dentro de la transacción de la venta, sin anidar transacciones.
- Revertir al anular. El saldo puede quedar negativo.
- Si los puntos ya se canjearon, crear el aviso pendiente.
- Aplicar lo aprobado para `resetear_ventas_dia`.
- Con el módulo desactivado, no cambiar nada.

## Terminado cuando
Pasan los tests: no suma dos veces, anulación, anulación tras canje (preparando el canje como dato de prueba) y módulo desactivado. El usuario revisa el diff.
