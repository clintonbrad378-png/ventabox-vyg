# Fase 2: Datos y puntos (solo Rust)

## Tareas
- Migraciones propias (`vyg_migraciones`): clientes, movimientos, productos sin puntos, premios, avisos y configuración.
- Índice único `(venta_id, tipo)` y teléfono único.
- Cálculo de puntos, vencimiento a 15 días y reinicio del plazo.
- Registrar los vencimientos como movimientos, antes de sumar.

## No hacer
Enganchar con ventas ni crear pantallas.

## Terminado cuando
Pasan los tests de cálculo, "sin puntos", vencimiento, reinicio y migración sobre una copia con datos.
