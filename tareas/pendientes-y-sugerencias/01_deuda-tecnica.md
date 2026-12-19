# Deuda técnica abierta

## Tarea 01 (cajas_extra) — 2026-12-18

| ID | Severidad | Item | Detalle |
|---|---|---|---|
| DT-01 | Baja | Mensaje en español en `crear_licencia` | Con `cajas_extra: Option<u32>`, un invoke externo con negativo/entero devuelve el error de deserialización de Tauri en inglés. La UI valida antes. |
| DT-02 | Baja | `--cajas-extra` sin valor | Si es el último token, el parser lo ignora y usa 0 en silencio. |
| DT-03 | Baja | Pestaña Validar del móvil | No muestra plan ni cajas extra (opcional según el contrato). |
| DT-04 | Baja | Historial del móvil | No guarda `plan` ni `cajas_extra` como campos; solo dentro del `json` firmado. |
| DT-05 | Media | Sin tests JS | El CLI Node y el frontend móvil no tienen tests automatizados (parser, validaciones, orden del JSON). |
| DT-06 | Media | Sin vector dorado con `cajas_extra` | Los 3 vectores históricos son legacy; falta uno generado por Node con el campo y validado en Rust. |
| DT-07 | Baja | `commands.rs::crear_licencia` | Sin test del default `None → 0` ni del rechazo de valores inválidos. |

## Preexistente (ajeno a la Tarea 01)

- `src-tauri`: ~71 warnings de clippy en la lib y ~77 con `--all-targets` en módulos no tocados (expenses, database, sales, lan, escpos…); 1 warning de `cargo check` (`incluir_mermas` sin uso en `commands/expenses.rs`). No se corrigieron por estar fuera de alcance.
