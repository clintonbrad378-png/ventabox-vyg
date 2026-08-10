# VentaBox · Guía Supabase (acceso online)

Pasos para activar las consultas desde el celular:

## 1. Crear el proyecto
1. Entra a [supabase.com](https://supabase.com) y crea un proyecto gratuito (región cercana al negocio).
2. Copia de **Project Settings → API**:
   - **Project URL** (ej: `https://abcd1234.supabase.co`)
   - **service_role secret** (clave de servicio, guardarla bien, es la única que puede escribir)
   - **anon public key** (no se usa por ahora, la app solo escribe)

## 2. Crear las tablas
1. En el dashboard: **SQL Editor → New query**.
2. Pega el contenido de [`migration.sql`](migration.sql) y ejecútalo.
3. Verifica en **Table Editor** que aparecen: `products`, `store_inventory`, `movements`, `sales`, `sale_items`, `day_closures`, `warehouses`, `warehouse_inventory`, `waste`, `sync_state`, `consulta_pin`, `consulta_sessions`.

## 3. Desplegar la Edge Function
1. En el dashboard: **Edge Functions → Deploy**.
2. Selecciona la carpeta [`functions/consulta`](functions/consulta) (contiene `index.ts`).
3. Sin variables extra: usa las de Supabase automáticamente.
4. **IMPORTANTE:** en **Edge Functions → consulta**, desactiva el toggle
   **"Verify JWT with legacy secret"**. Si queda activado, el panel web recibe
   error `401 Missing authorization header` (el panel valida con PIN dentro de
   la función, no envía claves). El archivo [`config.toml`](config.toml) mantiene
   ese ajuste OFF al redesplegar con el CLI.

## 4. Conectar la app de escritorio
En **Configuración → Supabase · Acceso Online**:
1. Pega la Project URL y la service_role key → **Probar y Guardar**.
2. Pulsa **Activar** la sincronización automática (primera vez sincroniza todo).
3. Define el **PIN de consulta** (mínimo 4 dígitos) → se guarda en la nube.
4. Despliega el panel web (ver [`../panel/README.md`](../panel/README.md)) y pega su URL en el campo "Panel web".

## 5. Consultar desde el celular
Abrir la URL del panel desde cualquier navegador → ingresar el PIN → ver inventario, ventas y movimientos.

---

## Reiniciar datos (empezar de cero en otra PC)

Cuando se quiera migrar la app a otra PC con una base vacía, la nube debe
vaciarse también: si no, los ids de la base nueva (que reinician en 1) chocan
con los de la nube y el historial queda mezclado.

1. En el dashboard: **SQL Editor → New query**.
2. Pega el contenido de [`reset.sql`](reset.sql) y ejecútalo.
3. **IMPORTANTE:** no vuelvas a abrir la app de la PC anterior con la
   sincronización automática activa, o subirá de nuevo todo el historial.
4. En la PC nueva: **Configuración → Supabase · Acceso Online** → pega la
   Project URL y la service_role key → **Probar y Guardar** → **Activar** la
   sincronización: el primer sync sube todo desde cero.

Nota: el PIN del panel de consulta se conserva (la tabla `consulta_pin` no se
borra); los teléfonos solo deben volver a ingresar el PIN porque las sesiones
se limpian.

---

## Notas
- **Solo lectura:** la nube es un espejo; la app local sigue siendo la fuente de verdad.
- **Plan gratuito:** la base puede pausarse tras ~7 días sin actividad; al volver a conectarse la app reanuda la sincronización.
- **Seguridad:** `anon` no puede leer las tablas (RLS activado); la Edge Function valida el PIN y las sesiones expiran a las 12 h.
