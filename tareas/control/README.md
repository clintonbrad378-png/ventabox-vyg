# Control de tareas

Registro de avance y de problemas encontrados durante la resolución de las tareas de `tareas/Tareas nuevas/`.

## Convenciones

- Un archivo por tarea: `NN_tarea-NN-nombre-corto.md` (por ejemplo `01_tarea-01-contabilidad-billetes.md`).
- Los problemas usan IDs `P-NNN` por tarea (P-001, P-002, …). Un ID no se reutiliza ni se renumera.
- Severidad:
  - `Alta`: rompe el flujo, pierde datos o deja la app inutilizable.
  - `Media`: funciona pero con riesgo, inconsistencia o resultado engañoso.
  - `Baja`: detalle, mejora o situación poco frecuente.
- Estado: `Abierto` o `Corregido` (con referencia a la tarea o commit que lo corrige).
- Cada entrada indica: qué pasó, dónde, impacto y acción tomada o pendiente.
- Las entradas no se borran: si un problema se corrige, se marca `Corregido` y se conserva el historial.

## Índice

- `01_tarea-01-contabilidad-billetes.md` — Tarea 01: Contabilidad de billetes en MiCaja.
- `02_tarea-02-existencias-columnas.md` — Tarea 02: Existencias del día (entradas, traslados, precio) y catálogo de unidades de medida.
- `03_tarea-03-exportar-existencias-pdf.md` — Tarea 03: Exportar Existencias del día a PDF.
- `04_tarea-04-exportar-excel.md` — Tarea 04: Exportar a Excel (comando genérico `exportar_excel` y botón Excel en las pantallas que exportan PDF).
- `06_tarea-06-pantalla-blanca-android.md` — Tarea 06: Pantalla blanca en Android (Lenovo TB-X505F); `build.target` es2015, polyfills y manejo de errores visible.
