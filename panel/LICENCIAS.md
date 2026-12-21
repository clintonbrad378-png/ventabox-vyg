# Licencias y planes de VentaBox

Este documento es el hermano de `FUNCIONES.md` dedicado exclusivamente al sistema de licencias y a los planes **Básico** y **Pro**: qué protege la licencia, cómo se valida, cómo se identifica el equipo, qué límites aplica cada plan, qué pasa cuando se exceden y cómo se emiten licencias.

Está contrastado con el código fuente: `src-tauri/src/license.rs`, `src-tauri/src/plan.rs`, `src-tauri/src/fingerprint.rs`, `src-tauri/src/commands/license.rs`, las pantallas de licencia y las herramientas de `license-cli/`.

---

## 1. Resumen

- **Qué protege.** VentaBox exige una licencia válida para funcionar. Las operaciones de escritura sensibles (productos, ventas, almacenes, negocios, cierre de día, etc.) pasan por un guardia de licencia que verifica firma, equipo y vigencia antes de ejecutarse.
- **Cómo funciona.** La licencia es un archivo local firmado criptográficamente. La app la verifica **sin conexión a internet**: lleva embebida la clave pública de producción y compara la huella del equipo.
- **Qué ve el usuario.**
  - Sin licencia válida: pantalla de activación con el identificador del equipo, un QR, el botón para cargar un `.lic` y la opción de probar 7 días.
  - Con licencia: en **Configuración → Avanzado → Licencia** se muestra el estado, el plan, los días restantes, el cupo de cajas y los errores registrados.
  - En **Mis Negocios**, **Almacenes** y **Puntos de venta por WiFi** aparecen avisos y botones para elegir qué elemento queda activo cuando el plan o el cupo lo limitan.
- **Nada se borra.** Cuando un plan o un cupo deja elementos por fuera, VentaBox los **marca como bloqueados**, no elimina sus datos ni su historial.

---

## 2. Modelo de licencia

### 2.1 Firma asimétrica Ed25519

- El generador firma con la **clave privada** Ed25519 (seed de 32 bytes en base64).
- La app verifica con la **clave pública** de producción embebida en el binario (`PUBLIC_KEY_B64` en `src-tauri/src/license.rs`).
- La app móvil de licencias lleva además una copia de esa clave pública: la usa para **avisar** si la clave privada importada no corresponde a la que acepta VentaBox hoy y como **clave de respaldo** al validar un `.lic` cuando no hay ninguna clave importada.

### 2.2 El archivo `.lic`

Un `.lic` es un JSON con dos miembros:

```json
{
  "data": {
    "cliente": "Nombre del cliente",
    "fingerprint": "<huella-del-equipo>",
    "emitida": "2026-01-15",
    "expira": "2027-01-15",
    "features": ["inventario", "reportes"],
    "cajas_extra": 0
  },
  "signature": "<firma-ed25519-en-base64>"
}
```

`LicenseData` tiene estos campos:

| Campo | Tipo | ¿Obligatorio? | Descripción |
| --- | --- | --- | --- |
| `cliente` | `string` | Sí | Nombre del cliente o negocio. |
| `fingerprint` | `string` | Sí | Huella del equipo. Debe coincidir con **alguna** de las huellas candidatas del equipo donde se activa. |
| `emitida` | `string` `AAAA-MM-DD` | Sí | Fecha de emisión, en fecha local del emisor. |
| `expira` | `string` `AAAA-MM-DD` | Sí | Fecha de vencimiento. El día de `expira` la licencia **todavía es válida** (vence al pasar ese día). |
| `features` | `string[]` | Sí | `"inventario"`, `"reportes"` y, en Pro, además `"pro"`. |
| `fingerprint_method` | `string?` | No | Método de huella. La demo usa `"demo"`. Se omite del JSON si no existe. |
| `cajas_extra` | `u32?` | No | Cupo firmado de cajas. `None` (campo ausente) = licencia legacy **sin límite**; `Some(n)` = PC + `(n + 1)` móviles (el primero siempre incluido y `n` extra) y **se serializa siempre, incluso `0`**, para que la firma lo cubra. Con `Some(0)` la licencia permite PC + 1 móvil. |

### 2.3 Qué cubre exactamente la firma

La firma cubre la **serialización compacta de `data`** con serde_json, no el texto tal cual está escrito en el archivo. La app vuelve a serializar `LicenseData` y verifica la firma sobre esos bytes.

Consecuencias:

- El orden de los campos importa: `cliente`, `fingerprint`, `emitida`, `expira`, `features`, `fingerprint_method`, `cajas_extra`.
- `fingerprint_method` y `cajas_extra` se omiten cuando son `None` (`skip_serializing_if`), y por eso una licencia legacy no incluye `cajas_extra`.
- Cambiar a mano cualquier campo (una fecha, la huella, el plan, `cajas_extra`, o agregar/quitar `cajas_extra`) **invalida la firma**.
- El archivo puede estar formateado con saltos de línea e indentación: lo que se firma es la versión compacta de `data`.

### 2.4 Dónde se instala

En el directorio de datos de la aplicación:

| Archivo | Contenido |
| --- | --- |
| `licencia.lic` | Licencia firmada instalada. |
| `demo.json` | Datos de la prueba de 7 días (`fingerprint`, `inicio`, `fin`, `hash`). No es un `.lic` ni va firmado con Ed25519. |
| `.demo_usada` | Marca persistente de que el equipo ya usó su prueba. Contiene la huella. |
| `.license_state` | Fecha máxima vista, usada por el anti-rollback de reloj. |
| `errores.log` | Registro de rechazos y errores (también lo revisa la sección de Licencia). |

---

## 3. Validación paso a paso

### 3.1 Orden de las comprobaciones

La validación de un `.lic` sigue este orden:

1. **Lectura del archivo.** Si no existe o no se puede leer → `ArchivoNoEncontrado`.
2. **Parseo JSON** del archivo completo (`data` + `signature`) → si falla, `FormatoInvalido`.
3. **Decodificación de la firma** desde base64 y comprobación de tamaño (64 bytes) → si falla, `FormatoInvalido`.
4. **Re-serialización de `data`** con serde_json.
5. **Verificación Ed25519** de la firma sobre esos bytes con la clave pública de producción → si falla, `FirmaInvalida`.
6. **Obtención de las huellas candidatas** del equipo → si no se obtiene ninguna, `FingerprintNoObtenido`.
7. **Pertenencia:** la huella de la licencia debe estar entre las candidatas → si no, `FingerprintNoCoincide`.
8. **Parseo de fechas** `emitida` y `expira` (`AAAA-MM-DD`) → si falla, `FormatoInvalido`.
9. **Coherencia:** `emitida <= expira` → si no, `FormatoInvalido`.
10. **Vigencia:** la fecha local de hoy no debe ser posterior a `expira` → si lo es, `Expirada`.
11. **Anti-rollback de reloj** (solo en el guardia de la app, no en el parseo del archivo): ver sección 5.4.

### 3.2 Licencia real o demo

Al validar la licencia instalada se intenta primero la real:

- Si `licencia.lic` valida, se usa.
- Si la lectura de `licencia.lic` falla, se intenta la demo (`demo.json`): cualquier error de `fs::read` (archivo ausente, ilegible, sin permisos…) se mapea a `ArchivoNoEncontrado` y la validación instalada cae a la demo.
- Si el archivo se pudo leer pero es inválido (formato, firma, huella, fechas o vencimiento), **no se cae a la demo**: se muestra el error para no enmascarar manipulaciones o vencimientos.

### 3.3 Errores tipados

`LicenseError` y su mensaje visible:

| Variante | Mensaje visible | Cuándo aparece |
| --- | --- | --- |
| `ArchivoNoEncontrado` | No se encontró archivo de licencia | No hay `licencia.lic` ni `demo.json`, o no se pudieron leer. |
| `FormatoInvalido` | El archivo de licencia tiene un formato inválido | JSON roto, firma no base64 o de tamaño incorrecto, fecha inválida, `emitida > expira`. |
| `FirmaInvalida` | La firma de la licencia no es válida | Los datos fueron alterados o la emitió otra clave privada. |
| `FingerprintNoCoincide` | Esta licencia no corresponde a este equipo | La huella firmada no está entre las candidatas. |
| `Expirada` | La licencia ha expirado | Hoy es posterior a `expira`. |
| `ClavePublicaInvalida` | Error interno: clave pública inválida | La clave pública embebida no se pudo interpretar (fallo interno). |
| `FingerprintNoObtenido` | No se pudo obtener el identificador del equipo | Ninguna fuente de huella respondió. |
| `DemoYaUtilizada` | Este equipo ya utilizó su período de prueba de 7 días | Ya existe `.demo_usada`. |
| `DemoExpirada` | El período de prueba ha terminado. Activa una licencia para continuar | La demo venció. |
| `DemoInvalida` | El archivo de prueba no es válido para este equipo | El hash de integridad no coincide (fechas o huella editadas). |
| `LicenciaActiva` | Ya tienes una licencia activa, no necesitas la versión de prueba | Se pidió demo con una licencia real ya válida. |

El bloqueo por reloj retrocedido no es un `LicenseError`: es un mensaje de texto que se muestra en la UI y se registra en el log.

### 3.4 Estado que ve la interfaz (`LicenseState`)

El comando `obtener_estado_licencia` devuelve:

| Campo | Significado |
| --- | --- |
| `activa` | La licencia (o demo) es válida y no está vencida. |
| `cliente` | Cliente firmado en la licencia (`DEMO` en la prueba). |
| `emitida` / `expira` | Fechas de la licencia. |
| `dias_restantes` | Días calendario hasta `expira`, nunca negativos. |
| `es_demo` | Verdadero si `fingerprint_method == "demo"`. |
| `es_pro` | Verdadero **solo** si `features` contiene `"pro"` (sin distinguir mayúsculas). |
| `demo_disponible` | El equipo todavía no usó la prueba (`.demo_usada` no existe). |
| `error` | Motivo por el que no está activa (si aplica). |

Cuando no está activa, los campos de datos quedan vacíos y `es_pro` es falso. El arranque consulta este comando y luego lo repite **cada hora**; mientras tanto, cada escritura vuelve a pasar por el guardia.

### 3.5 Caché, guardia y registro

- **Caché de 60 s:** un resultado válido se conserva un minuto para no releer el archivo en cada comando. Un resultado inválido **no** se cachea. Activar una licencia o demo invalida la caché.
- **`LicenseGuard`:** vive dentro de `Database` y se invoca en los comandos de escritura sensibles (no en todos: ver FUNCIONES §E.10; por ejemplo `lan_guardar_auto` guarda configuración sin validar licencia). Valida firma, huella, vigencia y reloj.
- **Log deduplicado:** un mismo error se escribe en `errores.log` como máximo **una vez por hora**. La línea incluye mensaje, detalle, si existe `licencia.lic`, ruta, huella actual, fecha de hoy y fecha guardada de anti-rollback.
- **Reintentos sin ruido:** como la validación se ejecuta en cada escritura y por poll, la deduplicación evita llenar el log mientras la licencia es inválida.

---

## 4. Huella del equipo (fingerprint)

### 4.1 Concepto

La huella identifica el equipo. Para no invalidar licencias cuando una fuente de hardware deja de responder (por ejemplo, WMIC eliminado en Windows recientes o una fuente DMI ilegible), la app calcula **varias huellas candidatas**:

- La **primaria** (la primera) es la que se muestra en pantalla y con la que se emiten licencias y demos nuevas.
- La licencia se acepta si su `fingerprint` coincide con **cualquiera** de las candidatas.
- Las candidatas incluyen valores **legados**, tal como los producían versiones anteriores, para que las licencias ya entregadas sigan funcionando.

### 4.2 Fuentes por sistema operativo

| Sistema | Primarias y candidatas | Respaldo |
| --- | --- | --- |
| **Windows** | UUID de placa vía CIM/PowerShell; UUID de `wmic csproduct`; serial de BIOS; serial de placa base; serial de disco; serial de volumen `C:` (`vol C:`). Además candidatas legadas crudas de WMIC. | `HOST-<NOMBRE_EQUIPO>` (variable `COMPUTERNAME` o comando `hostname`) como última opción. |
| **Linux** | SHA-256 de `/etc/machine-id` (si no es todo ceros); candidatas legadas con `machine-id` + `product_uuid` de DMI, o solo `product_uuid`. | Si no hay ninguna: identificador persistente propio en `ventabox_device_id.txt` del directorio de datos (UUID v4 generado una vez). Nunca `boot_id`, que cambia en cada arranque. |
| **macOS** | UUID del disco raíz (`diskutil info /`) y serial de hardware (`system_profiler SPHardwareDataType`); también los valores crudos legados. | — |
| **Android** | UUID v4 persistido en el directorio privado de la app (`VENTABOX_DATA_DIR/ventabox_device_id.txt`). | — |

Notas:

- Los seriales y UUID se validan: se descartan valores vacíos, todo ceros, todo `F`, placeholders de fabricante (`"To be filled by O.E.M."`, `"Default string"`, `"None"`, etc.) y cadenas repetitivas.
- En Android la huella es estable hasta que se **desinstala la app o se borran sus datos**.
- En Windows, si la licencia quedó atada al nombre del equipo (`HOST-…`), **renombrar el equipo la invalida**. El backend lo advierte en el log/consola al validar; la UI no muestra ese aviso.

### 4.3 Cómo obtenerla

- **Pantalla de activación** y **Configuración → Licencia**: muestran el identificador primario en texto monoespaciado, un **código QR** (160 px, nivel de corrección M) y un botón **Copiar identificador**.
- El QR se escanea desde el celular (la app móvil de licencias puede escanearlo en Android con el botón «Escanear QR de VentaBox») o se copia el texto y se envía al desarrollador.
- Con esa huella se emite el `.lic` correspondiente.

---

## 5. Activación, demo, renovación y anti-rollback

### 5.1 Activación

1. El usuario elige un archivo `.lic` con el diálogo del sistema (en Android puede llegar como URI `content://`).
2. La app lee el contenido, valida firma/huella/fechas y, si es correcto:
   - escribe la licencia de forma **atómica** (archivo temporal `licencia.lic.tmp` y luego rename; en Windows, si el rename no reemplaza, se borra el destino y se reintenta),
   - si el usuario eligió el archivo que ya estaba instalado, omite la copia para no truncarlo,
   - **borra `demo.json`** (la marca `.demo_usada` se conserva),
   - **reinicia el anti-rollback** (`reiniciar_reloj`) y descarta la caché,
   - **sincroniza** los bloqueos de plan y de cupo de cajas,
   - registra la activación en el log.
3. Si la licencia es inválida, el comando devuelve un estado con `activa: false` y `error` (no lanza excepción); la UI muestra el motivo. Solo fallan como excepción los errores de ruta o de E/S.
4. Los rechazos de activación se registran con contexto: huellas candidatas actuales, archivo elegido y fecha.

### 5.2 Demo de 7 días

- Dura **7 días** y se puede generar **una sola vez por equipo**.
- No requiere archivo externo: se genera localmente.
- Está atada a la huella del equipo con un **hash SHA-256** de `fingerprint|inicio|fin|sal` (sal interna de versión). Es anti-manipulación casual, no seguridad criptográfica.
- La marca persistente `.demo_usada` se escribe al final de la generación: si algo falla antes, se puede reintentar. Borrar `demo.json` **no** habilita otra prueba.
- La demo **nunca es Pro**: `features` vacío, `cajas_extra = Some(0)` y plan equivalente al Básico.
- Solo se genera si **no existe** `licencia.lic`. Si existe una licencia vencida o inválida, la app devuelve ese error en vez de regalar una prueba nueva. Si existe una válida, devuelve `LicenciaActiva`.
- Al generarla también se reinicia el anti-rollback y se sincronizan los bloqueos.
- En la pantalla de activación el botón de prueba está siempre visible; si ya se usó, el backend devuelve el error y se muestra en pantalla. En Configuración → Licencia el botón solo aparece si `demo_disponible` es verdadero.

### 5.3 Renovación

Renovar es cargar otro `.lic` con el mismo comando `activar_licencia`: reemplaza la vigencia anterior. Una licencia nueva con menos `cajas_extra` o sin `"pro"` puede volver a aplicar límites: los excedentes quedan bloqueados (no se borran) y la UI avisa.

### 5.4 Anti-rollback de reloj

Objetivo: impedir que atrasar el reloj extienda una licencia vencida.

- La **fecha máxima vista** se guarda en `.license_state`.
- Tolerancia: **7 días**. Se bloquea solo si la fecha guardada supera a la fecha actual en más de 7 días (`max_anterior > hoy + 7`).
- Si se bloquea, el mensaje indica cuándo se desbloqueará solo (`max_anterior − 7 días`) o pide restablecer la fecha correcta y reiniciar la app.
- **Excepción por reloj reiniciado:** si la fecha actual es anterior al año **2024** o anterior a la fecha de emisión de la licencia, se asume reloj sin configurar (CMOS tras corte de luz). En ese caso se usa como fecha efectiva la mayor entre la emisión y la última fecha registrada, se registra en el log y **no** se bloquea. Esto evita bloquear el negocio y también evita que un reloj atrasado extienda la licencia.
- La fecha efectiva se usa para comprobar el vencimiento.
- **`reiniciar_reloj`:** al activar una licencia firmada nueva o al generar la demo, la fecha guardada se reancla a hoy. La licencia recién activada es el nuevo ancla de confianza; sin esto, una fecha máxima antigua volvería a bloquear a los pocos minutos.

---

## 6. Planes

### 6.1 Cómo se determina el plan

- El plan **Pro** se activa únicamente si la licencia firmada incluye la feature `"pro"` (`LicenseData::es_pro`).
- Sin `"pro"` se usa el **Plan Básico**, incluso en licencias básicas antiguas o en la demo (que no tiene features).
- El plan no se elige en la app: viene firmado dentro del `.lic`.

### 6.2 Tabla comparativa

| Capacidad | Básico / Demo | Pro |
| --- | --- | --- |
| Features firmadas | Básico: `["inventario", "reportes"]` · Demo: sin features (no firmada) | `["inventario", "reportes", "pro"]` |
| Negocios extra activos | **1** | Sin límite |
| Almacenes extra activos | **1** | Sin límite |
| Puntos WiFi / cajas | Cupo de `cajas_extra` de la licencia | **Igual**: Pro no amplía el cupo de cajas |
| Prueba de 7 días | Sí, una vez por equipo (solo sin licencia instalada) | No aplica |

Aclaraciones:

- «1 negocio extra» significa además de la **tienda principal**, que no es una fila de `negocios` (se representa como `negocio_id = 0`).
- Todos los almacenes son «extra»: el límite del Básico es 1 almacén activo.
- El Plan Pro quita los límites de negocios y almacenes, pero **no** los de cajas: el número de móviles lo define `cajas_extra` en ambos planes.
- La demo se comporta como Básico con `cajas_extra = 0`.

---

## 7. Limitaciones y bloqueos

### 7.1 Dos bloqueos independientes

| Bandera | Origen | Qué bloquea |
| --- | --- | --- |
| `bloqueado` | Plan / negocio | Negocio o almacén que excede el Plan Básico; punto WiFi asignado a un negocio inexistente, inactivo o bloqueado. |
| `bloqueado_licencia` | Cupo de cajas de la licencia | Punto WiFi que excede el cupo firmado (`cajas_extra`). |

Un mismo punto WiFi puede tener ambos bloqueos. Para los códigos de error se prioriza el de licencia, porque es el que el usuario puede resolver con «Mantener activa».

### 7.2 Negocios y almacenes

- En Básico, la sincronización deja **como máximo 1 activo** por categoría y conserva el más antiguo por `id`. Si todos quedaran bloqueados, desbloquea el de `id` mínimo.
- Crear un negocio o almacén en Básico con uno ya activo devuelve un error de límite.
- Operar un negocio o almacén bloqueado se rechaza.
- En Pro se desbloquean todos.

### 7.3 Cómo se muestra en la UI

- **Mis Negocios / Almacenes:** insignia **Bloqueado**, texto explicativo del límite del Plan Básico y botón **«Mantener activo»**. Mis Negocios muestra el plan activo en la cabecera y, si el Básico llegó a su límite, la insignia «Límite del Plan Básico alcanzado»; Almacenes muestra el mismo aviso en su banner superior.
- **Puntos de venta por WiFi:** insignias **Bloqueada por licencia** y/o **Negocio bloqueado**, texto con el motivo y botón **«Mantener activa»** (solo cuando el bloqueo es de licencia y no de plan). Esta pantalla no muestra la insignia del plan ni la de límite: su panel resume el cupo de cajas (usadas, disponibles, bloqueadas por licencia y por plan).

### 7.4 Qué hace «Mantener activo/a»

- **Negocio o almacén:** elige cuál queda desbloqueado. En Básico, el elegido se desbloquea y el resto se bloquea; si el cupo ya estaba lleno, en la práctica intercambia con el activo más antiguo. En Pro desbloquea todos.
- **Punto WiFi:** no toca el bloqueo por plan/negocio. Con licencia legacy simplemente lo desbloquea. Con cupo:
  - si ya está activo por licencia, no hace nada;
  - si hay cupo libre, lo desbloquea;
  - si el cupo está lleno, **intercambia**: bloquea la caja activa por licencia más antigua y desbloquea la elegida.
- Un punto bloqueado por plan no se puede activar: primero hay que activar su negocio o asignarlo a la tienda principal.

### 7.5 Códigos de error de la API

| Código | Cuándo |
| --- | --- |
| `CAJAS_LIMITE` | Se intenta registrar una caja nueva (dispositivo) y el cupo de la licencia está lleno. |
| `CAJA_BLOQUEADA_LICENCIA` | La caja está bloqueada por el cupo de la licencia (también al enviar ventas o pedir catálogo desde un punto bloqueado). |
| `WIFI_BLOQUEADO` | El punto está bloqueado por plan/negocio (negocio asignado inexistente, inactivo o bloqueado). |

Las ventas enviadas desde un punto bloqueado se rechazan con su código y **nunca** caen a la tienda principal.

### 7.6 Qué **no** hace el sistema de límites

- **No borra** negocios, almacenes, puntos WiFi, ventas, inventario ni historial.
- **No** migra las ventas de una caja bloqueada a otro punto.
- **No** cambia el cupo por sí solo: el cupo viene firmado en la licencia.
- Borrar la base o los archivos de licencia no es una vía de soporte: la marca de demo y los bloqueos viven junto a los datos.

---

## 8. Cajas WiFi y cupo

### 8.1 Qué cuenta como caja

- La **PC** (app de escritorio) cuenta como una caja, pero **no es una fila** de `wifi_puntos`.
- Cada **punto WiFi** registrado es una fila de `wifi_puntos` y consume cupo, **incluida la tienda principal**.
- Por eso una licencia con `cajas_extra = Some(0)` permite **PC + 1 móvil**; `Some(3)` permite PC + 4 móviles.

Fórmulas (`EstadoCajas`):

| Concepto | Fórmula con `Some(n)` |
| --- | --- |
| Móviles permitidos | `n + 1` |
| Total permitido (con PC) | `n + 2` |
| Usadas | filas activas por licencia + 1 (la PC) |
| Disponibles | `total_permitido − usadas` (saturando en 0) |

Con `None` (legacy) no hay límite, pero solo quedan en `null` `cajas_extra`, `moviles_permitidos`, `total_permitido` y `disponibles`; `legacy` pasa a `true` y los conteos (`usadas`, `bloqueadas_licencia`, `bloqueadas_plan`, `bloqueadas`, `registradas`) se siguen calculando.

### 8.2 Campos de `estado_cajas`

| Campo | Significado |
| --- | --- |
| `cajas_extra` | Cupo firmado (`null` si legacy). |
| `legacy` | `true` si la licencia no tiene límite de cajas. |
| `moviles_permitidos` | `n + 1` móviles (`null` si legacy). |
| `total_permitido` | `n + 2` incluyendo la PC (`null` si legacy). |
| `usadas` | La PC más las filas activas por licencia (se calcula siempre). |
| `disponibles` | Cupo restante (`null` si legacy). |
| `bloqueadas_licencia` | Puntos bloqueados por cupo. |
| `bloqueadas_plan` | Puntos bloqueados por plan/negocio. |
| `bloqueadas` | Filas bloqueadas por plan **o** licencia (sin duplicar las que tienen ambos). |
| `registradas` | Total de filas registradas incluyendo la PC. |

El comando `estado_cajas` valida primero la licencia; si es inválida o está vencida devuelve error sin tocar bloqueos. Si es válida, dentro de una transacción sincroniza bloqueos y calcula el estado.

### 8.3 Cómo se reparte el cupo

- Se cuentan **todas** las filas, incluidas tienda principal y las bloqueadas por plan.
- Si hay exceso, se conservan las **más antiguas** (`created_at ASC`, `rowid ASC`); el resto se marca `bloqueado_licencia = 1`.
- Si sobra cupo, se desbloquean las bloqueadas más antiguas.
- Si el cupo es exacto, no se toca nada: se respeta la elección manual de «Mantener activa».
- Un `created_at` vacío se considera el más antiguo.
- Subir el cupo (nueva licencia) desbloquea a las más antiguas; bajarlo bloquea a las más nuevas.
- Una licencia legacy (`None`) limpia todos los bloqueos por licencia.
- El cupo se aplica **igual en Básico y en Pro**.

### 8.4 Registro de un dispositivo nuevo

- Un dispositivo ya registrado siempre se puede reconectar, aunque esté bloqueado.
- Un dispositivo nuevo se rechaza con `CAJAS_LIMITE` si ya hay `n + 1` filas registradas.
- El mensaje indica cuántos móviles permite la licencia y sugiere pedir más cajas o usar «Mantener activa».

### 8.5 Puntos bloqueados

- Un punto bloqueado por **licencia** sigue apareciendo en la lista y conserva sus datos; no puede enviar ventas ni pedir catálogo hasta que se elija con «Mantener activa» o se amplíe el cupo.
- Un punto bloqueado por **plan/negocio** no se puede escribir hasta activar ese negocio o reasignarlo a la tienda principal.
- Asignar un punto a otro negocio no cambia el cupo por sí solo; después se resincronizan ambos bloqueos.

---

## 9. Generación de licencias

### 9.1 CLI de escritorio (`license-cli/index.mjs`)

Requiere Node.js. Se ejecuta desde una carpeta que contenga `private_key.txt` (la CLI lo lee del directorio actual).

```bash
# 1) Genera el par de claves (una sola vez)
node license-cli/index.mjs generar-claves

# 2) Emite una licencia
node license-cli/index.mjs generar \
  --cliente "Tienda Ejemplo" \
  --fingerprint "<huella-del-equipo>" \
  --dias 365 \
  --plan pro \
  --cajas-extra 3 \
  --salida licencia-tienda-ejemplo.lic
```

- `generar-claves` escribe `private_key.txt` (seed Ed25519 en base64) y `public_key.txt` (clave pública). La clave privada **no debe compartirse ni subirse a git**; `public_key.txt` es la que se embebe en la app (`PUBLIC_KEY_B64`).
- `generar`:
  - `--cliente` y `--fingerprint` son obligatorios; `--salida` también.
  - `--dias` es opcional (365 por defecto) y debe ser un entero positivo. La CLI no impone un máximo (la app móvil sí: 1–3650).
  - `--plan` acepta `basico`/`basic`/`pro` (por defecto `basico`).
  - `--cajas-extra` es opcional (0 por defecto), entero entre 0 y 4294967295.
  - Usa fechas locales (`emitida` = hoy, `expira` = hoy + días).
  - Aplica las features del plan: Básico `["inventario", "reportes"]`; Pro agrega `"pro"`.
  - Escribe siempre `cajas_extra` (aunque sea 0).
  - Aplica una **guardia de duración exacta**: si los días calculados entre fechas no son los pedidos, no genera la licencia.
  - Guarda el `.lic` como JSON indentado con 2 espacios.

### 9.2 App móvil «VentaBox Licencias» (`license-cli/mobile`)

App Tauri v2 para emitir y validar licencias desde el celular. Tiene cuatro pestañas: **Nueva**, **Historial**, **Validar** y **Ajustes**.

**Clave privada.** Se importa pegando el contenido de `private_key.txt` y se guarda cifrada en `clave.json`:

- Derivación con **Argon2id** desde el PIN (sal aleatoria de 16 bytes).
- Cifrado **XChaCha20-Poly1305** (nonce de 24 bytes, dato asociado interno de versión).
- El archivo guarda `version`, `kdf`, `salt`, `nonce`, `ciphertext` y `public_key`; **nunca** la seed en claro.
- PIN de **4 a 256 caracteres**.
- La clave está **bloqueada al arrancar**; solo vive en memoria mientras la app está desbloqueada.
- Con PIN incorrecto el error es «PIN incorrecto.» (el fallo de autenticación AEAD no distingue causas).
- Importar una clave distinta exige confirmar el reemplazo.
- Ajustes avisa si la clave pública de la clave importada **no coincide** con la que acepta VentaBox.

**Comandos Tauri (10):**

| Comando | Argumentos (JS) | Qué hace |
| --- | --- | --- |
| `estado_clave` | — | Devuelve si está configurada/desbloqueada, su clave pública y si coincide con la de VentaBox. |
| `importar_clave` | `seedB64`, `pin`, `reemplazar` | Cifra y guarda la seed; deja la clave desbloqueada. |
| `desbloquear` | `pin` | Descifra la seed en memoria. |
| `bloquear` | — | Descarta la clave de la memoria. |
| `cambiar_pin` | `pinActual`, `pinNuevo` | Recifra la seed con el PIN nuevo. |
| `borrar_clave` | `pin` | Verifica el PIN y borra `clave.json`. |
| `crear_licencia` | `cliente`, `fingerprint`, `dias`, `plan?`, `cajasExtra?` | Firma una licencia y la guarda en el historial. |
| `validar_licencia` | `contenido` | Verifica firma, formato y vigencia de un `.lic`. |
| `listar_historial` | — | Lista las licencias emitidas (más reciente primero). |
| `borrar_historial` | `id` | Borra una entrada del historial. |

**Emisión (`crear_licencia`):**

- Cliente obligatorio, máximo 120 caracteres.
- Fingerprint obligatorio, espacios y saltos de línea eliminados, máximo 256 caracteres.
- Días entre **1 y 3650**.
- Plan `basico`/`basic`/`pro` (vacío = Básico).
- `cajas_extra` opcional, 0 por defecto; siempre se firma.
- `emitida` = hoy local; `expira` = hoy + días.
- Verifica la firma recién creada antes de devolverla.
- Devuelve el JSON exacto del `.lic` y un nombre sugerido `licencia-<slug-cliente>-<expira>.lic`.
- El historial es una comodidad: si falla su guardado, la licencia igualmente es válida.

**Historial:** `historial.json`, máximo **2000** entradas, la más reciente primero. Guarda el JSON firmado completo, cliente, fingerprint, fechas, días y fecha de generación. Un historial dañado se trata como vacío y no impide emitir.

**Validación local:** verifica firma, formato, `emitida <= expira` y vigencia contra la fecha local; informa días restantes y motivo. **No** puede comprobar la huella del equipo (el teléfono que emite no es el equipo del cliente) ni el anti-rollback. Si no hay clave importada, valida con la clave pública actual de VentaBox.

---

## 10. Buenas prácticas de seguridad

- **Protege `private_key.txt`:** es la llave para emitir licencias válidas. Guárdala fuera del repositorio y de cualquier respaldo compartido; el `.gitignore` del proyecto ya excluye `license-cli/*.txt` y `license-cli/*.lic`.
- **No la pegues en chats, capturas ni issues.** Si se filtra, hay que rotar el par y publicar una nueva versión de la app con la nueva clave pública.
- En el móvil, usa un **PIN robusto**: la seed solo está protegida por Argon2id + XChaCha20-Poly1305.
- **Respalda las licencias emitidas** (`.lic`) y el historial de la app móvil: sin la clave privada no se pueden regenerar, pero un `.lic` ya emitido sigue valiendo mientras no venza.
- **No edites un `.lic` a mano:** cualquier cambio invalida la firma.
- **Mantén el reloj del equipo fiable:** el anti-rollback bloquea retrocesos grandes y una fecha incorrecta puede impedir operar. Restablece fecha/hora y reinicia la app si aparece el aviso.
- **Guarda el fingerprint del cliente** con la licencia emitida: sirve para diagnosticar por qué una licencia «no entra».

---

## 11. Preguntas frecuentes y solución de problemas

**La licencia no se activa y dice «La firma de la licencia no es válida».**
El archivo fue alterado o lo firmó otra clave privada. Pide una licencia nueva; no edites el JSON.

**«Esta licencia no corresponde a este equipo».**
La huella del `.lic` no coincide con ninguna candidata. Compara el identificador que muestra la app (pantalla de activación o Configuración → Licencia) con el usado al emitir. Si el equipo cambió de hardware, de sistema o se borraron los datos de la app (Android), la huella puede haber cambiado: envía la actual al desarrollador.

**«La licencia ha expirado».**
Carga un `.lic` nuevo con «Renovar licencia». La demo no se puede reutilizar para cubrir el hueco.

**«El reloj del sistema fue retrocedido…».**
Ajusta la fecha y hora del equipo y reinicia la app. El mensaje indica en cuántos días se desbloquearía solo. Activar una licencia nueva reancla el control.

**La app dice «No se encontró archivo de licencia».**
No hay `licencia.lic` ni `demo.json` en el directorio de datos. Carga una licencia o inicia la prueba.

**Ya usé la demo y no puedo repetirla.**
Es intencional: una sola vez por equipo. Borrar `demo.json` no la habilita (la marca `.demo_usada` persiste). Hay que activar una licencia.

**No puedo crear más negocios o almacenes.**
Plan Básico: solo 1 extra activo por categoría. Usa «Mantener activo» para elegir cuál, o activa una licencia Pro.

**Un negocio/almacén aparece «Bloqueado» pero sus datos siguen ahí.**
Es el comportamiento esperado: el excedente se marca, no se borra. Elige con «Mantener activo» o pasa a Pro.

**Una caja WiFi dice «Bloqueada por licencia».**
El cupo de `cajas_extra` está lleno. Usa «Mantener activa» en la caja que quieras usar (intercambia con la activa más antigua) o solicita una licencia con más cajas.

**La caja dice «Negocio bloqueado».**
Su negocio asignado está inactivo o bloqueado por el Plan Básico. Activa ese negocio o asigna el punto a la tienda principal.

**Las ventas de un teléfono se rechazan con `CAJA_BLOQUEADA_LICENCIA` o `WIFI_BLOQUEADO`.**
El punto está bloqueado. No se redirigen a la tienda principal a propósito. Resuelve el bloqueo del punto y reintenta.

**Compré Plan Pro y las cajas siguen limitadas.**
Es correcto: Pro quita límites de negocios y almacenes, pero el número de cajas depende de `cajas_extra` firmado en la licencia.

**Quiero más cajas y mi licencia no tiene límite («legacy»).**
Una licencia legacy (`cajas_extra` ausente) no limita cajas. El aviso de límite solo aplica a licencias con `cajas_extra` firmado.

**Cambié el nombre del equipo y dejó de funcionar.**
La licencia estaba atada a `HOST-<nombre>`. Restaura el nombre o pide una licencia con la huella de hardware.

**Error de reloj justo después de activar.**
Al activar se reinicia el ancla; si el error persiste, la fecha del sistema sigue siendo incorrecta. Corrígela y reinicia.

---

## 12. Anexo: dónde vive cada pieza

### 12.1 Archivos del repositorio

| Ruta | Contenido |
| --- | --- |
| `src-tauri/src/license.rs` | Formato `.lic`, `LicenseData`, validación Ed25519, errores, demo, `LicenseGuard`, anti-rollback, caché y log. |
| `src-tauri/src/plan.rs` | Límites Básico/Pro, cupo de cajas, sincronización de bloqueos, `EstadoCajas`, activación de puntos. |
| `src-tauri/src/fingerprint.rs` | Huellas candidatas por SO y huella primaria. |
| `src-tauri/src/commands/license.rs` | `obtener_estado_licencia`, `activar_licencia`, `generar_licencia_demo`, `obtener_fingerprint`, `estado_cajas`. |
| `src-tauri/src/commands/lan.rs` | Registro de puntos, bloqueos WiFi y rechazo de ventas de puntos bloqueados. |
| `src-tauri/src/commands/cadena.rs` | `activar_negocio_plan` y validación de límites al crear negocios. |
| `src-tauri/src/commands/warehouses.rs` | `activar_almacen_plan` y validación de límites al crear almacenes. |
| `src-tauri/src/database.rs` | `Database { conn, licencia: LicenseGuard }`. |
| `src-tauri/src/lib.rs` | Registro de comandos y `VENTABOX_DATA_DIR` para la huella. |
| `src/App.jsx` | Verificación de licencia al arrancar y cada hora; pantalla de activación si no es válida. |
| `src/pages/ActivacionLicencia.jsx` | Pantalla de activación: fingerprint, QR, copiar, cargar `.lic`, demo. |
| `src/pages/configuracion/LicenseSection.jsx` | Estado, plan, cajas, errores registrados, renovar, demo, fingerprint. |
| `src/pages/components/WifiPuntos.jsx` | Lista de puntos, cupo, bloqueos y «Mantener activa». |
| `src/pages/Negocios.jsx` | Tarjetas de negocio, bloqueo por plan y «Mantener activo». |
| `src/pages/Almacenes.jsx` | Tarjetas de almacén, bloqueo por plan y «Mantener activo». |
| `license-cli/index.mjs` | CLI Node de generación de claves y licencias. |
| `license-cli/mobile/src-tauri/src/` | Backend Rust de «VentaBox Licencias» (`commands.rs`, `keys.rs`, `license.rs`, `history.rs`, `lib.rs`). |
| `license-cli/mobile/src/` | Frontend de la app móvil (`main.js`, `api.js`). |
| `panel/FUNCIONES.md` | Referencia funcional general; Anexo D resume licencias. |
| `tareas/cajas-wifi/01_LICENCIAS_Y_GENERADORES.md` | Contrato de la tarea que agregó `cajas_extra`. |

### 12.2 Glosario

| Término | Significado |
| --- | --- |
| **Fingerprint / huella** | Identificador del equipo. Se aceptan varias candidatas; la primera es la que se muestra. |
| **Candidata** | Huella alternativa del mismo equipo (legada o de otra fuente de hardware). |
| **`.lic`** | Archivo JSON firmado con `data` y `signature`. |
| **Firma** | Firma Ed25519 (base64) sobre la serialización compacta de `data`. |
| **Feature** | Cadena dentro de `features`; `"pro"` es la única que cambia el plan. |
| **Plan Básico** | Plan por defecto: 1 negocio extra, 1 almacén extra, cupo de cajas de la licencia. |
| **Plan Pro** | Básico con `"pro"` firmado: sin límite de negocios y almacenes. |
| **Demo** | Prueba de 7 días, una por equipo, equivalente a Básico con 0 cajas extra. |
| **`cajas_extra`** | Cupo firmado de cajas. Ausente = legacy sin límite; presente (`Some(n)`) = PC + `(n + 1)` móviles. |
| **Legacy** | Licencia antigua sin el campo `cajas_extra`. |
| **Caja / punto WiFi** | Teléfono o tablet registrado en `wifi_puntos`; consume cupo salvo la PC. |
| **Cupo** | Cantidad de cajas permitidas por la licencia. |
| **`bloqueado`** | Bloqueo por plan/negocio. |
| **`bloqueado_licencia`** | Bloqueo por cupo de cajas. |
| **Mantener activo/a** | Acción para elegir qué elemento queda habilitado entre los bloqueados. |
| **Anti-rollback** | Control que impide extender la licencia atrasando el reloj. |
| **Guardia (`LicenseGuard`)** | Componente que valida la licencia en cada escritura. |
| **Seed** | 32 bytes que forman la clave privada Ed25519; contenido de `private_key.txt`. |
