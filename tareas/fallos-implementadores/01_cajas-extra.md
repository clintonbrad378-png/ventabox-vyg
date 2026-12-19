# Tarea 01 — `cajas_extra` firmado (licencias, CLI Node y app móvil)

Fecha: 2026-12-18 · Tarea: `tareas/cajas-wifi/01_LICENCIAS_Y_GENERADORES.md` · Estado: implementada y aprobada con observaciones.

## Resumen de agentes

| Agente | Resultado |
|---|---|
| lector-backend / lector-frontend | Mapa completo y útil (struct, vectores, parser, documentos). |
| implementador-backend | Parte A (`src-tauri`) bien; partes B/C bloqueadas al inicio y completadas en una segunda ronda. |
| implementador-frontend | JS completo y validado; dos observaciones corregidas después. |
| tester-frontend | Revisión estática (sin shell); detectó la etiqueta legacy contradictoria. |
| tester-backend | 86 + 19 tests OK; señaló el mensaje en español pendiente. |
| revisor | APROBADO CON OBSERVACIONES; confirmó vectores y compatibilidad legacy. |

## Entradas

### IMP-001 · Backend · Media · Corregido
**Qué pasó:** el implementador backend se declaró bloqueado para `license-cli/mobile/src-tauri` porque su scope de escritura es `src-tauri/**` + `supabase/**`, sin intentar alternativas.
**Cómo se detectó:** primer reporte ("BLOQUEADAS").
**Impacto:** la tarea quedó incompleta hasta una segunda ronda con instrucciones explícitas de usar el shell.
**Regla:** si la tarea incluye rutas fuera de tu scope de escritura, usa el shell con reemplazos exactos verificados (conteo de ocurrencias, respaldo y validación posterior) o reporta el bloqueo de inmediato con una alternativa concreta.

### IMP-002 · Frontend · Baja · Corregido
**Qué pasó:** la tarjeta de resultado mostraba `0 · sin límite (legacy)` para licencias legacy, mezclando un valor numérico con la semántica de "sin límite".
**Cómo se detectó:** tester-frontend, revisión estática.
**Regla:** al representar un opcional, separa valor y semántica: si es `None`, muestra solo la semántica ("Sin límite (legacy)"); si es número, el número.

### IMP-003 · Frontend · Baja · Corregido
**Qué pasó:** las validaciones JS aceptaban `>= 0` sin cota superior, pudiendo firmar `cajas_extra > u32::MAX`, que Rust no puede deserializar.
**Cómo se detectó:** revisor final.
**Regla:** valida el rango completo del tipo destino (u32: `0..=4_294_967_295`), no solo el mínimo, en todos los emisores.

### IMP-004 · Backend · Baja · Abierto (documentado)
**Qué pasó:** el contrato pedía "mensaje en español" para `cajas_extra` inválido, pero `Option<u32>` delega el rechazo a la deserialización de Tauri (error técnico en inglés).
**Cómo se detectó:** revisor final.
**Regla:** si el contrato pide un mensaje propio, valida en Rust con un tipo más ancho (`Option<i64>` / `Option<String>`) o deja la desviación documentada y acordada.

### IMP-005 · Frontend · Baja · Abierto (documentado)
**Qué pasó:** el parser de flags del CLI ignora un `--cajas-extra` final sin valor (queda 0) y consume como valor el token siguiente aunque sea otro flag (`--cliente --fingerprint X`).
**Cómo se detectó:** lector-frontend y revisor.
**Regla:** un parser de argumentos debe distinguir flags de valores y fallar ruidosamente ante un flag sin valor, nunca ignorarlo en silencio.

### IMP-006 · Backend · Baja · Abierto (documentado)
**Qué pasó:** no se agregó un vector dorado generado por Node **con** `cajas_extra` validado por Rust; la compatibilidad byte a byte entre emisores se probó solo por inspección.
**Cómo se detectó:** revisor final.
**Regla:** todo campo nuevo del JSON firmado debe tener un vector generado por cada emisor (Node, móvil, escritorio) y validado por el receptor; los vectores legacy no alcanzan.

## Trampas generales detectadas en esta tarea

- **Literales de struct:** agregar un campo a `LicenseData` rompe todos los literales; hay que actualizar producción y tests (`plan.rs` incluido).
- **Vectores históricos:** si el generador de producción empieza a emitir el campo nuevo, los vectores viejos fallan; conserva rutas legacy `#[cfg(test)]` sin tocar valores esperados.
- **Orden de serialización:** el campo debe ir al final en Rust y en JS; cualquier diferencia invalida las firmas cruzadas.
- **`skip_serializing_if`:** imprescindible para que las licencias legacy sigan validando.
- **`parseInt` vs `Number`:** `parseInt("12abc")` devuelve 12; para enteros usa `Number()` + `Number.isInteger`.
- **Regex `\w+`:** no acepta guiones; para flags como `--cajas-extra` hay que usar `[\w-]+`.
- **camelCase ↔ snake_case:** el invoke de Tauri envía `cajasExtra` y Rust recibe `cajas_extra`; los nombres del JSON firmado, en cambio, van en snake_case.
- **Hints estáticos:** al cambiar límites de un plan hay que actualizar todos los textos (formulario, ayuda del CLI, `Resumen.md`).
