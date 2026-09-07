use rusqlite::{Connection, Result};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::license::LicenseGuard;

const EXPECTED_TABLES: [&str; 18] = [
    "products",
    "store_inventory",
    "movements",
    "sales",
    "sale_items",
    "day_closures",
    "warehouses",
    "warehouse_inventory",
    "app_config",
    "waste",
    "business_expenses",
    "negocios",
    "negocio_inventory",
    "negocio_sales",
    "negocio_sale_items",
    "negocio_gastos",
    "negocio_mermas",
    "negocio_config",
];

enum DatabaseHealth {
    Ok,
    Fresh,
    Corrupt(String),
}

pub struct Database {
    pub conn: Mutex<Connection>,
    pub licencia: LicenseGuard,
}

impl Database {
    pub fn new(app_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&app_dir).ok();
        let db_path = app_dir.join("ventaboxinventory.db");
        Self::migrar_db_legacy(&app_dir, &db_path);

        let conn = Self::open_or_recreate(&db_path)?;
        let db = Database {
            conn: Mutex::new(conn),
            licencia: LicenseGuard::new(&app_dir),
        };
        db.initialize()?;
        db.migrate()?;
        Ok(db)
    }

    /// Si existía la base de datos con el nombre anterior (`ventaboxinventary.db`),
    /// la copia a `ventaboxinventory.db` para no perder datos de instalaciones viejas.
    ///
    /// Busca en dos ubicaciones: el directorio actual (desarrollos locales) y el
    /// directorio del identifier anterior (`com.jrr.ventaboxinventary`, instalaciones
    /// existentes). Al migrar también copia los archivos WAL/SHM asociados y, si la
    /// base venía del directorio anterior, la licencia activa para no invalidarla.
    fn migrar_db_legacy(app_dir: &std::path::Path, db_path: &std::path::Path) {
        if db_path.exists() {
            return;
        }

        let legacy_dir = std::path::PathBuf::from("com.jrr.ventaboxinventary");
        let legacy_mismo_dir = app_dir.join("ventaboxinventary.db");
        let legacy_anterior_dir = app_dir.parent().map(|p| p.join(&legacy_dir).join("ventaboxinventary.db"));

        let src = if legacy_mismo_dir.exists() {
            Some(legacy_mismo_dir)
        } else {
            legacy_anterior_dir.filter(|p| p.exists())
        };
        let Some(src) = src else {
            return;
        };

        if let Err(e) = std::fs::copy(&src, db_path) {
            eprintln!("No se pudo migrar la base de datos anterior: {}", e);
            return;
        }

        for ext in ["-wal", "-shm"] {
            let s = std::path::PathBuf::from(format!("{}{}", src.display(), ext));
            if s.exists() {
                let d = std::path::PathBuf::from(format!("{}{}", db_path.display(), ext));
                std::fs::copy(&s, &d).ok();
            }
        }

        let viene_del_dir_anterior = app_dir.parent().map(|p| p.join(&legacy_dir)) == src.parent().map(|p| p.to_path_buf());
        if viene_del_dir_anterior {
            if let Some(old_dir) = src.parent() {
                for nombre in ["licencia.lic", ".license_state"] {
                    let destino = app_dir.join(nombre);
                    if !destino.exists() {
                        std::fs::copy(old_dir.join(nombre), &destino).ok();
                    }
                }
            }
        }
    }

    fn open_or_recreate(db_path: &std::path::Path) -> Result<Connection> {
        let conn = match Connection::open(db_path) {
            Ok(conn) => conn,
            Err(e) => {
                eprintln!("No se pudo abrir la base de datos ({}), recreando con respaldo...", e);
                Self::backup_and_recreate(db_path)?;
                Connection::open(db_path)?
            }
        };
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let _ = conn.busy_timeout(std::time::Duration::from_secs(10));

        // Ensure waste table exists (for databases created before waste support).
        // Debe correr ANTES de check_database: EXPECTED_TABLES incluye "waste" y
        // una base vieja sin esa tabla no debe ser tratada como corrupta.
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
                    incluir_en_calculo INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL
                )"
            ).map_err(|e| {
                eprintln!("Failed to create waste table: {}", e);
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                    Some(format!("Failed to create waste table: {}", e)),
                )
            })?;
        } else {
            // Ensure incluir_en_calculo column exists in existing waste table
            let has_include_col: bool = conn
                .prepare("PRAGMA table_info(waste)")
                .and_then(|mut stmt| {
                    let rows = stmt.query_map([], |row| {
                        let name: String = row.get(1)?;
                        Ok(name)
                    })?;
                    let mut found = false;
                    for r in rows {
                        if let Ok(name) = r {
                            if name == "incluir_en_calculo" {
                                found = true;
                                break;
                            }
                        }
                    }
                    Ok(found)
                })
                .unwrap_or(false);
            if !has_include_col {
                conn.execute(
                    "ALTER TABLE waste ADD COLUMN incluir_en_calculo INTEGER NOT NULL DEFAULT 1",
                    [],
                ).ok();
            }
        }

        // Ensure business_expenses table exists
        let has_business_expenses: bool = conn
            .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='business_expenses'")
            .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
            .map(|count| count > 0)
            .unwrap_or(false);
        if !has_business_expenses {
            conn.execute_batch(
                "CREATE TABLE business_expenses (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    tipo TEXT NOT NULL,
                    categoria TEXT NOT NULL,
                    descripcion TEXT DEFAULT '',
                    monto REAL NOT NULL,
                    fecha TEXT NOT NULL,
                    fecha_fin TEXT,
                    frecuencia TEXT,
                    activo INTEGER NOT NULL DEFAULT 1,
                    incluir_en_calculo INTEGER NOT NULL DEFAULT 1,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_business_expenses_fecha ON business_expenses(fecha);
                CREATE INDEX IF NOT EXISTS idx_business_expenses_tipo ON business_expenses(tipo);
                CREATE INDEX IF NOT EXISTS idx_business_expenses_categoria ON business_expenses(categoria);"
            ).map_err(|e| {
                eprintln!("Failed to create business_expenses table: {}", e);
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                    Some(format!("Failed to create business_expenses table: {}", e)),
                )
            })?;
        }

        // Ensure negocios tables exist (for databases created before Mi Cadena)
        // Debe correr ANTES de check_database
        for table_sql in [
            "CREATE TABLE IF NOT EXISTS negocios (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                descripcion TEXT NOT NULL DEFAULT '',
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS negocio_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL DEFAULT 0,
                precio_venta REAL NOT NULL DEFAULT 0,
                stock_minimo REAL NOT NULL DEFAULT 0,
                unidad_medida TEXT DEFAULT 'Unidades',
                updated_at TEXT NOT NULL,
                UNIQUE(negocio_id, product_id)
            )",
            "CREATE TABLE IF NOT EXISTS negocio_sales (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                total REAL NOT NULL,
                dependiente TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                modo_pago TEXT NOT NULL DEFAULT 'efectivo',
                monto_transferencia REAL NOT NULL DEFAULT 0,
                monto_efectivo REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS negocio_sale_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_sale_id INTEGER NOT NULL REFERENCES negocio_sales(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_unitario REAL NOT NULL,
                subtotal REAL NOT NULL,
                precio_costo REAL NOT NULL DEFAULT 0,
                ganancia REAL NOT NULL DEFAULT 0
            )",
            "CREATE TABLE IF NOT EXISTS negocio_gastos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                categoria TEXT NOT NULL DEFAULT 'General',
                descripcion TEXT NOT NULL DEFAULT '',
                monto REAL NOT NULL,
                fecha TEXT NOT NULL,
                created_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS negocio_mermas (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL DEFAULT 0,
                precio_venta REAL NOT NULL DEFAULT 0,
                destino TEXT NOT NULL DEFAULT '',
                gasto_id INTEGER,
                created_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS negocio_config (
                negocio_id INTEGER PRIMARY KEY REFERENCES negocios(id) ON DELETE CASCADE,
                limite_transferencia REAL NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            )",
        ] {
            conn.execute(table_sql, []).ok();
        }

        match Self::check_database(&conn) {
            DatabaseHealth::Ok | DatabaseHealth::Fresh => Ok(conn),
            DatabaseHealth::Corrupt(reason) => {
                eprintln!("Base de datos corrupta ({}), recreando con respaldo...", reason);
                drop(conn);
                Self::backup_and_recreate(db_path)?;
                let conn = Connection::open(db_path)?;
                conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
                let _ = conn.busy_timeout(std::time::Duration::from_secs(10));
                Ok(conn)
            }
        }
    }

    fn backup_and_recreate(db_path: &std::path::Path) -> Result<()> {
        let backup = std::path::PathBuf::from(format!("{}.corrupt.bak", db_path.display()));
        if std::fs::rename(db_path, &backup).is_err() {
            std::fs::remove_file(db_path).ok();
        }
        std::fs::remove_file(db_path.with_extension("db-wal")).ok();
        std::fs::remove_file(db_path.with_extension("db-shm")).ok();
        eprintln!("Base de datos corrupta respaldada en: {}", backup.display());

        let conn = Connection::open(db_path).map_err(|e| {
            eprintln!("No se pudo recrear la base de datos: {}", e);
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                Some(format!("No se pudo recrear la base de datos: {}", e)),
            )
        })?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let _ = conn.busy_timeout(std::time::Duration::from_secs(10));
        Ok(())
    }

    fn check_database(conn: &Connection) -> DatabaseHealth {
        let quick_check: String = conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap_or_else(|_| "error".to_string());
        if quick_check != "ok" {
            return DatabaseHealth::Corrupt(format!("quick_check: {}", quick_check));
        }

        let table_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if table_count == 0 {
            return DatabaseHealth::Fresh;
        }

        for table in EXPECTED_TABLES {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    rusqlite::params![table],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if exists == 0 {
                return DatabaseHealth::Corrupt(format!("falta la tabla '{}'", table));
            }
        }
        DatabaseHealth::Ok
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
                modo_pago TEXT NOT NULL DEFAULT 'efectivo',
                monto_transferencia REAL NOT NULL DEFAULT 0,
                monto_efectivo REAL NOT NULL DEFAULT 0,
                estado TEXT NOT NULL DEFAULT 'completada',
                cliente TEXT DEFAULT '',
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

            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS waste (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL,
                destino TEXT NOT NULL DEFAULT '',
                tipo_origen TEXT NOT NULL DEFAULT 'tienda',
                incluir_en_calculo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS business_expenses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tipo TEXT NOT NULL,
                categoria TEXT NOT NULL,
                descripcion TEXT DEFAULT '',
                monto REAL NOT NULL,
                fecha TEXT NOT NULL,
                fecha_fin TEXT,
                frecuencia TEXT,
                activo INTEGER NOT NULL DEFAULT 1,
                incluir_en_calculo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS negocios (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                descripcion TEXT NOT NULL DEFAULT '',
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS negocio_inventory (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL DEFAULT 0,
                precio_venta REAL NOT NULL DEFAULT 0,
                stock_minimo REAL NOT NULL DEFAULT 0,
                unidad_medida TEXT DEFAULT 'Unidades',
                updated_at TEXT NOT NULL,
                UNIQUE(negocio_id, product_id)
            );

            CREATE TABLE IF NOT EXISTS negocio_sales (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                total REAL NOT NULL,
                dependiente TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                modo_pago TEXT NOT NULL DEFAULT 'efectivo',
                monto_transferencia REAL NOT NULL DEFAULT 0,
                monto_efectivo REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS negocio_sale_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_sale_id INTEGER NOT NULL REFERENCES negocio_sales(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_unitario REAL NOT NULL,
                subtotal REAL NOT NULL,
                precio_costo REAL NOT NULL DEFAULT 0,
                ganancia REAL NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS negocio_gastos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                categoria TEXT NOT NULL DEFAULT 'General',
                descripcion TEXT NOT NULL DEFAULT '',
                monto REAL NOT NULL,
                fecha TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS negocio_mermas (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                negocio_id INTEGER NOT NULL REFERENCES negocios(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL DEFAULT 0,
                precio_venta REAL NOT NULL DEFAULT 0,
                destino TEXT NOT NULL DEFAULT '',
                gasto_id INTEGER,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS negocio_config (
                negocio_id INTEGER PRIMARY KEY REFERENCES negocios(id) ON DELETE CASCADE,
                limite_transferencia REAL NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL
            );
        ")?;
        Ok(())
    }

    pub(crate) fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISUSE),
            Some("Mutex poisoned".into())
        ))?;

        // Create schema_migrations table if it doesn't exist
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );"
        ).ok();

        // Get current applied version
        let current_version: i64 = conn
            .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |row| row.get(0))
            .unwrap_or(0);

        // Define all migrations with version numbers
        // Versions 1-23: existing ALTER TABLE migrations
        // Version 24: products UNIQUE constraint removal
        // Version 25: warehouse_inventory UNIQUE index
        // Version 26: business_expenses indexes
        // Version 27: movements indexes
        // Version 28: sales indexes
        // Version 29: negocio_sales indexes

        let migrations: Vec<(i64, &str)> = vec![
            (1, "ALTER TABLE products ADD COLUMN categoria TEXT DEFAULT ''"),
            (2, "ALTER TABLE products ADD COLUMN cantidad_general REAL NOT NULL DEFAULT 0"),
            (3, "ALTER TABLE products ADD COLUMN unidad_medida TEXT NOT NULL DEFAULT 'Unidades'"),
            (4, "ALTER TABLE store_inventory ADD COLUMN precio_venta REAL DEFAULT 0"),
            (5, "ALTER TABLE store_inventory ADD COLUMN unidad_medida TEXT DEFAULT 'Unidades'"),
            (6, "ALTER TABLE movements ADD COLUMN unidad_medida TEXT DEFAULT ''"),
            (7, "ALTER TABLE movements ADD COLUMN data TEXT DEFAULT ''"),
            (8, "ALTER TABLE sales ADD COLUMN dependiente TEXT DEFAULT ''"),
            (9, "ALTER TABLE sale_items ADD COLUMN precio_costo REAL DEFAULT 0"),
            (10, "ALTER TABLE sale_items ADD COLUMN ganancia REAL DEFAULT 0"),
            (11, "ALTER TABLE products ADD COLUMN activo INTEGER DEFAULT 1"),
            (12, "ALTER TABLE store_inventory ADD COLUMN origen_almacen TEXT DEFAULT ''"),
            (13, "ALTER TABLE products ADD COLUMN stock_minimo REAL NOT NULL DEFAULT 0"),
            (14, "ALTER TABLE sales ADD COLUMN modo_pago TEXT DEFAULT 'efectivo'"),
            (15, "ALTER TABLE sales ADD COLUMN monto_transferencia REAL DEFAULT 0"),
            (16, "ALTER TABLE sales ADD COLUMN monto_efectivo REAL DEFAULT 0"),
            (17, "ALTER TABLE sales ADD COLUMN estado TEXT NOT NULL DEFAULT 'completada'"),
            (18, "ALTER TABLE sales ADD COLUMN cliente TEXT DEFAULT ''"),
            (19, "ALTER TABLE waste ADD COLUMN incluir_en_calculo INTEGER NOT NULL DEFAULT 1"),
            (20, "ALTER TABLE negocio_sales ADD COLUMN modo_pago TEXT NOT NULL DEFAULT 'efectivo'"),
            (21, "ALTER TABLE negocio_sales ADD COLUMN monto_transferencia REAL NOT NULL DEFAULT 0"),
            (22, "ALTER TABLE negocio_sales ADD COLUMN monto_efectivo REAL NOT NULL DEFAULT 0"),
            (23, "ALTER TABLE movements ADD COLUMN created_at TEXT DEFAULT ''"), // existing migration in some versions
        ];

        // Run new versioned migrations
        for (version, sql) in migrations {
            if version > current_version {
                if let Err(e) = conn.execute(sql, []) {
                    eprintln!("Migración v{} omitida ({}): {}", version, sql, e);
                } else {
                    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    conn.execute(
                        "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                        rusqlite::params![version, now],
                    ).ok();
                }
            }
        }

        // Check if we need to run the products UNIQUE constraint migration (v24)
        if current_version < 24 {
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
                        stock_minimo REAL NOT NULL DEFAULT 0,
                        activo INTEGER NOT NULL DEFAULT 1,
                        created_at TEXT NOT NULL,
                        updated_at TEXT NOT NULL
                    );
                    INSERT INTO products_new SELECT id, nombre, descripcion, COALESCE(categoria,''), precio_unitario, COALESCE(cantidad_general,0), COALESCE(unidad_medida,'Unidades'), COALESCE(stock_minimo,0), COALESCE(activo,1), created_at, updated_at FROM products;
                    DROP TABLE products;
                    ALTER TABLE products_new RENAME TO products;"
                ).ok();
                conn.execute_batch("PRAGMA foreign_keys=ON").ok();
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (24, ?1)",
                rusqlite::params![now],
            ).ok();
        }

        // Deduplicate warehouse_inventory and enforce UNIQUE(warehouse_id, product_id) - v25
        if current_version < 25 {
            let has_index: i64 = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_warehouse_inventory_uniq'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .unwrap_or(0);
            if has_index == 0 {
                if let Err(e) = conn.execute_batch(
                    "UPDATE warehouse_inventory
                     SET cantidad = (
                         SELECT SUM(w2.cantidad) FROM warehouse_inventory w2
                         WHERE w2.warehouse_id = warehouse_inventory.warehouse_id
                           AND w2.product_id = warehouse_inventory.product_id
                     )
                     WHERE id IN (
                         SELECT MAX(id) FROM warehouse_inventory GROUP BY warehouse_id, product_id
                     );
                     DELETE FROM warehouse_inventory
                     WHERE id NOT IN (
                         SELECT MAX(id) FROM warehouse_inventory GROUP BY warehouse_id, product_id
                     );
                CREATE UNIQUE INDEX IF NOT EXISTS idx_warehouse_inventory_uniq
                         ON warehouse_inventory (warehouse_id, product_id);"
                ) {
                    eprintln!("Migración v25 warehouse_inventory UNIQUE falló: {}", e);
                }
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (25, ?1)",
                rusqlite::params![now],
            ).ok();
        }

        // Indexes for business_expenses - v26
        if current_version < 26 {
            let has_expense_idx: i64 = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_business_expenses_fecha'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .unwrap_or(0);
            if has_expense_idx == 0 {
                if let Err(e) = conn.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_business_expenses_fecha ON business_expenses(fecha);
                     CREATE INDEX IF NOT EXISTS idx_business_expenses_tipo ON business_expenses(tipo);
                     CREATE INDEX IF NOT EXISTS idx_business_expenses_categoria ON business_expenses(categoria);"
                ) {
                    eprintln!("Migración v26 business_expenses indexes falló: {}", e);
                }
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (26, ?1)",
                rusqlite::params![now],
            ).ok();
        }

        // Indexes for movements (hot query paths) - v27
        if current_version < 27 {
            let has_mov_idx: i64 = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_movements_product_id'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .unwrap_or(0);
            if has_mov_idx == 0 {
                if let Err(e) = conn.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_movements_product_id ON movements(product_id);
                     CREATE INDEX IF NOT EXISTS idx_movements_referencia_id ON movements(referencia_id);
                     CREATE INDEX IF NOT EXISTS idx_movements_tipo ON movements(tipo);"
                ) {
                    eprintln!("Migración v27 movements indexes falló: {}", e);
                }
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (27, ?1)",
                rusqlite::params![now],
            ).ok();
        }

        // Indexes for sales (hot query paths) - v28
        if current_version < 28 {
            let has_sales_idx: i64 = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_sales_created_at'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .unwrap_or(0);
            if has_sales_idx == 0 {
                if let Err(e) = conn.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_sales_created_at ON sales(created_at);
                     CREATE INDEX IF NOT EXISTS idx_sales_estado ON sales(estado);"
                ) {
                    eprintln!("Migración v28 sales indexes falló: {}", e);
                }
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (28, ?1)",
                rusqlite::params![now],
            ).ok();
        }

        // Indexes for negocio_sales (hot query paths) - v29
        if current_version < 29 {
            let has_negocio_sales_idx: i64 = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_negocio_sales_negocio_id'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .unwrap_or(0);
            if has_negocio_sales_idx == 0 {
                if let Err(e) = conn.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_negocio_sales_negocio_id ON negocio_sales(negocio_id);
                     CREATE INDEX IF NOT EXISTS idx_negocio_sales_created_at ON negocio_sales(created_at);"
                ) {
                    eprintln!("Migración v29 negocio_sales indexes falló: {}", e);
                }
            }
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
conn.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (29, ?1)",
                rusqlite::params![now],
            ).ok();
        }
Ok(())
    }

    /// Ejecuta `f` dentro de una transacción IMMEDIATE.
    ///
    /// El Mutex se mantiene bloqueado mientras el closure corre, por lo que
    /// `f` DEBE operar únicamente sobre el `&Connection` recibido y nunca
    /// llamar métodos de `Database` ni intentar lockear el Mutex de nuevo
    /// (el Mutex no es reentrante: produciría un deadlock).
    pub fn with_transaction<F, T>(&self, f: F) -> std::result::Result<T, String>
    where
        F: FnOnce(&Connection) -> std::result::Result<T, String>,
    {
        let mut conn = self.conn.lock().map_err(|e| e.to_string())?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|e| e.to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(nombre: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vb_mig_{}_{}", nombre, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn migra_db_legacy_del_mismo_directorio() {
        let dir = temp_dir("mismo");
        let legacy = dir.join("ventaboxinventary.db");
        fs::write(&legacy, b"datos viejos").unwrap();
        fs::write(format!("{}-wal", legacy.display()), b"wal").unwrap();

        let nuevo = dir.join("ventaboxinventory.db");
        Database::migrar_db_legacy(&dir, &nuevo);

        assert_eq!(fs::read(&nuevo).unwrap(), b"datos viejos");
        assert_eq!(fs::read(format!("{}-wal", nuevo.display())).unwrap(), b"wal");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn migra_db_legacy_del_directorio_del_identifier_anterior() {
        let raiz = temp_dir("anterior");
        let antiguo = raiz.join("com.jrr.ventaboxinventary");
        fs::create_dir_all(&antiguo).unwrap();
        fs::write(antiguo.join("ventaboxinventary.db"), b"db antigua").unwrap();
        fs::write(antiguo.join("licencia.lic"), b"licencia valida").unwrap();
        fs::write(antiguo.join(".license_state"), b"estado").unwrap();

        let nuevo_dir = raiz.join("com.jrr.ventaboxinventory");
        fs::create_dir_all(&nuevo_dir).unwrap();
        let nuevo = nuevo_dir.join("ventaboxinventory.db");
        Database::migrar_db_legacy(&nuevo_dir, &nuevo);

        assert_eq!(fs::read(&nuevo).unwrap(), b"db antigua");
        assert_eq!(fs::read(nuevo_dir.join("licencia.lic")).unwrap(), b"licencia valida");
        assert_eq!(fs::read(nuevo_dir.join(".license_state")).unwrap(), b"estado");
        fs::remove_dir_all(&raiz).ok();
    }

    #[test]
    fn no_migra_si_ya_existe_la_db_nueva() {
        let dir = temp_dir("existente");
        fs::write(dir.join("ventaboxinventory.db"), b"nueva").unwrap();
        fs::write(dir.join("ventaboxinventary.db"), b"vieja").unwrap();

        let nuevo = dir.join("ventaboxinventory.db");
        Database::migrar_db_legacy(&dir, &nuevo);

        assert_eq!(fs::read(&nuevo).unwrap(), b"nueva");
        fs::remove_dir_all(&dir).ok();
    }
}
