# Documentación desactualizada o inconclusa

## Verificado contra el código el 2026-12-18

### `Resumen.md` §8 Sistema de licencias (líneas ~443-467)
- La ayuda del CLI no incluye `--cajas-extra`.
- El ejemplo del JSON de licencia no incluye `cajas_extra` (campo firmado opcional, al final).
- Acción: actualizar el bloque de comandos y el ejemplo.

### `license-cli/mobile/README.md` (líneas ~35-48)
- El contrato de `data` lista `{ cliente, fingerprint, emitida, expira, features, fingerprint_method }` y no menciona `cajas_extra: Option<u32>` (omitido si es `None`).
- Acción: agregar el campo y la nota de que las licencias legacy no lo traen.

## Pendiente por revisar

- `README.md`, `Changes.md`, `resumen_de_app.md`, `INSTALACION_LINUX.md` y `supabase/README.md` no se auditaron contra el código en esta ronda.
- Los documentos de `tareas/cajas-wifi/02..06` describen trabajo aún no implementado (no son desactualización, sino plan pendiente).
