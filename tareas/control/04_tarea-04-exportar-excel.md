# Tarea 04 · Exportar a Excel

- **Fecha:** 2026-12-21
- **Origen:** `tareas/Tareas nuevas/Tarea 04.md` (exportar los reportes como documento Excel).
- **Estado:** Implementada. Validación ejecutable: `cargo check` OK, `cargo test` 144 pasados / 0 fallidos y `cargo clippy --all-targets` OK (sin warnings en los archivos de esta tarea).
- **Archivos:** `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/excel.rs` (nuevo), `src-tauri/src/commands/excel.rs` (nuevo), `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/commands/pdf.rs`, `src-tauri/src/util.rs`; frontend: `src/utils/exportar.js` (nuevo), `src/i18n/translations.js`, `src/pages/Movimientos.jsx`, `src/pages/Merma.jsx`, `src/pages/Almacenes.jsx`, `src/pages/InventarioTienda.jsx`, `src/pages/InventarioGeneral.jsx`, `src/pages/MiCaja.jsx`, `src/pages/Reportes.jsx`, `src/pages/HistorialVentas.jsx`, `src/pages/Almanaque.jsx`, `src/pages/NegocioDetalle.jsx`.

## Plan

- [x] Generar XLSX real en el backend con `rust_xlsxwriter` (`src-tauri/src/excel.rs`).
- [x] Comando genérico `exportar_excel({ input })` con la misma forma de payload que `exportar_pdf` (`title`, `subtitle`, `columns: [{ header, align?, width? }]`, `rows`, `footer?`) en `src-tauri/src/commands/excel.rs`.
- [x] Registrarlo en `commands/mod.rs` y en el `invoke_handler` de `src-tauri/src/lib.rs`.
- [x] Compartir `sanitize_filename` en `src-tauri/src/util.rs` (antes vivía en `commands/pdf.rs`).
- [x] Helper de frontend `src/utils/exportar.js` que decide el comando (`exportar_pdf` / `exportar_excel`) según el formato.
- [x] Botón Excel en las 10 pantallas que ya exportan PDF: 15 puntos de exportación (Movimientos 1, Merma 1, Almacenes 1, Inventario Tienda 1, Inventario General 1, Existencias de MiCaja 1, Reportes 1, Historial Ventas 3, Almanaque 2, NegocioDetalle 3).
- [x] Claves i18n («Exportar Excel», «Resumen Excel», «Exportar venta Excel», «Excel guardado en: {ruta}») en `en` y `pt`.
- [x] Tests inline: nombre de hoja saneado, ancho de columna, ida y vuelta del XLSX con `calamine`, y `sanitize_filename`.
- [x] Validación ejecutable: `cargo check`, `cargo test` y `cargo clippy --all-targets`.

## Decisiones de alcance

- **XLSX real, no CSV:** decisión del usuario. Se usa `rust_xlsxwriter` 0.106.0.
- **Botón Excel en todas las pantallas que ya exportan PDF:** decisión del usuario. Cada pantalla arma un solo payload y `src/utils/exportar.js` elige el comando, así el Excel y el PDF muestran exactamente la misma tabla.
- La forma del payload es la del PDF; `ExcelColumn` acepta `align` y `width` opcionales (`#[serde(default)]`) para tolerar columnas que no los envíen, y `footer` es opcional en Excel (`#[serde(default)]`).
- `width` conserva el significado del PDF (proporción 0..1 del ancho de la tabla); en Excel se reparte un ancho total de 100 caracteres, limitado a 8..60 por columna.
- La hoja se nombra con el título saneado según las reglas de Excel (máx. 31 caracteres, sin `[]:*?/\`, sin el nombre reservado `History`).
- `sanitize_filename` se movió de `commands/pdf.rs` a `util.rs` para compartirlo entre PDF y Excel (mismo comportamiento, con test).
- El test de ida y vuelta usa `calamine` (ya era dependencia para la importación) como lector independiente del XLSX generado.

## Problemas detectados

### P-001 · Baja · Corregido/Documentado

- **Qué pasó:** se evaluó generar el XLSX artesanalmente con `zip` + `quick-xml` por falta de red para descargar una librería.
- **Dónde:** `src-tauri/src/excel.rs`.
- **Impacto:** más código propio y frágil para armar el paquete OOXML.
- **Acción:** finalmente se pudo agregar `rust_xlsxwriter` 0.106.0; el generador propio quedó descartado.

### P-002 · Baja · Abierto

- **Qué pasó:** el ancho de columna en Excel clampea a 8..60 caracteres, así que `width` fraccionales pequeños no guardan la proporción exacta del PDF.
- **Dónde:** `src-tauri/src/excel.rs` (`ancho_columna`, `ANCHO_MINIMO`/`ANCHO_MAXIMO`).
- **Impacto:** columnas muy angostas se ven más anchas que en el PDF; la proporción solo se respeta dentro del rango.
- **Acción:** documentado; es un límite práctico de Excel (un ancho menor a 8 no muestra el encabezado).

### P-003 · Baja · Abierto

- **Qué pasó:** el ancho automático por contenido no considera las celdas del footer (solo encabezado y filas).
- **Dónde:** `src-tauri/src/excel.rs` (cálculo de `contenido_max`).
- **Impacto:** un total del pie más largo que cualquier fila puede quedar recortado visualmente.
- **Acción:** documentado; el pie suele ser corto y numérico.

### P-004 · Baja · Abierto

- **Qué pasó:** las celdas de `rows`/`footer` más allá de `columns.len()` se descartan en silencio.
- **Dónde:** `src-tauri/src/excel.rs` (bucle de filas sobre `columns`, `footer.iter().take(columns.len())`).
- **Impacto:** un dato extra no aparece, sin error.
- **Acción:** documentado; es coherente con el contrato (las columnas definen la tabla) pero conviene saberlo al construir el payload.

### P-005 · Baja · Abierto

- **Qué pasó:** `footer` es opcional en `ExportExcelInput` (`#[serde(default)]`) pero obligatorio en `ExportPdfInput`.
- **Dónde:** `src-tauri/src/commands/excel.rs` frente a `src-tauri/src/commands/pdf.rs`.
- **Impacto:** inconsistencia menor entre comandos gemelos.
- **Acción:** documentado; alineado con el contrato del frontend (el helper siempre envía `footer`, pero Excel tolera que falte).

### P-006 · Baja · Abierto

- **Qué pasó:** `bytes.len() < 4` es redundante con `starts_with(b"PK")` (una cadena de menos de 4 bytes no puede empezar por «PK»).
- **Dónde:** `src-tauri/src/commands/excel.rs` (validación de la firma del XLSX).
- **Impacto:** cosmético, sin efecto funcional.
- **Acción:** documentado; se conserva por simetría con la validación del PDF (`bytes.is_empty()`).

### P-007 · Baja · Abierto

- **Qué pasó:** la exportación Excel reutiliza el payload del PDF, así que la alineación de columnas y los tipos van como strings.
- **Dónde:** `src-tauri/src/excel.rs` (`write_string` / `write_string_with_format`).
- **Impacto:** Excel no interpreta importes ni cantidades como números: no se pueden sumar ni ordenar numéricamente en la hoja.
- **Acción:** documentado; si se quiere Excel «de verdad» con números y fórmulas hay que tipar las celdas en el contrato (por ejemplo `rows` como JSON y no `Vec<String>`).

### P-008 · Baja · Abierto

- **Qué pasó:** el proyecto no tiene framework de tests JS.
- **Dónde:** verificación del frente (`src/utils/exportar.js` y las 10 pantallas).
- **Impacto:** la integración del botón Excel no tiene tests automáticos; se valida con build + revisión estática.
- **Acción:** documentado; queda pendiente si se incorpora un framework de tests al frontend.

## Validación ejecutable

- `cargo check`: OK (1 warning preexistente, `incluir_mermas` sin leer en `src/commands/expenses.rs:97`, ajeno a esta tarea).
- `cargo test`: OK (144 pasados, 0 fallidos, 0 ignorados; `Finished test profile [unoptimized] target(s) in 16m 46s`; el binario `main.rs` y los doc-tests corren 0 tests).
- `cargo clippy --all-targets`: OK (`Finished dev profile [unoptimized] target(s) in 59.99s`). 71 warnings en la lib + 6 adicionales en los targets de test, todos preexistentes en otros módulos; ninguno en `src/excel.rs`, `src/commands/excel.rs`, `src/util.rs` ni `src/commands/pdf.rs`.
- **Entorno:** sandbox Alpine Linux (musl) sin librerías GTK/WebKit; se instalaron `pkgconf`, `glib-dev`, `gtk+3.0-dev`, `webkit2gtk-4.1-dev`, `libsoup3-dev`, `librsvg-dev` y `openssl-dev`. El `target/` original vive en el directorio compartido vboxsf, donde rustc quedó escribiendo un archivo temporal que crecía sin límite (29+ GB); por eso la validación usó un `CARGO_TARGET_DIR` local (`/root/vb-target`) y debuginfo desactivada (`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`). Toolchain: rustc/cargo 1.100.1.
