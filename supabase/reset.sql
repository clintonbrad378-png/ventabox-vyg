-- VentaBox · Reset total de la nube para empezar de cero en otra PC
-- Ejecutar en: Supabase Dashboard → SQL Editor
--
-- Borra TODOS los datos espejo de la nube (la app local es la fuente de
-- verdad, así que el contenido se vuelve a subir en el primer sync).
-- Conserva: consulta_pin (PIN del panel) y sync_state (timestamp de último sync).
-- Limpia: consulta_sessions (los teléfonos deben ingresar el PIN de nuevo).
--
-- Los ids no se reinician a propósito: los genera la app local (BIGINT
-- manual), no el servidor, por lo que RESTART IDENTITY no aplica aquí.
TRUNCATE TABLE products, store_inventory, movements, sales, sale_items,
  day_closures, warehouses, warehouse_inventory, waste, consulta_sessions CASCADE;