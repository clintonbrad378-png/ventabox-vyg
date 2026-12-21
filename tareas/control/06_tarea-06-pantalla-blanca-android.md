# Tarea 06 · Pantalla blanca en Android (Lenovo TB-X505F)

- **Fecha:** 2026-12-21
- **Origen:** `tareas/Tareas nuevas/Tarea 06.md` (en la tablet Lenovo TB-X505F, Android 9, la app se abre y queda en pantalla blanca permanentemente).
- **Estado:** Implementada la mitigación principal (`build.target: "es2015"`, polyfills y manejo de errores visible). Validación ejecutable: `npm run build` OK y verificación estática del `dist` (sin `??=`/`??`; ver Validación ejecutable).
- **Archivos:** `vite.config.js`, `index.html`, `src/main.jsx`, `src/components/ErrorBoundary.jsx`, `tareas/control/README.md`, `tareas/control/06_tarea-06-pantalla-blanca-android.md`.

## Plan

- [x] `build.target: "es2015"` en `vite.config.js`: esbuild baja la sintaxis de todo el bundle (`??=`, `?.`, `??`, class fields…). Sin `@vitejs/plugin-legacy` ni dependencias nuevas.
- [x] Script clásico de polyfills en `index.html` antes del `<script type="module">`, limitado a las APIs que el bundle baseline usa de verdad (verificado con grep sobre `dist/assets/*.js`).
- [x] `<noscript>` con un mensaje corto en español.
- [x] Manejadores globales `error` y `unhandledrejection` en `src/main.jsx` antes de renderizar: llaman a `registrarErrorApp` con mensaje y stack, y pintan un mensaje en `#root` si el árbol aún no montó.
- [x] `ErrorBoundary` raíz por fuera de `LanguageProvider`/`ToastProvider`/`BrowserRouter`, con fallback sin hooks de providers ni clases de Tailwind.
- [x] `npm run build` y verificación estática del `dist` (sin `??=`/`?.`/`??`, polyfills presentes en `dist/index.html`).

## Decisiones de alcance

- **Solo `build.target`, sin plugin legacy:** el objetivo es Chrome ≥ 66 (Android 9 actualizado). es2015 cubre la sintaxis moderna; el plugin legacy implicaría dependencias nuevas, SystemJS y un bundle extra, que la tarea descarta.
- **Polyfills acotados a lo usado en el bundle baseline:** `globalThis` (5), `Object.fromEntries` (4), `Object.hasOwn` (6), `Array.prototype.flatMap` (14) y `structuredClone` (1). `String.prototype.replaceAll` y `Array.prototype.at` no aparecen en el bundle, así que no se polifillan.
- **Se agregó `queueMicrotask` pese a no estar en la lista pedida:** el bundle lo usa 3 veces y una de ellas en un scheduler sin guarda de `typeof` (las otras sí se protegen con `typeof queueMicrotask`). Es un polyfill de 3 líneas (Promise o setTimeout) y evita un posible fallo en runtime.
- **Mensajes de emergencia en español literal, sin i18n:** el fallback raíz debe funcionar aunque `LanguageProvider` haya sido la fuente del error; llamar a `useLang` ahí volvería a fallar. La pantalla de error completa que se usa dentro de la app sigue usando i18n.
- **`ErrorBoundary` con prop opcional `fallback`:** su `ErrorScreen` usa `useLang` y `useNavigate`, que no existen por fuera de los providers; el fallback raíz es JSX plano con estilos inline (no depende de que Tailwind se aplique en un WebView viejo).
- Los manejadores globales no cubren un `SyntaxError` de parseo del módulo (no se ejecuta ningún JS de la app); por eso la corrección de fondo son `build.target` + polyfills, y el manejo de errores es para fallos de runtime/arranque.
- `csp: null` en `src-tauri/tauri.conf.json`, así que el script inline de polyfills no queda bloqueado por CSP.

## Problemas detectados

### P-001 · Alta · Corregido

- **Qué pasó:** el bundle de Vite 7 se emitía con sintaxis moderna (`??=`, `??`, `?.`; conteo baseline: 1, 263 y 408 ocurrencias). Un WebView anterior a Chrome 85 lanza `SyntaxError` al parsear el módulo y no pinta nada (pantalla blanca permanente).
- **Dónde:** `vite.config.js` (sin `build.target`).
- **Impacto:** la app queda inutilizable en la Lenovo TB-X505F.
- **Acción:** `build.target: "es2015"`. Confirmado con grep del `dist` final: `??=` 0, `??` 0 (baseline: 1 y 263).

### P-002 · Media · Abierto

- **Qué pasó:** Tailwind 4 emite CSS moderno (`@layer`, `@property`, `oklch`, `color-mix`), no soportado por WebView antiguos. `@layer` requiere Chrome 99 y `@property`/`oklch` Chrome 111.
- **Dónde:** `src/index.css` y `dist/assets/index-*.css`.
- **Impacto:** en el WebView de la tablet la app podría quedar sin estilos (o sin color) aunque el JS corra; la pantalla dejaría de estar «en blanco puro» pero seguiría inutilizable.
- **Acción:** pendiente. No hay plugin legacy ni plan de degradar el CSS; evaluar postprocesado del CSS o una hoja mínima propia para pantallas críticas.

### P-003 · Media · Abierto

- **Qué pasó:** no se pudo reproducir en un dispositivo Android real; la verificación es estática (grep del bundle) + build.
- **Dónde:** Lenovo TB-X505F (Android 9).
- **Impacto:** no se confirma al 100 % que la pantalla blanca desaparezca; sólo que se elimina la causa de parseo identificada.
- **Acción:** probar un APK en la tablet; si sigue el blanco, usar build de debug con devtools (P-004) para leer la consola.

### P-004 · Baja · Abierto

- **Qué pasó:** `devtools: false` en `src-tauri/tauri.conf.json` impide `chrome://inspect` incluso en debug.
- **Dónde:** `src-tauri/tauri.conf.json` (ventana principal).
- **Impacto:** difícil diagnosticar en el tablet.
- **Acción:** fuera de este frente (otro agente trabaja en `src-tauri/`); conviene un build debug con devtools para depurar en el dispositivo.

### P-005 · Baja · Abierto

- **Qué pasó:** el arranque nativo puede abortar por errores de DB/migración/plugin BT antes de mostrar la UI.
- **Dónde:** `src-tauri/src/lib.rs`.
- **Impacto:** una pantalla blanca también podría originarse en el backend, no sólo en el WebView.
- **Acción:** no verificable en este entorno; si el JS arreglado no basta, revisar los logs nativos del dispositivo.

### P-006 · Media · Corregido

- **Qué pasó:** el bundle usa `queueMicrotask` en un scheduler sin guarda de `typeof`; no estaba en la lista de polyfills pedida.
- **Dónde:** `index.html` (script de polyfills) y el chunk JS del `dist`.
- **Impacto:** en WebView < Chrome 71 ese camino lanzaría `ReferenceError`.
- **Acción:** polyfill mínimo (`Promise.resolve().then` o `setTimeout`) en el script clásico.

## Validación ejecutable

- `npm run build`: OK (`✓ 2473 modules transformed`, `✓ built in 6m 23s`). Chunk principal `dist/assets/index-6V5_Rqll.js` 1,500.52 kB (gzip 402.38 kB); `dist/index.html` 6.06 kB; CSS `dist/assets/index-t0eO6HjH.css` 112.16 kB (mismo hash que antes del cambio: el CSS no se tocó). Sólo el warning habitual de chunk > 500 kB.
- Conteo con node sobre el JS final: `??=` 0, `??` 0, `||=` 0, `&&=` 0, `.at(` 0. `?.` 2 coincidencias que son falsos positivos (`1?.05:.1` y `0?.5:`: ternarios con literal numérico; el optional chaining real exige identificador, `[` o `(` después de `?.`). Baseline antes del cambio: `??=` 1, `??` 263, `?.` 408.
- Polyfills en `dist/index.html`: presentes `globalThis`, `Object.fromEntries`, `Object.hasOwn`, `flatMap`, `queueMicrotask`, `structuredClone` y el `<noscript>`; el script clásico queda antes de `<script type="module" crossorigin src="/assets/index-6V5_Rqll.js">`.
- APIs que siguen apareciendo en el bundle (las cubren los polyfills): `globalThis` 5, `Object.fromEntries` 4, `Object.hasOwn` 6, `.flatMap` 14, `structuredClone` 1, `queueMicrotask` 3. `replaceAll` y `.at(` 0.
- CSS del `dist`: mantiene `@layer`, `@property`, `oklch(` y `color-mix(` (evidencia de que P-002 sigue abierto).
