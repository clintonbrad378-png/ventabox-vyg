# Tarea 05 — UI en español: Puntos WiFi, Licencia, avisos de cupo y bloqueos

## Objetivo
Actualizar las pantallas para reflejar el cupo real de cajas de la licencia (`cajas_extra`), distinguir bloqueos por licencia vs plan/negocio, mostrar avisos claros al renovar con menos cupo, permitir “Mantener activa” y usar `en_linea`/metadatos nuevos del backend en español.

## Dependencias
- Requiere backend de Tareas 02, 03 y 04: comando `estado_cajas`, campos `bloqueado_licencia`/`bloqueado_plan`/`en_linea` en `DispositivoVisto`, códigos de error y `SincroResultado` con `ambito`/`negocio`.
- Solo textos en español. No editar traducciones EN/PT; usar `t("texto en español")` y confiar en el fallback actual.

## 1. `src/pages/components/WifiPuntos.jsx`
- **Corregir/confirmar** que todas las invocaciones usen `dispositivoId: p.id` (no `p.dispositivo_id`) en `lan_asignar_punto`, `activar_wifi_punto_plan`, `lan_eliminar_punto`. Revisar también `key={p.id}`.
- **Estado de cupo**:
  - Agregar estado `estadoCajas` y cargarlo con `invoke("estado_cajas")` junto con `obtener_estado_licencia`/`listar_negocios`/`lan_listar_puntos`. Si falla (p. ej. sin licencia), manejar sin romper la pantalla.
  - Refrescar `estado_cajas` después de asignar, activar (“Mantener activa”), eliminar, y en el refresco periódico/eventos `lan-dispositivo-conectado`/`lan-punto-asignado`.
  - Mostrar un panel/resumen claro:
    - Si `estadoCajas.legacy === true`: “Licencia sin límite de cajas (legacy): puedes registrar puntos WiFi sin cupo.”
    - Si hay límite: mostrar `cajas_extra`, `total_permitido` (PC + móviles), `moviles_permitidos`, `usadas`, `disponibles`, `bloqueadas_licencia`, `bloqueadas_plan`, `registradas`. Textos sugeridos:
      - “Cajas de la licencia: {usadas} usada(s) de {total} (incluye la PC) · {disponibles} disponible(s)”
      - “Cajas extra: {n} · móviles habilitados: {m}”
      - “Bloqueadas por licencia: {b} · bloqueadas por plan/negocio: {p}”
      - “Registradas: {r} (se conservan aunque estén bloqueadas)”
  - **Quitar la lógica vieja** que decía “Plan Básico: solo 1 punto WiFi extra” / “Plan Pro sin límite WiFi” / `limiteAlcanzado` basado en `esPro`. El cupo WiFi ahora depende de `cajas_extra` tanto en Básico como en Pro. Si se conserva el aviso de plan, aclarar que el Plan Pro quita límites de negocios/almacenes pero las cajas siguen el cupo de la licencia.
  - Aviso visible si `estadoCajas?.bloqueadas_licencia > 0`: explicar cuántas cajas quedaron bloqueadas por licencia, que sus datos se conservan, y que pueden reactivarse con “Mantener activa” o solicitar una licencia con mayor `cajas_extra`/nueva licencia.
- **Estado en línea**:
  - Usar `p.en_linea` si viene del backend; mantener fallback `typeof p.segundos_sin_contacto === "number" && p.segundos_sin_contacto <= EN_LINEA_SEGUNDOS`. Eliminar duplicación innecesaria si ya no se usa.
- **Bloqueos y “Mantener activa”**:
  - Usar `bloqueadoLicencia = !!p.bloqueado_licencia` y `bloqueadoPlan = !!p.bloqueado_plan` con fallback a `p.bloqueado` si el backend viejo no trae los flags. `bloqueado = bloqueadoLicencia || bloqueadoPlan`.
  - Estilo de tarjeta bloqueada igual que hoy (warning), con badge(s) claros:
    - bloqueada por licencia: “Bloqueada por licencia”;
    - bloqueada por plan/negocio: “Bloqueada por plan” / “Negocio bloqueado”.
  - Mensaje de bloqueo:
    - Plan/negocio: “Bloqueada porque su negocio asignado está bloqueado o inactivo. Activa primero ese negocio o asígnalo a la tienda principal.”
    - Licencia: “Bloqueada por el cupo de cajas de la licencia. Puedes elegirla con «Mantener activa» o solicitar una licencia con más cajas extra.”
  - Mostrar botón **“Mantener activa”** cuando `bloqueadoLicencia && !bloqueadoPlan` (para cualquier punto, incluidos los de tienda principal), y no mostrarlo cuando el bloqueo sea únicamente de plan/negocio (o cuando esté bloqueado por ambos, porque primero debe resolverse el plan; mostrar aviso explicativo). Al pulsar:
    - Invocar `activar_wifi_punto_plan` con `dispositivoId: p.id`.
    - Toast en español: p. ej. “Caja activada. Las demás cajas bloqueadas por licencia conservan sus datos.” (ya no decir “hasta nueva renovación Pro”).
    - Refrescar puntos y `estadoCajas`.
  - Seleccionar negocio: mantener select con negocios activos/no bloqueados, opción “Tienda principal”; si el negocio actual está bloqueado, mostrar opción deshabilitada “(Bloqueado)” como hoy. Al recibir error `CAJAS_LIMITE` (nueva caja sin cupo), mostrar el mensaje del backend y refrescar para revertir el select.
- Texto introductorio: actualizar si menciona límites viejos; dejar claro que un punto asignado registra en el negocio elegido y que todos los puntos consumen cupo de cajas de la licencia (incluida la tienda principal).

## 2. `src/pages/configuracion/LicenseSection.jsx`
- Al cargar estado de licencia (`cargar`), si `estado.activa` es true, invocar `estado_cajas` y guardarlo en un estado local; si falla o no hay licencia, dejarlo en null sin mostrar error intrusivo.
- Mostrar en el bloque de Plan / resumen:
  - Si `estadoCajas` existe:
    - `legacy`: “Cajas: sin límite (licencia legacy)”.
    - Con límite: “Cajas extra: {cajas_extra} · Total: {total_permitido} cajas (PC + {moviles_permitidos} móvil(es))” y “Usadas: {usadas} · Disponibles: {disponibles} · Bloqueadas por licencia: {bloqueadas_licencia}”.
  - Aclarar que la demo usa Plan Básico con 0 cajas extra (PC + 1 móvil) y que `cajas_extra` aplica tanto a Básico como a Pro.
- **Aviso de renovación con menos cupo**: si `estadoCajas?.bloqueadas_licencia > 0`, mostrar un recuadro de advertencia visible (warning) con texto claro:
  - “Hay {n} caja(s) bloqueada(s) por el límite de cajas de la licencia. No se borraron sus datos ni su historial. Puedes elegir cuál mantener activa en ‘Puntos de venta por WiFi’ o solicitar una licencia con mayor cajas_extra (o una nueva licencia) para reactivarlas.”
- Al renovar/activar licencia o generar demo:
  - Después de actualizar estado, volver a consultar `estado_cajas`.
  - Si tras renovar hay `bloqueadas_licencia > 0`, mostrar además un toast/advertencia en español indicando cuántas cajas quedaron bloqueadas y que se requiere mayor `cajas_extra` o nueva licencia (no solo el toast de “Licencia renovada”).
  - Si la licencia activada es legacy (`legacy`), indicar “sin límite de cajas” y no bloquear nada por cupo.
- No romper la sección de errores recientes, fingerprint/QR ni botones existentes. Mantener el manejo actual cuando licencia vencida/inválida (no llamar `estado_cajas` o ignorar su error; no tocar bloqueos).

## 3. `src/pages/configuracion/WifiSection.jsx`
- `WifiSection.jsx` ya consume `d.en_linea` de `lan_dispositivos_conectados`/eventos; verificar que funciona con el nuevo campo `en_linea` del backend y que no se recalcula con lógica vieja.
- Actualizar textos que digan que se comparte “stock de tienda” para aclarar que en un punto asignado se comparte el **catálogo e inventario del negocio asignado** (y en la tienda principal el inventario de tienda).
- En `resumenSincro(r)`: si `r.ambito === "negocio"` y `r.negocio`, agregar por ejemplo `Inventario del negocio «{negocio}»` al resumen; si es principal, mantener el resumen actual. No romper el formato de `detalles`.
- Si la sincronización falla por bloqueo/cupo (error del backend con código), el mensaje de error existente debe mostrarse tal cual (ya usa `String(e)`); verificar que incluya código/mensaje claro.
- Revisar que la lista de dispositivos detectados muestre en línea/desconectado correctamente; no es necesario mostrar cupo aquí, pero sí evitar textos viejos de “límite de transferencia” si confunden (el límite de transferencia sigue siendo válido).

## 4. `src/pages/components/WifiCajaCard.jsx`
- Ya usa `d.en_linea` para el badge de dispositivos; verificar que el backend ahora lo provee y que los tipos/fields nuevos no rompen nada.
- Opcional recomendado: si `d.bloqueado` es true, mostrar un indicador discreto “Bloqueado” en el badge del dispositivo para que el gerente lo vea desde Mi Caja. Mantener textos en español.
- No cambiar la lógica de envío/auto/estado del servidor.

## 5. `src/hooks/useLanWifi.js` (revisión)
- No requiere cambios obligatorios si los eventos actuales siguen iguales. Si en Tarea 03/04 se agrega algún evento nuevo (p. ej. para refrescar tras “Mantener activa”), escuchar y refrescar `dispositivos` o el estado correspondiente.
- Mantener los toasts existentes; errores de envío/sincronización ya muestran `String(e)` con el mensaje del backend.

## 6. `src/pages/Negocios.jsx`, `src/pages/Almacenes.jsx`, `src/pages/NegocioDetalle.jsx`
- No cambiar la lógica de límites de negocios/almacenes (siguen dependiendo de `es_pro`/Plan Básico/Pro).
- Revisar textos que mencionen que los puntos WiFi o cajas dependen del Plan Pro: actualizar para aclarar que las cajas dependen de `cajas_extra` de la licencia y no del plan. Si `NegocioDetalle.jsx` u otra pantalla lista puntos WiFi, verificar que siga compilando con los campos nuevos de `DispositivoVisto` (los campos extra no rompen JS, pero revisar lógica `bloqueado`).

## Criterios de aceptación
- `WifiPuntos.jsx` muestra cupo real (`estado_cajas`), separa usadas/bloqueadas/registradas, distingue licencia vs plan y ofrece “Mantener activa” correctamente.
- Renovación con menos cupo produce aviso visible con cantidad de cajas bloqueadas y explicación de `cajas_extra`/nueva licencia (en WifiPuntos y LicenseSection).
- Todo texto nuevo está en español y usa `t()` con fallback español; no se editan traducciones EN/PT.
- `WifiSection.jsx`/`WifiCajaCard.jsx` siguen funcionando con `en_linea` del backend; resumen de sincronización muestra ámbito/negocio cuando aplica.
- `npm run build` pasa sin errores nuevos.
