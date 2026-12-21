# Tarea 01 · Contabilidad de billetes (MiCaja)

- **Origen:** `tareas/Tareas nuevas/Tarea 01.md` (contar el dinero físico y cuadrarlo contra el efectivo esperado de VentaBox; avisar si falta o sobra).
- **Estado:** Completada (implementada el 2026-12-21, `npm run build` correcto).
- **Archivos:** `src/pages/MiCaja.jsx`, `src/pages/components/ConteoDenominaciones.jsx` (nuevo), `src/i18n/translations.js`.

## Plan

- [x] Minisección «Contabilidad de billetes» en MiCaja (`CollapsibleSection` con `storageKey` `vb_caja_contabilidad` y `defaultOpen`).
- [x] Conteo compartido con el cierre: mismo estado `conteo`; grilla extraída a `ConteoDenominaciones` y eliminada del bloque de cierre.
- [x] Notificaciones de cuadre: aviso al verificar y severidad correcta al cerrar la caja.
- [x] i18n: claves nuevas en los bloques `en` y `pt` de `src/i18n/translations.js`.

## Decisiones de alcance

- La comparación es contra `esperado_actual` del turno abierto, no contra el efectivo del día de `resumen_caja`.
- No se persiste el desglose por denominación: al cerrar solo se guardan los totales (fondo, esperado, contado, diferencia y notas).
- Sin cambios de backend ni de base de datos.
- La vista previa del cuadre (banner) se oculta mientras no se haya escrito ninguna denominación, para no mostrar «Falta dinero» antes de empezar a contar. El botón «Verificar cuadre» sí avisa cuando el conteo está vacío.
- Si el conteo está vacío, el bloque de cierre muestra un hint que remite a la minisección.

## Problemas detectados

### P-001 · Media · Abierto

- **Qué pasó:** las denominaciones son fijas (1000, 500, 200, 100, 50, 20, 10, 5, 3, 1) y asumen CUP aunque `moneda_base` sea configurable; el conteo puede no corresponder a la moneda configurada.
- **Dónde:** `src/pages/MiCaja.jsx` (`DENOMINACIONES`, línea 38 tras T01; antes 36) y `src-tauri/src/commands/settings.rs` (`ConfigMoneda`).
- **Impacto:** con otra moneda base el desglose no representa los billetes reales, aunque el total sí se compara contra el esperado.
- **Acción:** fuera de alcance de T01; evaluar denominaciones configurables por moneda.

### P-002 · Media · Abierto

- **Qué pasó:** el desglose por denominación no se persiste; al cerrar solo se guardan totales y el conteo se limpia.
- **Dónde:** `cerrarCaja()` en `src/pages/MiCaja.jsx` y comando `cerrar_caja`.
- **Impacto:** no se puede auditar después qué billetes formaban el contado.
- **Acción:** decisión de alcance de T01; si se requiere auditoría, añadir el desglose al cierre en una tarea de backend.

### P-003 · Baja · Abierto

- **Qué pasó:** hay dos fuentes de efectivo (el `esperado_actual` del turno y el `total_efectivo` del día en `resumen_caja`) que pueden no coincidir.
- **Dónde:** `src/pages/MiCaja.jsx` (tarjeta de turno y «Dinero de hoy») y `src-tauri/src/commands/caja.rs`.
- **Impacto:** el usuario puede ver cifras distintas de «efectivo» según la tarjeta.
- **Acción:** en T01 se usa solo la del turno; unificar criterios queda pendiente.

### P-004 · Baja · Corregido

- **Qué pasó:** el cierre notificaba sobrante o faltante como `success` (toast verde), igual que un cuadre perfecto.
- **Dónde:** `cerrarCaja()` en `src/pages/MiCaja.jsx`.
- **Impacto:** el usuario podía creer que el cierre fue correcto aunque hubiera diferencias.
- **Acción:** corregido en T01: cuadrado → `success`; sobrante → `warning`; faltante → `error`.

### P-005 · Media · Abierto

- **Qué pasó:** `cerrar_caja` no es transaccional: hace el UPDATE de la sesión y el INSERT de auditoría en `movements` sin una transacción; si falla el segundo, queda un cierre parcial.
- **Dónde:** `src-tauri/src/commands/caja.rs` (comando `cerrar_caja`).
- **Impacto:** riesgo de inconsistencia entre la sesión cerrada y su registro de auditoría.
- **Acción:** fuera de alcance de T01 (solo frontend); reportar para una tarea de backend.

### P-006 · Baja · Abierto

- **Qué pasó:** los gastos de `business_expenses` no restan del efectivo esperado; un gasto pagado en efectivo fuera de caja genera un sobrante falso.
- **Dónde:** cálculo del esperado en `src-tauri/src/commands/caja.rs` (usa `caja_movimientos`, no `business_expenses`).
- **Impacto:** el cuadre puede marcar sobrante aunque el dinero se haya gastado legítimamente.
- **Acción:** documentar/decidir el criterio; no se tocó en T01.

### P-007 · Baja · Abierto

- **Qué pasó:** el esperado puede cambiar entre el conteo y el cierre si entran ventas o movimientos mientras se cuenta.
- **Dónde:** `esperado_actual` se recalcula en `estado_caja`/`cerrar_caja` (`src-tauri/src/commands/caja.rs`).
- **Impacto:** el número contra el que se cuenta puede quedar desactualizado y mostrar una diferencia inexistente.
- **Acción:** el botón «Actualizar» de la pantalla recarga el turno; una toma de foto fija del esperado al iniciar el conteo queda como mejora pendiente.

## Observaciones de la revisión (segunda ronda)

### P-008 · Baja · Corregido

- **Qué pasó:** `KpiCard` y `EmptyState` se importaban en MiCaja sin usarse.
- **Dónde:** `src/pages/MiCaja.jsx` (import de `components/ui`).
- **Impacto:** ruido y posibles advertencias de lint; sin efecto funcional.
- **Acción:** se verificó con búsqueda de referencias (solo aparecían en el import) y se quitaron.

### P-009 · Baja · Corregido

- **Qué pasó:** la clave `"Conteo por denominaciones"` quedó huérfana al quitar la grilla duplicada del cierre.
- **Dónde:** `src/i18n/translations.js` (bloques `en` y `pt`).
- **Impacto:** traducción muerta que confunde al mantener.
- **Acción:** se confirmó que no se usa en `src/` ni en `panel/` y se eliminó de ambos bloques.

### P-010 · Baja · Corregido

- **Qué pasó:** los inputs del conteo aceptaban negativos y decimales; `parseInt` truncaba en silencio y un negativo restaba del total.
- **Dónde:** `src/pages/components/ConteoDenominaciones.jsx` (onChange) y total en `src/pages/MiCaja.jsx:95-98`.
- **Impacto:** el total contado podía quedar por debajo de lo real sin aviso.
- **Acción:** se sanea en `onChange` a entero ≥ 0 guardado como cadena (el vacío se conserva para poder borrar). El total mantiene `parseInt`, que es lo que espera el resto del código.

### P-011 · Baja · Corregido

- **Qué pasó:** `conteo` solo se reiniciaba al cerrar caja con éxito; si el turno cambiaba por otra vía, el conteo viejo reaparecía.
- **Dónde:** `src/pages/MiCaja.jsx` (estado `conteo` y efecto sobre `cajaTurno?.id`).
- **Impacto:** conteo de un turno anterior mostrado en el turno nuevo.
- **Acción:** `useEffect` que compara el id del turno con el anterior y reinicia `conteo`, `usarConteo` y `contadoManual` solo cuando cambia; refrescar el mismo turno no borra lo contado.

### P-012 · Baja · Corregido

- **Qué pasó:** el hint «Aún no hay conteo…» del bloque de cierre se mostraba aunque `usarConteo` fuera `false` y ya hubiera un monto manual.
- **Dónde:** `src/pages/MiCaja.jsx` (bloque de cierre, junto al total por denominaciones).
- **Impacto:** mensaje engañoso cuando el usuario ya había escrito el contado manual.
- **Acción:** se condicionó la visualización a `usarConteo`.

## Tercera ronda (revisión)

### P-013 · Baja · Abierto

- **Qué pasó:** con denominaciones enteras (mínimo 1) no se pueden cuadrar centavos: si el esperado tiene centavos (p. ej. 10.50), el conteo nunca coincidirá exactamente y siempre aparecerá una diferencia mínima.
- **Dónde:** `DENOMINACIONES` en `src/pages/MiCaja.jsx` y comparación del banner/cierre (tolerancia 0.005).
- **Impacto:** falsos «Falta/Sobra dinero» por centavos que no existen como billete/moneda física.
- **Acción:** relacionado con P-001; queda a decisión del usuario (agregar monedas fraccionarias o ajustar la tolerancia). No se tocó `DENOMINACIONES`.

### P-014 · Baja · Corregido

- **Qué pasó:** con el cierre abierto y el conteo vacío, la vista previa mostraba `0 − esperado` en rojo como faltante antes de contar.
- **Dónde:** `src/pages/MiCaja.jsx` (vista previa del bloque de cierre).
- **Impacto:** alarma falsa antes de empezar el conteo.
- **Acción:** mientras `(usarConteo && conteoVacio) || (!usarConteo && !String(contadoManual).trim())` se muestra el estado neutro «Sin conteo aún», sin borde ni valor de peligro.

### P-015 · Baja · Corregido

- **Qué pasó:** el botón «Cerrar caja» se podía pulsar sin ninguna fuente de conteo y cerrar con contado 0 por accidente.
- **Dónde:** `src/pages/MiCaja.jsx` (botón «Cerrar caja»).
- **Impacto:** cierre accidental con un contado que nadie escribió.
- **Acción:** se deshabilita con `conteoVacio && !String(contadoManual).trim()`; si el usuario escribió explícitamente `0` (o alguna denominación en 0) sigue habilitado.

### P-016 · Baja · Corregido

- **Qué pasó:** el banner de la minisección usaba solo `totalDenominaciones` e ignoraba el override manual, así que podía decir «Cuadre correcto» mientras el cierre mostraba otra diferencia; además el caso «sobra» usaba colores distintos en cada banner.
- **Dónde:** `src/pages/MiCaja.jsx` (banner de «Contabilidad de billetes» y banner de diferencia del cierre).
- **Impacto:** mensajes contradictorios entre las dos vistas.
- **Acción:** el banner usa `efectivoContado` (mismo valor que el cierre), se oculta cuando no hay fuente de conteo y ambos banners usan ámbar/`warning` para el sobrante.

### P-017 · Baja · Corregido

- **Qué pasó:** un `<label>` sin control asociado envolvía un div de solo lectura, y la referencia de línea de P-010 apuntaba a `MiCaja.jsx:83` cuando el total está en 95-98.
- **Dónde:** `src/pages/MiCaja.jsx` (total por denominaciones) y `tareas/control/01_tarea-01-contabilidad-billetes.md` (P-010).
- **Impacto:** semántica accesible incorrecta y documentación desactualizada.
- **Acción:** el `<label>` pasó a `<span>` y se corrigió la referencia a `src/pages/MiCaja.jsx:95-98`.

## Cuarta ronda (revisión final)

### P-018 · Baja · Corregido

- **Qué pasó (detectado por el revisor):** el botón «Cerrar caja» podía quedar habilitado aunque `sinConteo` fuera verdadero. Reproducción: contar denominaciones → abrir arqueo → escribir en «Efectivo contado» (pasa a manual) → borrar el campo; la vista previa dice «Sin conteo aún» pero `conteoVacio` era falso y el botón seguía habilitado, cerrando con `efectivoContado = 0`.
- **Dónde:** `src/pages/MiCaja.jsx` (condición `disabled` del botón frente al derivado `sinConteo`).
- **Impacto:** cierre accidental con un contado que el usuario ya había borrado.
- **Acción:** `disabled={sinConteo}`. Un `0` explícito (manual o por denominación) sigue habilitando el cierre porque no deja `sinConteo` en verdadero.

### P-019 · Baja · Corregido

- **Qué pasó (detectado por el revisor):** `verificarCuadre` usaba `conteoVacio` y `totalDenominaciones`, mientras el banner usa `sinConteo` y `efectivoContado`; con override manual activo podían contradecirse (banner «Cuadre correcto» y toast «Falta dinero», o viceversa).
- **Dónde:** `src/pages/MiCaja.jsx` (`verificarCuadre` frente al banner de la minisección).
- **Impacto:** mensajes contradictorios entre la vista previa y la notificación.
- **Acción:** `verificarCuadre` ahora usa `sinConteo` (si no hay fuente de conteo, error pidiendo el conteo) y `diferenciaPreview` (mismo valor que el banner), con los mismos tres casos y mensajes: cuadrado → `success`, falta → `error`, sobra → `warning`.

## Ronda P-013/P-001 aplicada

- **P-001 (denominaciones por moneda):** la constante fija `DENOMINACIONES` de `src/pages/MiCaja.jsx` se sustituyó por `DENOMINACIONES_POR_MONEDA` con fallback a CUP (`denominacionesDe`). MiCaja carga `obtener_config_moneda` al montar (si falla, `.catch(() => {})` deja CUP) y resuelve la moneda con `monedaBase()` de `src/utils/pagos.js`. El título de la sección muestra el código: «Contabilidad de billetes (CUP)».
- **P-013 (centavos):** las listas incluyen monedas fraccionarias y `totalDenominaciones` se redondea con `a2` antes de compararlo/enviarlo al cierre. La *cantidad* contada sigue siendo entera (`step 1`, `parseInt`); lo fraccionario es el *valor* de la pieza.
- **Listas finales:**
  - CUP: 20000, 5000, 2000, 1000, 500, 200, 100, 50, 20, 10, 5, 3, 1, 0.5, 0.2, 0.1, 0.05, 0.01
  - USD / MLC / EUR: 100, 50, 20, 10, 5, 2, 1, 0.5, 0.25, 0.1, 0.05, 0.01
- **Limpieza del conteo:** un `useEffect` sobre la lista de denominaciones reinicia `conteo`, `usarConteo` y `contadoManual` al cambiar de moneda, para no arrastrar claves huérfanas de otra lista.
- **Etiquetas:** `ConteoDenominaciones` muestra los enteros como antes (`$ 1000`) y los centavos con `fmt2` (`$ 0.50`, `$ 0.05`).
- **i18n:** sin claves nuevas; el título reutiliza «Contabilidad de billetes» y le añade el código de moneda (no traducible).
- **Validación:** `npm run build` correcto; solo el warning preexistente de chunk > 500 kB.
