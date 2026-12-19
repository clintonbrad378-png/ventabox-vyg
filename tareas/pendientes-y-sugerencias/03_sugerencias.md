# Sugerencias

Ordenadas por costo/beneficio. No implican compromiso de implementación.

## Tests y CI
1. Tests del CLI Node con `node:test`: parser de flags (guiones, flag sin valor, valores inválidos), default 0 y orden del JSON firmado.
2. Vector dorado compartido: generar una licencia con `--cajas-extra=2` desde Node y validarla en el test de Rust; repetir para el móvil.
3. Harness mínimo de tests JS para la app móvil (Vitest) cubriendo la validación de `cajasExtra` y el hint.
4. CI que corra `cargo test --offline` en ambos crates, `node --check` y `npm run build`.

## Licencias y cajas
5. Validar `cajas_extra` en Rust con `Option<i64>` para devolver mensaje en español ante negativos (o documentar formalmente el error de Tauri).
6. Parser de flags estricto: error si un flag no tiene valor o si el valor parece otro flag.
7. Guardar `plan` y `cajas_extra` en `EntradaHistorial` como campos opcionales con `#[serde(default)]` (sin perder historiales viejos).
8. Mostrar plan y cajas extra en la pestaña Validar y en el historial.
9. Fuente única del contrato `LicenseData`: hoy está replicado en escritorio, móvil y Node; documentarlo en un solo `.md` de referencia o generarlo.
10. Documentar `--cajas-extra` en `Resumen.md` y en la ayuda del CLI.

## Proceso de agentes
11. Antes de cerrar una tarea con campo firmado nuevo: actualizar TODOS los generadores, vectores y documentación en la misma ronda.
