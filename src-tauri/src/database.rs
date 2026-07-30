use rusqlite::{Connection, Result};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Database {
    pub conn: Mutex<Connection>,
}

impl Database {
    pub fn new(app_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&app_dir).ok();
        let db_path = app_dir.join("ventaboxinventary.db");

        let conn = Self::open_or_recreate(&db_path)?;
        let db = Database { conn: Mutex::new(conn) };
        db.initialize()?;
        db.migrate()?;
        Ok(db)
    }

    fn open_or_recreate(db_path: &std::path::Path) -> Result<Connection> {
        match Connection::open(db_path) {
            Ok(conn) => {
                conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
                let ok = conn
                    .prepare("SELECT COUNT(*) FROM products")
                    .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                    .is_ok();
                if ok {
                    return Ok(conn);
                }
                eprintln!("Database corrupt, recreating...");
                drop(conn);
                std::fs::remove_file(db_path).ok();
                std::fs::remove_file(db_path.with_extension("db-wal")).ok();
                std::fs::remove_file(db_path.with_extension("db-shm")).ok();
                let conn = Connection::open(db_path)?;
                conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
                Ok(conn)
            }
            Err(_) => {
                eprintln!("Cannot open database, recreating...");
                std::fs::remove_file(db_path).ok();
                let conn = Connection::open(db_path)?;
                conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
                Ok(conn)
            }
        }
    }

    fn initialize(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISUSE),
            Some("Mutex poisoned".into())
        ))?;
        conn.execute_batch("
            CREATE TABLE IF NOT EXISTS products (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                descripcion TEXT DEFAULT '',
                categoria TEXT DEFAULT '',
                precio_unitario REAL NOT NULL,
                cantidad_general REAL NOT NULL DEFAULT 0,
                unidad_medida TEXT NOT NULL DEFAULT 'Unidades',
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS store_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL UNIQUE REFERENCES products(id),
                cantidad REAL NOT NULL DEFAULT 0,
                stock_minimo REAL NOT NULL DEFAULT 0,
                precio_venta REAL DEFAULT 0,
                unidad_medida TEXT DEFAULT 'Unidades',
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS movements (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tipo TEXT NOT NULL,
                descripcion TEXT NOT NULL,
                product_id INTEGER,
                cantidad REAL,
                unidad_medida TEXT,
                referencia_id INTEGER,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sales (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                total REAL NOT NULL,
                dependiente TEXT DEFAULT '',
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sale_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sale_id INTEGER NOT NULL REFERENCES sales(id),
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_unitario REAL NOT NULL,
                subtotal REAL NOT NULL,
                precio_costo REAL DEFAULT 0,
                ganancia REAL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS day_closures (
                fecha TEXT PRIMARY KEY,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS warehouses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS warehouse_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                warehouse_id INTEGER NOT NULL REFERENCES warehouses(id),
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS app_config (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS waste (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL,
                destino TEXT NOT NULL DEFAULT '',
                tipo_origen TEXT NOT NULL DEFAULT 'tienda',
                created_at TEXT NOT NULL
            );
        ")?;
        Ok(())
    }

    fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISUSE),
            Some("Mutex poisoned".into())
        ))?;
        let migrations = [
            "ALTER TABLE products ADD COLUMN categoria TEXT DEFAULT ''",
            "ALTER TABLE products ADD COLUMN cantidad_general REAL NOT NULL DEFAULT 0",
            "ALTER TABLE products ADD COLUMN unidad_medida TEXT NOT NULL DEFAULT 'Unidades'",
            "ALTER TABLE store_inventory ADD COLUMN precio_venta REAL DEFAULT 0",
            "ALTER TABLE store_inventory ADD COLUMN unidad_medida TEXT DEFAULT 'Unidades'",
            "ALTER TABLE movements ADD COLUMN unidad_medida TEXT DEFAULT ''",
            "ALTER TABLE sales ADD COLUMN dependiente TEXT DEFAULT ''",
            "ALTER TABLE sale_items ADD COLUMN precio_costo REAL DEFAULT 0",
            "ALTER TABLE sale_items ADD COLUMN ganancia REAL DEFAULT 0",
            "ALTER TABLE products ADD COLUMN activo INTEGER DEFAULT 1",
            "ALTER TABLE store_inventory ADD COLUMN origen_almacen TEXT DEFAULT ''",
            "ALTER TABLE products ADD COLUMN stock_minimo REAL NOT NULL DEFAULT 0",
            "ALTER TABLE sales ADD COLUMN modo_pago TEXT DEFAULT 'efectivo'",
            "ALTER TABLE sales ADD COLUMN monto_transferencia REAL DEFAULT 0",
            "ALTER TABLE sales ADD COLUMN monto_efectivo REAL DEFAULT 0",
        ];
        for m in &migrations {
            conn.execute(m, []).ok();
        }

        // Ensure waste table exists (for databases created before waste support)
        let has_waste: bool = conn
            .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='waste'")
            .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
            .map(|count| count > 0)
            .unwrap_or(false);
        if !has_waste {
            conn.execute_batch(
                "CREATE TABLE waste (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    product_id INTEGER NOT NULL REFERENCES products(id),
                    cantidad REAL NOT NULL,
                    precio_costo REAL NOT NULL,
                    destino TEXT NOT NULL DEFAULT '',
                    tipo_origen TEXT NOT NULL DEFAULT 'tienda',
                    created_at TEXT NOT NULL
                )"
            ).map_err(|e| {
                eprintln!("Failed to create waste table: {}", e);
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                    Some(format!("Failed to create waste table: {}", e)),
                )
            })?;
        }

        // Remove UNIQUE constraint from products.nombre if present
        let has_unique: bool = conn
            .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='products' AND sql LIKE '%UNIQUE%'")
            .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
            .map(|count| count > 0)
            .unwrap_or(false);
        if has_unique {
            conn.execute_batch("PRAGMA foreign_keys=OFF").ok();
            conn.execute_batch(
                "CREATE TABLE products_new (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    nombre TEXT NOT NULL,
                    descripcion TEXT DEFAULT '',
                    categoria TEXT DEFAULT '',
                    precio_unitario REAL NOT NULL,
                    cantidad_general REAL NOT NULL DEFAULT 0,
                    unidad_medida TEXT NOT NULL DEFAULT 'Unidades',
                    activo INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                INSERT INTO products_new SELECT id, nombre, descripcion, COALESCE(categoria,''), precio_unitario, COALESCE(cantidad_general,0), COALESCE(unidad_medida,'Unidades'), COALESCE(activo,1), created_at, updated_at FROM products;
                DROP TABLE products;
                ALTER TABLE products_new RENAME TO products;"
            ).ok();
            conn.execute_batch("PRAGMA foreign_keys=ON").ok();
        }
        Ok(())
    }

    pub fn with_transaction<F, T>(&self, f: F) -> std::result::Result<T, String>
    where
        F: FnOnce(&Connection) -> std::result::Result<T, String>,
    {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let result = f(&tx);
        match result {
            Ok(val) => {
                tx.commit().map_err(|e| e.to_string())?;
                Ok(val)
            }
            Err(e) => {
                tx.rollback().ok();
                Err(e)
            }
        }
    }
}
