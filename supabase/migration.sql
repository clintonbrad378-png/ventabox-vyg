-- ============================================================
-- VentaBox · Migración Supabase
-- Ejecutar en: Supabase Dashboard → SQL Editor → New query
-- Crea las tablas espejo, las políticas de seguridad y la
-- tabla de PIN de consulta remota.
-- ============================================================

-- ---------- Tablas espejo ----------

CREATE TABLE IF NOT EXISTS products (
    id BIGINT PRIMARY KEY,
    nombre TEXT NOT NULL,
    descripcion TEXT DEFAULT '',
    categoria TEXT DEFAULT '',
    precio_unitario DOUBLE PRECISION NOT NULL,
    cantidad_general DOUBLE PRECISION NOT NULL DEFAULT 0,
    unidad_medida TEXT NOT NULL DEFAULT 'Unidades',
    stock_minimo DOUBLE PRECISION NOT NULL DEFAULT 0,
    activo INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS store_inventory (
    id BIGINT PRIMARY KEY,
    product_id BIGINT NOT NULL,
    cantidad DOUBLE PRECISION NOT NULL DEFAULT 0,
    stock_minimo DOUBLE PRECISION NOT NULL DEFAULT 0,
    precio_venta DOUBLE PRECISION DEFAULT 0,
    unidad_medida TEXT DEFAULT 'Unidades',
    origen_almacen TEXT DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS movements (
    id BIGINT PRIMARY KEY,
    tipo TEXT NOT NULL,
    descripcion TEXT NOT NULL,
    product_id BIGINT,
    cantidad DOUBLE PRECISION,
    unidad_medida TEXT,
    referencia_id BIGINT,
    data TEXT DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sales (
    id BIGINT PRIMARY KEY,
    total DOUBLE PRECISION NOT NULL,
    dependiente TEXT DEFAULT '',
    modo_pago TEXT DEFAULT 'efectivo',
    monto_transferencia DOUBLE PRECISION DEFAULT 0,
    monto_efectivo DOUBLE PRECISION DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sale_items (
    id BIGINT PRIMARY KEY,
    sale_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    cantidad DOUBLE PRECISION NOT NULL,
    precio_unitario DOUBLE PRECISION NOT NULL,
    subtotal DOUBLE PRECISION NOT NULL,
    precio_costo DOUBLE PRECISION DEFAULT 0,
    ganancia DOUBLE PRECISION DEFAULT 0
);

CREATE TABLE IF NOT EXISTS day_closures (
    fecha TEXT PRIMARY KEY,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS warehouses (
    id BIGINT PRIMARY KEY,
    nombre TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS warehouse_inventory (
    id BIGINT PRIMARY KEY,
    warehouse_id BIGINT NOT NULL,
    product_id BIGINT NOT NULL,
    cantidad DOUBLE PRECISION NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS waste (
    id BIGINT PRIMARY KEY,
    product_id BIGINT NOT NULL,
    cantidad DOUBLE PRECISION NOT NULL,
    precio_costo DOUBLE PRECISION NOT NULL,
    destino TEXT DEFAULT '',
    tipo_origen TEXT DEFAULT 'tienda',
    created_at TEXT NOT NULL
);

-- Marca temporal de la última sincronización
CREATE TABLE IF NOT EXISTS sync_state (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- PIN de consulta remota (lo escribe únicamente la app con service role)
CREATE TABLE IF NOT EXISTS consulta_pin (
    id TEXT PRIMARY KEY,
    pin_hash TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Sesiones emitidas por la edge function tras login correcto
CREATE TABLE IF NOT EXISTS consulta_sessions (
    token_hash TEXT PRIMARY KEY,
    exp BIGINT NOT NULL
);

-- ---------- Índices útiles ----------

CREATE INDEX IF NOT EXISTS idx_store_inventory_product ON store_inventory (product_id);
CREATE INDEX IF NOT EXISTS idx_sales_created ON sales (created_at);
CREATE INDEX IF NOT EXISTS idx_sale_items_sale ON sale_items (sale_id);
CREATE INDEX IF NOT EXISTS idx_movements_created ON movements (created_at);
CREATE INDEX IF NOT EXISTS idx_warehouse_inventory_wh ON warehouse_inventory (warehouse_id);

-- ---------- Seguridad (RLS) ----------
-- La app y la edge function usan service_role (omite RLS).
-- anon (clave pública de la web) NO puede leer ni escribir nada:
-- la edge function es el único punto de acceso para el celular.

ALTER TABLE products ENABLE ROW LEVEL SECURITY;
ALTER TABLE store_inventory ENABLE ROW LEVEL SECURITY;
ALTER TABLE movements ENABLE ROW LEVEL SECURITY;
ALTER TABLE sales ENABLE ROW LEVEL SECURITY;
ALTER TABLE sale_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE day_closures ENABLE ROW LEVEL SECURITY;
ALTER TABLE warehouses ENABLE ROW LEVEL SECURITY;
ALTER TABLE warehouse_inventory ENABLE ROW LEVEL SECURITY;
ALTER TABLE waste ENABLE ROW LEVEL SECURITY;
ALTER TABLE sync_state ENABLE ROW LEVEL SECURITY;
ALTER TABLE consulta_pin ENABLE ROW LEVEL SECURITY;
ALTER TABLE consulta_sessions ENABLE ROW LEVEL SECURITY;

-- ---------- Edge function ----------
-- Supabase Dashboard → Edge Functions → Deploy → seleccionar carpeta
-- "supabase/functions/consulta". Código en index.ts.
-- Variables de entorno: no requiere configuración extra (usa las de Supabase).
