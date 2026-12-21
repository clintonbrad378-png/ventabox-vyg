# Tareas pendientes

Fecha: 2026-12-21 · Estado general: T01-T05 y T07 cerradas; T06 abierta (no reproducible en este entorno).

---

## 1. Validación general

HECHA en este entorno:

- `cargo check`: OK.
- `cargo test`: 154/154.
- `cargo clippy`: solo warnings preexistentes de otros módulos.
- `npm run build`: OK (solo el warning preexistente de chunk > 500 kB).

Nota: `node_modules` estaba instalado para musl y se regeneraron los binarios gnu con `npm install`.

---

## 2. Tarea 04 - Exportar Excel

CERRADA.

- Validación re-ejecutada tras la ronda XLSX.
- Revisión final del revisor: APROBADA CON OBSERVACIONES (corregidas).
- Control: `tareas/control/04_tarea-04-exportar-excel.md`.

---

## 3. Tarea 05 - Existencias por almacén

CERRADA.

- UI «Resumen del día» en Almacenes (Inicio / Entradas / Merma / Salidas / Final / Unidad / P. Costo).
- Control: `tareas/control/05_tarea-05-existencias-almacen.md`.
- Decisión del usuario: se acepta Inicio estimado por reversión hasta tener snapshot.

---

## 4. Tarea 06 - Pantalla blanca en Android

ABIERTA. No reproducible en este entorno.

Pendiente:
- Probar el APK en la tablet Lenovo TB-X505F y revisar `errores.log` del dispositivo.
- Decidir si se exige WebView actualizado o se degrada el CSS (Tailwind 4 emite `@layer`/`@property`/`oklch`).
- Valorar un build debug con devtools para diagnosticar.
- Control: `tareas/control/06_tarea-06-pantalla-blanca-android.md`.

---

## 5. Tarea 07 - Medios básicos del local

CERRADA.

- Backend: `src-tauri/src/commands/medios.rs` (7 comandos), migración v39, sección `medios-basicos`.
- Frontend: `src/pages/MediosBasicos.jsx`.
- Control: `tareas/control/07_tarea-07-medios-basicos.md`.
- Decisiones del usuario: el gasto va solo a `business_expenses` (sin movimiento de caja) y los catálogos son locales sin sync.

---

## 6. Decisiones abiertas para el usuario

- P-002: el desglose por denominación no se persiste.
- T06: exigir WebView actualizado o degradar el CSS.

Cerradas: P-013 y P-001 (denominaciones por moneda base con centavos y billetes CUP 20000/5000/2000, en `MiCaja.jsx`).

## 7. Entorno (ya resuelto)

- Backend: librerías GTK/WebKit/soup, `pkgconf`, `openssl-dev`, `librsvg-dev` y `rust-clippy` instaladas; compilaciones con `CARGO_TARGET_DIR` local.
- Frontend: node v26.15.1 / npm 12.2.3; `node_modules` regenerado con `npm install` (estaba para musl, ahora binarios gnu); `npm run build` compila.
- Permisos de agentes (`.opencode/agents/`): implementadores pueden editar `tareas/**` (y el frontend `vite.config.js`/`index.html`), backend puede correr `cargo clippy`, testers sin deny global de shell.
