use rusqlite::{Connection, OptionalExtension, Result};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::applog;
use crate::license::LicenseGuard;

const EXPECTED_TABLES: [&str; 37] = [
    "products",
    "store_inventory",
    "movements",
    "sales",
    "sale_items",
    "day_closures",
    "stock_snapshots",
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
    "usuarios",
    "usuario_permisos",
    "empleados",
    "distribuidores",
    "distribuidor_productos",
    "compras",
    "compra_items",
    "price_history",
    "wifi_imports",
    "wifi_puntos",
    "wifi_imports_negocio",
    "sync_tombstones",
    "clientes",
    "credit_payments",
    "caja_sesiones",
    "caja_movimientos",
    "unidades_medida",
    "medios_basicos",
];

/// Se asegura de que `table` exista creándola si falta (para bases creadas
/// antes de v1.x). `check_database` exige todas las tablas de
/// EXPECTED_TABLES, así que esto debe correr antes del health check.
fn asegurar_tabla(conn: &Connection, nombre: &str, sql: &str) {
    let existe: bool = conn
        .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1")
        .and_then(|mut stmt| stmt.query_row(rusqlite::params![nombre], |row| row.get::<_, i64>(0)))
        .map(|count| count > 0)
        .unwrap_or(false);
    if !existe {
        if let Err(e) = conn.execute_batch(sql) {
            eprintln!("No se pudo crear la tabla {}: {}", nombre, e);
        }
    }
}

fn tiene_columna(conn: &Connection, tabla: &str, columna: &str) -> bool {
    conn.prepare(&format!("PRAGMA table_info({})", tabla))
        .and_then(|mut stmt| {
            let rows = stmt.query_map([], |row| {
                let name: String = row.get(1)?;
                Ok(name)
            })?;
            for row in rows {
                if let Ok(name) = row {
                    if name == columna {
                        return Ok(true);
                    }
                }
            }
            Ok(false)
        })
        .unwrap_or(false)
}

/// Añade columnas nuevas a tablas existentes sin romper bases antiguas.
fn asegurar_columna(conn: &Connection, tabla: &str, columna: &str, ddl: &str) {
    if !tiene_columna(conn, tabla, columna) {
        if let Err(e) = conn.execute(&format!("ALTER TABLE {} ADD COLUMN {}", tabla, ddl), []) {
            eprintln!("No se pudo añadir {}.{}: {}", tabla, columna, e);
        }
    }
}

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn tabla_existe(conn: &Connection, tabla: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
        rusqlite::params![tabla],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n > 0)
    .unwrap_or(false)
}

fn registrar_migracion(conn: &Connection, version: i64) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
        rusqlite::params![version, ahora()],
    )?;
    Ok(())
}

/// Ejecuta una migración de forma atómica. Si el closure falla, la
/// transacción se revierte y la versión NO se marca como aplicada.
fn migrar_en_transaccion<F>(conn: &Connection, f: F) -> Result<()>
where
    F: FnOnce(&Connection) -> Result<()>,
{
    let tx = conn.unchecked_transaction()?;
    f(&tx)?;
    tx.commit()?;
    Ok(())
}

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
        // La licencia se migra siempre que falte en el directorio nuevo,
        // aunque la BD nueva ya exista (antes quedaba atado a la migración
        // de la BD y podía perderse en una actualización).
        Self::migrar_licencia_legacy(&app_dir);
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

    /// Copia la licencia y los archivos de estado/demo/errores desde el
    /// directorio del identifier anterior (`com.jrr.ventaboxinventary`)
    /// siempre que falten en el directorio actual. Es independiente de la
    /// migración de la BD: antes solo se copiaba si la BD venía de ese
    /// directorio, y una actualización que ya había creado la BD nueva
    /// dejaba al usuario sin su licencia activa.
    /// Nunca sobrescribe un archivo ya presente en el directorio nuevo.
    fn migrar_licencia_legacy(app_dir: &std::path::Path) {
        let Some(old_dir) = app_dir
            .parent()
            .map(|p| p.join("com.jrr.ventaboxinventary"))
        else {
            return;
        };
        if old_dir == app_dir {
            return;
        }

        for nombre in [
            "licencia.lic",
            ".license_state",
            ".demo_usada",
            "demo.json",
            "errores.log",
        ] {
            let destino = app_dir.join(nombre);
            if destino.exists() {
                continue;
            }
            let origen = old_dir.join(nombre);
            if !origen.exists() {
                continue;
            }
            match std::fs::copy(&origen, &destino) {
                Ok(_) => applog::registrar_info(
                    app_dir,
                    "APP",
                    &format!("migrado {} desde el directorio del identifier anterior", nombre),
                ),
                Err(e) => applog::registrar_error(
                    app_dir,
                    "APP",
                    &format!("no se pudo migrar {} desde {:?}: {}", nombre, origen, e),
                ),
            }
        }
    }

    /// Si existía la base de datos con el nombre anterior (`ventaboxinventary.db`),
    /// la copia a `ventaboxinventory.db` para no perder datos de instalaciones viejas.
    ///
    /// Busca en dos ubicaciones: el directorio actual (desarrollos locales) y el
    /// directorio del identifier anterior (`com.jrr.ventaboxinventary`, instalaciones
    /// existentes). Al migrar también copia los archivos WAL/SHM asociados y los
    /// archivos de licencia/estado (ver `migrar_licencia_legacy`).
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
            applog::registrar_error(
                app_dir,
                "APP",
                &format!("no se pudo migrar la base de datos anterior desde {:?}: {}", src, e),
            );
            return;
        }

        for ext in ["-wal", "-shm"] {
            let s = std::path::PathBuf::from(format!("{}{}", src.display(), ext));
            if s.exists() {
                let d = std::path::PathBuf::from(format!("{}{}", db_path.display(), ext));
                std::fs::copy(&s, &d).ok();
            }
        }

        // La licencia/estado se migra también desde aquí (idempotente:
        // nunca sobrescribe lo que ya esté en el directorio nuevo).
        Self::migrar_licencia_legacy(app_dir);
    }

    fn open_or_recreate(db_path: &std::path::Path) -> Result<Connection> {
        // Un fallo al abrir (permisos, disco lleno, base bloqueada) NO significa
        // que la base esté corrupta: recrearla borraría datos buenos. Solo se
        // recrea cuando `quick_check` confirma corrupción real.
        let conn = Connection::open(db_path)?;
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
                bloqueado INTEGER NOT NULL DEFAULT 0,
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

        // Ensure access-control tables exist (for databases created before
        // per-user permissions). Debe correr ANTES de check_database:
        // EXPECTED_TABLES incluye "usuarios" y "usuario_permisos".
        // ("roles"/"role_permisos" se conservan como paso intermedio: el seed
        // v30 las usa y la migración v33 las elimina tras materializar.)
        for table_sql in [
            "CREATE TABLE IF NOT EXISTS roles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                descripcion TEXT NOT NULL DEFAULT '',
                es_sistema INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS role_permisos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
                seccion TEXT NOT NULL,
                UNIQUE(role_id, seccion)
            )",
            "CREATE INDEX IF NOT EXISTS idx_role_permisos_role ON role_permisos(role_id)",
            "CREATE TABLE IF NOT EXISTS usuarios (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                pin_hash TEXT,
                role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS usuario_permisos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                usuario_id INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
                seccion TEXT NOT NULL,
                UNIQUE(usuario_id, seccion)
            )",
            "CREATE INDEX IF NOT EXISTS idx_usuario_permisos_usuario ON usuario_permisos(usuario_id)",
        ] {
            conn.execute(table_sql, []).ok();
        }

        // Ensure empleados/distribuidores/compras tables exist (for databases
        // created before v31). Debe correr ANTES de check_database.
        for table_sql in [
            "CREATE TABLE IF NOT EXISTS empleados (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                puesto TEXT NOT NULL DEFAULT '',
                salario REAL NOT NULL DEFAULT 0,
                frecuencia TEXT NOT NULL DEFAULT 'monthly',
                fecha_ingreso TEXT NOT NULL DEFAULT '',
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            "CREATE INDEX IF NOT EXISTS idx_empleados_negocio ON empleados(negocio_id)",
            "CREATE TABLE IF NOT EXISTS distribuidores (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                contacto TEXT NOT NULL DEFAULT '',
                telefono TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            "CREATE TABLE IF NOT EXISTS distribuidor_productos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                distribuidor_id INTEGER NOT NULL REFERENCES distribuidores(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                precio_costo REAL NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL,
                UNIQUE(distribuidor_id, product_id)
            )",
            "CREATE INDEX IF NOT EXISTS idx_distribuidor_productos_dist ON distribuidor_productos(distribuidor_id)",
            "CREATE TABLE IF NOT EXISTS compras (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                distribuidor_id INTEGER NOT NULL REFERENCES distribuidores(id) ON DELETE RESTRICT,
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                fecha TEXT NOT NULL,
                factura TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                total REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            )",
            "CREATE INDEX IF NOT EXISTS idx_compras_distribuidor ON compras(distribuidor_id)",
            "CREATE INDEX IF NOT EXISTS idx_compras_fecha ON compras(fecha)",
            "CREATE TABLE IF NOT EXISTS compra_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                compra_id INTEGER NOT NULL REFERENCES compras(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL,
                subtotal REAL NOT NULL
            )",
            "CREATE INDEX IF NOT EXISTS idx_compra_items_compra ON compra_items(compra_id)",
        ] {
            conn.execute(table_sql, []).ok();
        }

        // Ensure price_history and wifi_imports tables exist (for databases
        // created before cost-weighting / LAN transfer). Debe correr ANTES de
        // check_database: EXPECTED_TABLES incluye ambas tablas.
        asegurar_tabla(
            &conn,
            "price_history",
            "CREATE TABLE price_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL REFERENCES products(id),
                precio REAL NOT NULL,
                cantidad REAL NOT NULL DEFAULT 1,
                costo_promedio REAL,
                stock_antes REAL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_price_history_product ON price_history(product_id);",
        );
        asegurar_tabla(
            &conn,
            "wifi_imports",
            "CREATE TABLE wifi_imports (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                origen TEXT NOT NULL,
                folio TEXT NOT NULL,
                sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
                created_at TEXT NOT NULL,
                UNIQUE(origen, folio)
            );
            CREATE INDEX IF NOT EXISTS idx_wifi_imports_sale ON wifi_imports(sale_id);",
        );
        // Puntos de venta WiFi: cada dispositivo (teléfono) puede estar
        // asignado a un negocio de Mi Cadena. negocio_id NULL = tienda
        // principal. También funciona de registro persistente de dispositivos
        // (alias, IP y último contacto sobreviven al reinicio). `nombre` es el
        // alias del gerente y `nombre_equipo` el que reporta el dispositivo.
        asegurar_tabla(
            &conn,
            "wifi_puntos",
            "CREATE TABLE wifi_puntos (
                dispositivo_id TEXT PRIMARY KEY,
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                nombre TEXT NOT NULL DEFAULT '',
                nombre_equipo TEXT NOT NULL DEFAULT '',
                ip TEXT NOT NULL DEFAULT '',
                ultima_conexion TEXT NOT NULL DEFAULT '',
                veces INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT ''
            )",
        );
        // Idempotencia de ventas WiFi importadas a negocios de Mi Cadena.
        // (las ventas a la tienda central viven en wifi_imports.sale_id,
        // que referencia sales(id); una tabla aparte evita mezclar claves
        // de negocio_sales con la FK de sales).
        asegurar_tabla(
            &conn,
            "wifi_imports_negocio",
            "CREATE TABLE wifi_imports_negocio (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                origen TEXT NOT NULL,
                folio TEXT NOT NULL,
                negocio_sale_id INTEGER NOT NULL REFERENCES negocio_sales(id) ON DELETE CASCADE,
                created_at TEXT NOT NULL,
                UNIQUE(origen, folio)
            );
            CREATE INDEX IF NOT EXISTS idx_wifi_imports_negocio_sale
                ON wifi_imports_negocio(negocio_sale_id);",
        );
        // sales.subida_lan: fila de la cola de envío por WiFi (móvil).
        // 0 = pendiente de enviar; 1 = enviada (o generada en escritorio,
        // que solo recibe y nunca envía).
        asegurar_columna(&conn, "sales", "subida_lan", "subida_lan INTEGER NOT NULL DEFAULT 1");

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
        // Nunca se borra la base original: si el renombrado falla, se devuelve
        // el error y la app no arranca en un estado destructivo.
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let mut backup = std::path::PathBuf::from(format!(
            "{}.corrupt-{}.bak",
            db_path.display(),
            stamp
        ));
        let mut n = 1;
        while backup.exists() {
            backup = std::path::PathBuf::from(format!(
                "{}.corrupt-{}-{}.bak",
                db_path.display(),
                stamp,
                n
            ));
            n += 1;
        }

        std::fs::rename(db_path, &backup).map_err(|e| {
            rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
                Some(format!(
                    "No se pudo respaldar la base corrupta en '{}': {}",
                    backup.display(),
                    e
                )),
            )
        })?;
        // Mover también WAL/SHM para que el respaldo sea consistente y no
        // contaminen la base nueva.
        for suffix in ["-wal", "-shm"] {
            let origen = std::path::PathBuf::from(format!("{}{}", db_path.display(), suffix));
            if origen.exists() {
                let destino = std::path::PathBuf::from(format!("{}{}", backup.display(), suffix));
                if let Err(e) = std::fs::rename(&origen, &destino) {
                    eprintln!(
                        "No se pudo mover '{}' al respaldo ({}); se conserva en su sitio",
                        origen.display(),
                        e
                    );
                }
            }
        }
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

        // Una tabla que falta en una base antigua no es corrupción: `initialize`
        // la crea con CREATE TABLE IF NOT EXISTS sin tocar los datos existentes.
        for table in EXPECTED_TABLES {
            let exists: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    rusqlite::params![table],
                    |row| row.get(0),
                )
                .unwrap_or(0);
            if exists == 0 {
                eprintln!("Aviso: falta la tabla '{}'; se creará al inicializar", table);
            }
        }
        DatabaseHealth::Ok
    }

    pub(crate) fn initialize(&self) -> Result<()> {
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

            -- Stock de tienda al inicio de cada día (Mi Caja > Existencias del
            -- día). Local por equipo: no se sincroniza a la nube.
            CREATE TABLE IF NOT EXISTS stock_snapshots (
                fecha TEXT NOT NULL,
                product_id INTEGER NOT NULL,
                cantidad REAL NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (fecha, product_id)
            );

            CREATE TABLE IF NOT EXISTS warehouses (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                bloqueado INTEGER NOT NULL DEFAULT 0,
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
                bloqueado INTEGER NOT NULL DEFAULT 0,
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

            CREATE TABLE IF NOT EXISTS roles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                descripcion TEXT NOT NULL DEFAULT '',
                es_sistema INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS role_permisos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
                seccion TEXT NOT NULL,
                UNIQUE(role_id, seccion)
            );
            CREATE INDEX IF NOT EXISTS idx_role_permisos_role ON role_permisos(role_id);

            CREATE TABLE IF NOT EXISTS usuarios (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE,
                pin_hash TEXT,
                role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS usuario_permisos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                usuario_id INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
                seccion TEXT NOT NULL,
                UNIQUE(usuario_id, seccion)
            );
            CREATE INDEX IF NOT EXISTS idx_usuario_permisos_usuario ON usuario_permisos(usuario_id);

            CREATE TABLE IF NOT EXISTS empleados (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                puesto TEXT NOT NULL DEFAULT '',
                salario REAL NOT NULL DEFAULT 0,
                frecuencia TEXT NOT NULL DEFAULT 'monthly',
                fecha_ingreso TEXT NOT NULL DEFAULT '',
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_empleados_negocio ON empleados(negocio_id);

            CREATE TABLE IF NOT EXISTS distribuidores (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                contacto TEXT NOT NULL DEFAULT '',
                telefono TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS distribuidor_productos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                distribuidor_id INTEGER NOT NULL REFERENCES distribuidores(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                precio_costo REAL NOT NULL DEFAULT 0,
                updated_at TEXT NOT NULL,
                UNIQUE(distribuidor_id, product_id)
            );
            CREATE INDEX IF NOT EXISTS idx_distribuidor_productos_dist ON distribuidor_productos(distribuidor_id);

            CREATE TABLE IF NOT EXISTS compras (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                distribuidor_id INTEGER NOT NULL REFERENCES distribuidores(id) ON DELETE RESTRICT,
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                fecha TEXT NOT NULL,
                factura TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                total REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_compras_distribuidor ON compras(distribuidor_id);
            CREATE INDEX IF NOT EXISTS idx_compras_fecha ON compras(fecha);

            CREATE TABLE IF NOT EXISTS compra_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                compra_id INTEGER NOT NULL REFERENCES compras(id) ON DELETE CASCADE,
                product_id INTEGER NOT NULL REFERENCES products(id),
                cantidad REAL NOT NULL,
                precio_costo REAL NOT NULL,
                subtotal REAL NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_compra_items_compra ON compra_items(compra_id);

            CREATE TABLE IF NOT EXISTS price_history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                product_id INTEGER NOT NULL REFERENCES products(id),
                precio REAL NOT NULL,
                cantidad REAL NOT NULL DEFAULT 1,
                costo_promedio REAL,
                stock_antes REAL,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_price_history_product ON price_history(product_id);

            CREATE TABLE IF NOT EXISTS wifi_imports (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                origen TEXT NOT NULL,
                folio TEXT NOT NULL,
                sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
                created_at TEXT NOT NULL,
                UNIQUE(origen, folio)
            );
            CREATE INDEX IF NOT EXISTS idx_wifi_imports_sale ON wifi_imports(sale_id);

            CREATE TABLE IF NOT EXISTS wifi_puntos (
                dispositivo_id TEXT PRIMARY KEY,
                negocio_id INTEGER REFERENCES negocios(id) ON DELETE SET NULL,
                nombre TEXT NOT NULL DEFAULT '',
                nombre_equipo TEXT NOT NULL DEFAULT '',
                ip TEXT NOT NULL DEFAULT '',
                ultima_conexion TEXT NOT NULL DEFAULT '',
                veces INTEGER NOT NULL DEFAULT 0,
                bloqueado INTEGER NOT NULL DEFAULT 0,
                bloqueado_licencia INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT ''
            );

            CREATE TABLE IF NOT EXISTS wifi_imports_negocio (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                origen TEXT NOT NULL,
                folio TEXT NOT NULL,
                negocio_sale_id INTEGER NOT NULL REFERENCES negocio_sales(id) ON DELETE CASCADE,
                created_at TEXT NOT NULL,
                UNIQUE(origen, folio)
            );
            CREATE INDEX IF NOT EXISTS idx_wifi_imports_negocio_sale
                ON wifi_imports_negocio(negocio_sale_id);

            -- Borrados locales que deben propagarse a la nube. Se guardan por
            -- tabla y clave (id numérico o fecha) para no reemplazar tablas
            -- completas: así no se borran ventas de otros equipos.
            CREATE TABLE IF NOT EXISTS sync_tombstones (
                tabla TEXT NOT NULL,
                clave TEXT NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (tabla, clave)
            );
        ")?;
        // Cola de envío por WiFi en móviles (0 = pendiente de enviar).
        asegurar_columna(&conn, "sales", "subida_lan", "subida_lan INTEGER NOT NULL DEFAULT 1");
        // Bloqueo por límite de plan (bases anteriores a los planes).
        asegurar_columna(&conn, "negocios", "bloqueado", "bloqueado INTEGER NOT NULL DEFAULT 0");
        asegurar_columna(&conn, "warehouses", "bloqueado", "bloqueado INTEGER NOT NULL DEFAULT 0");
        asegurar_columna(&conn, "wifi_puntos", "bloqueado", "bloqueado INTEGER NOT NULL DEFAULT 0");
        // Bloqueo por cupo de cajas de la licencia (v37).
        asegurar_columna(
            &conn,
            "wifi_puntos",
            "bloqueado_licencia",
            "bloqueado_licencia INTEGER NOT NULL DEFAULT 0",
        );
        // Costo promedio móvil guardado en cada observación (bases antiguas).
        asegurar_columna(&conn, "price_history", "costo_promedio", "costo_promedio REAL");
        asegurar_columna(&conn, "price_history", "stock_antes", "stock_antes REAL");

        // Clientes, abonos parciales y arqueo de caja (v35).
        asegurar_tabla(
            &conn,
            "clientes",
            "CREATE TABLE clientes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL,
                telefono TEXT NOT NULL DEFAULT '',
                direccion TEXT NOT NULL DEFAULT '',
                notas TEXT NOT NULL DEFAULT '',
                limite_credito REAL NOT NULL DEFAULT 0,
                activo INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_clientes_nombre ON clientes(nombre COLLATE NOCASE);",
        );
        asegurar_tabla(
            &conn,
            "credit_payments",
            "CREATE TABLE credit_payments (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
                cliente_id INTEGER,
                dependiente TEXT NOT NULL DEFAULT '',
                monto REAL NOT NULL,
                modo_pago TEXT NOT NULL DEFAULT 'efectivo',
                monto_efectivo REAL NOT NULL DEFAULT 0,
                monto_transferencia REAL NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_credit_payments_sale ON credit_payments(sale_id);
            CREATE INDEX IF NOT EXISTS idx_credit_payments_fecha ON credit_payments(created_at);",
        );
        asegurar_tabla(
            &conn,
            "caja_sesiones",
            "CREATE TABLE caja_sesiones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                usuario TEXT NOT NULL DEFAULT '',
                fondo_inicial REAL NOT NULL DEFAULT 0,
                estado TEXT NOT NULL DEFAULT 'abierta',
                abierta_at TEXT NOT NULL,
                cerrada_at TEXT,
                efectivo_esperado REAL,
                efectivo_contado REAL,
                diferencia REAL,
                notas TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_caja_sesiones_estado ON caja_sesiones(estado);",
        );
        asegurar_tabla(
            &conn,
            "caja_movimientos",
            "CREATE TABLE caja_movimientos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                sesion_id INTEGER NOT NULL REFERENCES caja_sesiones(id) ON DELETE CASCADE,
                tipo TEXT NOT NULL,
                monto REAL NOT NULL,
                descripcion TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_caja_movimientos_sesion ON caja_movimientos(sesion_id);",
        );
        asegurar_columna(&conn, "sales", "cliente_id", "cliente_id INTEGER");
        asegurar_columna(&conn, "sales", "monto_pagado", "monto_pagado REAL NOT NULL DEFAULT 0");
        conn.execute_batch("CREATE INDEX IF NOT EXISTS idx_sales_cliente ON sales(cliente_id);")?;

        // Catálogo configurable de unidades de medida (v38). Es configuración
        // local del equipo: no se sincroniza a Supabase ni a la LAN.
        asegurar_tabla(
            &conn,
            "unidades_medida",
            "CREATE TABLE IF NOT EXISTS unidades_medida (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE COLLATE NOCASE,
                created_at TEXT NOT NULL
            )",
        );

        // Medios básicos del local (v39): insumos, muebles y herramientas con
        // su costo estimado. Local del equipo, como `business_expenses`.
        // `gasto_id` apunta al gasto creado al marcarlo comprado y evita
        // duplicarlo si se desmarca y se vuelve a marcar.
        asegurar_tabla(
            &conn,
            "medios_basicos",
            "CREATE TABLE IF NOT EXISTS medios_basicos (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                nombre TEXT NOT NULL UNIQUE COLLATE NOCASE,
                costo REAL NOT NULL DEFAULT 0,
                cantidad INTEGER NOT NULL DEFAULT 1,
                comprado INTEGER NOT NULL DEFAULT 0,
                fecha_compra TEXT,
                gasto_id INTEGER,
                created_at TEXT NOT NULL DEFAULT (datetime('now'))
            )",
        );

        // Métodos de pago cubanos, referencia/comisión y multimoneda (v36).
        for (columna, ddl) in [
            ("metodo_pago", "metodo_pago TEXT NOT NULL DEFAULT ''"),
            ("referencia_pago", "referencia_pago TEXT NOT NULL DEFAULT ''"),
            ("comision_pago", "comision_pago REAL NOT NULL DEFAULT 0"),
            ("moneda_pago", "moneda_pago TEXT NOT NULL DEFAULT ''"),
            ("tasa_cambio", "tasa_cambio REAL NOT NULL DEFAULT 0"),
            ("monto_moneda_extranjera", "monto_moneda_extranjera REAL NOT NULL DEFAULT 0"),
        ] {
            asegurar_columna(&conn, "sales", columna, ddl);
            asegurar_columna(&conn, "credit_payments", columna, ddl);
        }
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS idx_sales_metodo_pago ON sales(metodo_pago);
             CREATE INDEX IF NOT EXISTS idx_credit_payments_metodo ON credit_payments(metodo_pago);",
        )?;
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

        // Run new versioned migrations. Una migración solo se marca cuando
        // realmente se aplicó; si falla, el arranque se detiene para no seguir
        // operando con un esquema a medias (antes se marcaba con .ok()).
        for (version, sql) in migrations {
            if version > current_version {
                match conn.execute(sql, []) {
                    Ok(_) => registrar_migracion(&conn, version)?,
                    Err(e) if e.to_string().contains("duplicate column name") => {
                        // Columna ya presente de una versión anterior: la
                        // migración es idempotente y puede marcarse.
                        registrar_migracion(&conn, version)?;
                    }
                    Err(e) => return Err(e),
                }
            }
        }

        // Check if we need to run the products UNIQUE constraint migration (v24)
        if current_version < 24 {
            let has_unique: bool = conn
                .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='products' AND sql LIKE '%UNIQUE%'")
                .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))
                .map(|count| count > 0)?;
            if has_unique {
                // La tabla se recrea con claves foráneas desactivadas. El
                // cambio de PRAGMA debe hacerse FUERA de la transacción.
                conn.execute_batch("PRAGMA foreign_keys=OFF")?;
                let tx = match conn.unchecked_transaction() {
                    Ok(tx) => tx,
                    Err(e) => {
                        conn.execute_batch("PRAGMA foreign_keys=ON").ok();
                        return Err(e);
                    }
                };
                let result = tx
                    .execute_batch(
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
                        ALTER TABLE products_new RENAME TO products;",
                    )
                    .and_then(|_| registrar_migracion(&tx, 24));
                match result {
                    Ok(()) => tx.commit()?,
                    Err(e) => {
                        drop(tx);
                        conn.execute_batch("PRAGMA foreign_keys=ON").ok();
                        return Err(e);
                    }
                }
                conn.execute_batch("PRAGMA foreign_keys=ON")?;
            } else {
                registrar_migracion(&conn, 24)?;
            }
        }

        // Deduplicate warehouse_inventory and enforce UNIQUE(warehouse_id, product_id) - v25
        if current_version < 25 {
            migrar_en_transaccion(&conn, |c| {
                let has_index: i64 = c
                    .prepare("SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_warehouse_inventory_uniq'")
                    .and_then(|mut stmt| stmt.query_row([], |row| row.get::<_, i64>(0)))?;
                if has_index == 0 {
                    c.execute_batch(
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
                             ON warehouse_inventory (warehouse_id, product_id);",
                    )?;
                }
                registrar_migracion(c, 25)
            })?;
        }

        // Indexes for business_expenses - v26
        if current_version < 26 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_business_expenses_fecha ON business_expenses(fecha);
                     CREATE INDEX IF NOT EXISTS idx_business_expenses_tipo ON business_expenses(tipo);
                     CREATE INDEX IF NOT EXISTS idx_business_expenses_categoria ON business_expenses(categoria);",
                )?;
                registrar_migracion(c, 26)
            })?;
        }

        // Indexes for movements (hot query paths) - v27
        if current_version < 27 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_movements_product_id ON movements(product_id);
                     CREATE INDEX IF NOT EXISTS idx_movements_referencia_id ON movements(referencia_id);
                     CREATE INDEX IF NOT EXISTS idx_movements_tipo ON movements(tipo);",
                )?;
                registrar_migracion(c, 27)
            })?;
        }

        // Indexes for sales (hot query paths) - v28
        if current_version < 28 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_sales_created_at ON sales(created_at);
                     CREATE INDEX IF NOT EXISTS idx_sales_estado ON sales(estado);",
                )?;
                registrar_migracion(c, 28)
            })?;
        }

        // Indexes for negocio_sales (hot query paths) - v29
        if current_version < 29 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_negocio_sales_negocio_id ON negocio_sales(negocio_id);
                     CREATE INDEX IF NOT EXISTS idx_negocio_sales_created_at ON negocio_sales(created_at);",
                )?;
                registrar_migracion(c, 29)
            })?;
        }

        // Control de acceso por roles y usuarios - v30
        // Crea los roles base (gerente con acceso total, dependiente limitado),
        // sus permisos iniciales y el usuario "Gerente". Si existía la
        // contraseña global legacy (app_config.password_hash), se migra como
        // PIN inicial del usuario Gerente para no perder la protección.
        if current_version < 30 {
            migrar_en_transaccion(&conn, |c| {
                if !tiene_columna(c, "usuarios", "role_id") || !tabla_existe(c, "roles") {
                    // Esquema ya migrado por otra instalación/versión.
                    return registrar_migracion(c, 30);
                }
                let now = ahora();
                let num_roles: i64 = c
                    .query_row("SELECT COUNT(*) FROM roles", [], |row| row.get(0))?;
                if num_roles == 0 {
                    // Catálogo vigente de secciones: una sola fuente de verdad
                    // (al agregar una sección nueva el Gerente inicial la recibe).
                    let todas = crate::commands::access::TODAS_LAS_SECCIONES;
                    let dependiente: [&str; 3] = ["ventas", "ventas-credito", "mi-caja"];
                    let gerente_id: i64 = c.query_row(
                        "INSERT INTO roles (nombre, descripcion, es_sistema, created_at, updated_at)
                         VALUES ('Gerente', 'Acceso total al sistema. No se puede eliminar ni restringir.', 1, ?1, ?1)
                         RETURNING id",
                        rusqlite::params![now],
                        |row| row.get(0),
                    )?;
                    let dependiente_id: i64 = c.query_row(
                        "INSERT INTO roles (nombre, descripcion, es_sistema, created_at, updated_at)
                         VALUES ('Dependiente', 'Acceso básico a ventas. Configurable por el gerente.', 0, ?1, ?1)
                         RETURNING id",
                        rusqlite::params![now],
                        |row| row.get(0),
                    )?;
                    for s in todas {
                        c.execute(
                            "INSERT OR IGNORE INTO role_permisos (role_id, seccion) VALUES (?1, ?2)",
                            rusqlite::params![gerente_id, s],
                        )?;
                    }
                    for s in dependiente {
                        c.execute(
                            "INSERT OR IGNORE INTO role_permisos (role_id, seccion) VALUES (?1, ?2)",
                            rusqlite::params![dependiente_id, s],
                        )?;
                    }
                    let legacy_hash: Option<String> = c
                        .query_row(
                            "SELECT value FROM app_config WHERE key='password_hash'",
                            [],
                            |row| row.get(0),
                        )
                        .optional()?;
                    c.execute(
                        "INSERT OR IGNORE INTO usuarios (nombre, pin_hash, role_id, activo, created_at, updated_at)
                         VALUES ('Gerente', ?1, ?2, 1, ?3, ?3)",
                        rusqlite::params![legacy_hash, gerente_id, now],
                    )?;
                }
                registrar_migracion(c, 30)
            })?;
        }

        // Empleados, distribuidores e historial de compras - v31:
        // - columna business_expenses.empleado_id para vincular salarios generados
        // - normaliza el permiso legacy "mermas" a "merma" (clave del frontend)
        if current_version < 31 {
            migrar_en_transaccion(&conn, |c| {
                if !tiene_columna(c, "business_expenses", "empleado_id") {
                    c.execute(
                        "ALTER TABLE business_expenses ADD COLUMN empleado_id INTEGER REFERENCES empleados(id)",
                        [],
                    )?;
                }
                if tabla_existe(c, "role_permisos") {
                    c.execute(
                        "UPDATE role_permisos SET seccion='merma' WHERE seccion='mermas'",
                        [],
                    )?;
                }
                registrar_migracion(c, 31)
            })?;
        }

        // Mi Caja (resumen de caja del dependiente) - v32: se otorga a los
        // roles no-sistema existentes para que aparezca sin reconfigurar.
        // El gerente puede revocarla por rol desde Control de Acceso.
        if current_version < 32 {
            migrar_en_transaccion(&conn, |c| {
                if tabla_existe(c, "role_permisos") {
                    c.execute(
                        "INSERT OR IGNORE INTO role_permisos (role_id, seccion)
                         SELECT id, 'mi-caja' FROM roles WHERE es_sistema=0",
                        [],
                    )?;
                }
                registrar_migracion(c, 32)
            })?;
        }

        // Permisos por usuario (fin de los roles) - v33:
        // 1. crea usuario_permisos y usuarios.es_gerente
        // 2. marca gerentes a quienes tenían rol de sistema
        // 3. materializa los permisos de cada rol en cada usuario
        //    (nadie pierde accesos)
        // 4. elimina role_permisos, la columna usuarios.role_id y roles
        if current_version < 33 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE TABLE IF NOT EXISTS usuario_permisos (
                        id INTEGER PRIMARY KEY AUTOINCREMENT,
                        usuario_id INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
                        seccion TEXT NOT NULL,
                        UNIQUE(usuario_id, seccion)
                    );
                    CREATE INDEX IF NOT EXISTS idx_usuario_permisos_usuario ON usuario_permisos(usuario_id);",
                )?;
                if !tiene_columna(c, "usuarios", "es_gerente") {
                    c.execute(
                        "ALTER TABLE usuarios ADD COLUMN es_gerente INTEGER NOT NULL DEFAULT 0",
                        [],
                    )?;
                }
                if tiene_columna(c, "usuarios", "role_id") && tabla_existe(c, "roles") {
                    c.execute(
                        "UPDATE usuarios SET es_gerente=1 WHERE role_id IN (SELECT id FROM roles WHERE es_sistema=1)",
                        [],
                    )?;
                    if tabla_existe(c, "role_permisos") {
                        c.execute(
                            "INSERT OR IGNORE INTO usuario_permisos (usuario_id, seccion)
                             SELECT u.id, p.seccion FROM usuarios u
                             JOIN role_permisos p ON p.role_id = u.role_id",
                            [],
                        )?;
                    }
                }
                c.execute("DROP TABLE IF EXISTS role_permisos", [])?;
                c.execute("DROP INDEX IF EXISTS idx_usuarios_role", [])?;
                if tiene_columna(c, "usuarios", "role_id") {
                    c.execute("ALTER TABLE usuarios DROP COLUMN role_id", [])?;
                }
                c.execute("DROP TABLE IF EXISTS roles", [])?;
                registrar_migracion(c, 33)
            })?;
        }

        // Wifi imports debe borrarse en cascada con su venta - v34.
        // Sin esto, limpiar el historial falla y deja ventas sin detalle.
        if current_version < 34 {
            let definicion: Option<String> = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type='table' AND name='wifi_imports'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            match definicion {
                None => {
                    conn.execute_batch(
                        "CREATE TABLE wifi_imports (
                            id INTEGER PRIMARY KEY AUTOINCREMENT,
                            origen TEXT NOT NULL,
                            folio TEXT NOT NULL,
                            sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
                            created_at TEXT NOT NULL,
                            UNIQUE(origen, folio)
                        );
                        CREATE INDEX IF NOT EXISTS idx_wifi_imports_sale ON wifi_imports(sale_id);",
                    )?;
                    registrar_migracion(&conn, 34)?;
                }
                Some(sql) if sql.to_uppercase().contains("ON DELETE CASCADE") => {
                    conn.execute(
                        "CREATE INDEX IF NOT EXISTS idx_wifi_imports_sale ON wifi_imports(sale_id)",
                        [],
                    )?;
                    registrar_migracion(&conn, 34)?;
                }
                Some(_) => {
                    // SQLite no permite cambiar una FK con ALTER TABLE: se
                    // recrea la tabla conservando todos los datos.
                    conn.execute_batch("PRAGMA foreign_keys=OFF")?;
                    let tx = match conn.unchecked_transaction() {
                        Ok(tx) => tx,
                        Err(e) => {
                            conn.execute_batch("PRAGMA foreign_keys=ON").ok();
                            return Err(e);
                        }
                    };
                    let result = tx
                        .execute_batch(
                            "CREATE TABLE wifi_imports_new (
                                id INTEGER PRIMARY KEY AUTOINCREMENT,
                                origen TEXT NOT NULL,
                                folio TEXT NOT NULL,
                                sale_id INTEGER NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
                                created_at TEXT NOT NULL,
                                UNIQUE(origen, folio)
                            );
                            INSERT INTO wifi_imports_new (id, origen, folio, sale_id, created_at)
                                SELECT id, origen, folio, sale_id, created_at FROM wifi_imports;
                            DROP TABLE wifi_imports;
                            ALTER TABLE wifi_imports_new RENAME TO wifi_imports;
                            CREATE INDEX IF NOT EXISTS idx_wifi_imports_sale ON wifi_imports(sale_id);",
                        )
                        .and_then(|_| registrar_migracion(&tx, 34));
                    match result {
                        Ok(()) => tx.commit()?,
                        Err(e) => {
                            drop(tx);
                            conn.execute_batch("PRAGMA foreign_keys=ON").ok();
                            return Err(e);
                        }
                    }
                    conn.execute_batch("PRAGMA foreign_keys=ON")?;
                }
            }
        }

        // Clientes, abonos parciales y caja (v35).
        // Las tablas/columnas ya se aseguran en `initialize`; aquí solo se
        // crean índices y se marca la versión del esquema.
        if current_version < 35 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_credit_payments_sale ON credit_payments(sale_id);
                     CREATE INDEX IF NOT EXISTS idx_credit_payments_fecha ON credit_payments(created_at);
                     CREATE INDEX IF NOT EXISTS idx_caja_movimientos_sesion ON caja_movimientos(sesion_id);
                     CREATE INDEX IF NOT EXISTS idx_sales_cliente ON sales(cliente_id);",
                )?;
                registrar_migracion(c, 35)
            })?;
        }

        // Métodos de pago cubanos, referencia/comisión y multimoneda (v36).
        // Las columnas ya se aseguran en `initialize`; aquí solo se crean
        // índices y se marca la versión del esquema.
        if current_version < 36 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_sales_metodo_pago ON sales(metodo_pago);
                     CREATE INDEX IF NOT EXISTS idx_credit_payments_metodo ON credit_payments(metodo_pago);",
                )?;
                registrar_migracion(c, 36)
            })?;
        }

        // Cupo de cajas por licencia (v37). La columna `bloqueado_licencia`
        // ya se asegura en `initialize` con DEFAULT 0 (no se tocan datos);
        // aquí solo se crea su índice y se marca la versión.
        if current_version < 37 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_wifi_puntos_bloqueado_licencia
                        ON wifi_puntos(bloqueado_licencia);",
                )?;
                registrar_migracion(c, 37)
            })?;
        }

        // Catálogo de unidades de medida (v38). La tabla se asegura en
        // `initialize`; aquí se deduplica por si la tabla viniera de una
        // versión intermedia sin UNIQUE, se crea el índice único y se
        // siembran valores iniciales UNA sola vez: la migración no se repite
        // en cada arranque, así que una unidad borrada no "resucita".
        if current_version < 38 {
            migrar_en_transaccion(&conn, |c| {
                // Crear el índice único fallaría con duplicados
                // case-insensitive ('KG' y 'kg') y, al correr dentro de la
                // transacción, impediría arrancar la app. Se conserva la fila
                // más antigua (MIN(id)) de cada nombre NOCASE.
                c.execute(
                    "DELETE FROM unidades_medida
                     WHERE id NOT IN (
                         SELECT MIN(id) FROM unidades_medida GROUP BY nombre COLLATE NOCASE
                     )",
                    [],
                )?;
                c.execute_batch(
                    "CREATE UNIQUE INDEX IF NOT EXISTS idx_unidades_medida_nombre
                        ON unidades_medida(nombre COLLATE NOCASE);",
                )?;
                let now = ahora();
                for unidad in ["Unidades", "KG", "Libras", "G", "Litros"] {
                    c.execute(
                        "INSERT OR IGNORE INTO unidades_medida (nombre, created_at) VALUES (?1, ?2)",
                        rusqlite::params![unidad, now],
                    )?;
                }
                // Unidades ya usadas en el catálogo de productos y en tienda.
                c.execute(
                    "INSERT OR IGNORE INTO unidades_medida (nombre, created_at)
                     SELECT DISTINCT TRIM(unidad_medida), ?1 FROM products
                     WHERE TRIM(COALESCE(unidad_medida, '')) != ''",
                    rusqlite::params![now],
                )?;
                c.execute(
                    "INSERT OR IGNORE INTO unidades_medida (nombre, created_at)
                     SELECT DISTINCT TRIM(unidad_medida), ?1 FROM store_inventory
                     WHERE TRIM(COALESCE(unidad_medida, '')) != ''",
                    rusqlite::params![now],
                )?;
                registrar_migracion(c, 38)
            })?;
        }

        // Medios básicos del local (v39). La tabla se asegura en
        // `initialize`; aquí solo se crea el índice de los pendientes y se
        // marca la versión.
        if current_version < 39 {
            migrar_en_transaccion(&conn, |c| {
                c.execute_batch(
                    "CREATE INDEX IF NOT EXISTS idx_medios_basicos_comprado
                        ON medios_basicos(comprado);",
                )?;
                registrar_migracion(c, 39)
            })?;
        }

        // Migraciones propias del módulo opcional «Vuelve y gana» (control
        // `vyg_migraciones`, sin tocar `schema_migrations`). Idempotentes.
        crate::vuelve_y_gana::migrar(&conn)?;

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
    fn esquema_v38_tiene_metodos_pago_moneda_y_bloqueo_licencia() {
        let dir = temp_dir("v37");
        let db = Database::new(dir.clone()).unwrap();
        let conn = db.conn.lock().unwrap();
        for tabla in ["sales", "credit_payments"] {
            let mut stmt = conn.prepare(&format!("PRAGMA table_info({tabla})")).unwrap();
            let cols: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect();
            for col in [
                "metodo_pago",
                "referencia_pago",
                "comision_pago",
                "moneda_pago",
                "tasa_cambio",
                "monto_moneda_extranjera",
            ] {
                assert!(cols.contains(&col.to_string()), "falta {tabla}.{col}");
            }
        }
        // v37: wifi_puntos distingue bloqueo por plan/negocio (`bloqueado`)
        // del bloqueo por cupo de la licencia (`bloqueado_licencia`).
        let mut stmt = conn.prepare("PRAGMA table_info(wifi_puntos)").unwrap();
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        for col in ["bloqueado", "bloqueado_licencia"] {
            assert!(cols.contains(&col.to_string()), "falta wifi_puntos.{col}");
        }
        let version: i64 = conn
            .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 39);
        drop(stmt);
        drop(conn);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn segundo_arranque_sobre_base_migrada_no_falla() {
        // Regresión: tras aplicar v33 (sin columna usuarios.role_id),
        // reabrir la base (initialize sobre esquema migrado) debe funcionar.
        let dir = temp_dir("reopen");
        {
            let _db = Database::new(dir.clone()).unwrap();
        }
        {
            let db2 = Database::new(dir.clone()).unwrap();
            let conn = db2.conn.lock().unwrap();
            let version: i64 = conn
                .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
                .unwrap();
            assert!(version >= 33);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn reapertura_reinstala_v38_conservando_puntos_wifi() {
        // Simula una base que ya tenía datos y a la que le faltan los
        // registros de v37/v38 en schema_migrations: al reabrir se
        // reaplican las migraciones pendientes sin perder filas ni valores.
        let dir = temp_dir("reapertura_v38");
        {
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, created_at)
                 VALUES ('p-1', 'Caja 1', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_puntos (dispositivo_id, nombre, bloqueado_licencia, created_at)
                 VALUES ('p-2', 'Caja 2', 1, '2026-01-02 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute("DELETE FROM schema_migrations WHERE version >= 37", [])
                .unwrap();
        }
        {
            let db2 = Database::new(dir.clone()).unwrap();
            let conn = db2.conn.lock().unwrap();
            let version: i64 = conn
                .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
                .unwrap();
            assert_eq!(version, 39, "v37/v38/v39 deben volver a registrarse");
            let columnas: Vec<String> = {
                let mut stmt = conn.prepare("PRAGMA table_info(wifi_puntos)").unwrap();
                stmt.query_map([], |r| r.get::<_, String>(1))
                    .unwrap()
                    .filter_map(|r| r.ok())
                    .collect()
            };
            assert!(columnas.contains(&"bloqueado_licencia".to_string()));
            let filas: Vec<(String, i64)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT dispositivo_id, bloqueado_licencia FROM wifi_puntos
                         ORDER BY dispositivo_id",
                    )
                    .unwrap();
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .unwrap()
                    .filter_map(|r| r.ok())
                    .collect()
            };
            assert_eq!(
                filas,
                vec![("p-1".to_string(), 0), ("p-2".to_string(), 1)],
                "las filas y sus valores deben quedar intactos"
            );
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn migracion_v38_siembra_unidades_una_sola_vez() {
        let dir = temp_dir("unidades_v38");
        {
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            // Simula una unidad borrada por el usuario.
            conn.execute("DELETE FROM unidades_medida WHERE nombre = 'Libras'", [])
                .unwrap();
        }
        {
            // Reabrir en el estado normal no vuelve a sembrar.
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            let libras: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM unidades_medida WHERE nombre = 'Libras'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(libras, 0, "la siembra no debe repetirse en cada arranque");

            // Base anterior al catálogo: producto con una unidad no listada y
            // sin la marca de v38, como si la migración aún no hubiera corrido.
            conn.execute(
                "INSERT INTO products (nombre, precio_unitario, unidad_medida, activo, created_at, updated_at)
                 VALUES ('Harina', 5, 'Bolsas', 1, '2026-01-01 10:00:00', '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute("DELETE FROM schema_migrations WHERE version >= 38", [])
                .unwrap();
        }
        {
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            let bolsas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM unidades_medida WHERE nombre = 'Bolsas'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(bolsas, 1, "las unidades ya usadas deben sembrarse");
            // v38 se reaplicó (la siembra de arriba lo demuestra) y v39 sigue
            // registrada: el máximo es 39.
            let version: i64 = conn
                .query_row("SELECT COALESCE(MAX(version), 0) FROM schema_migrations", [], |r| r.get(0))
                .unwrap();
            assert_eq!(version, 39);
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn migracion_v38_deduplica_antes_del_indice_unico() {
        // Una base "intermedia" pudo crear unidades_medida sin UNIQUE y tener
        // 'KG' y 'kg'. El CREATE UNIQUE INDEX fallaría y la app no arrancaría.
        let dir = temp_dir("unidades_dup");
        {
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            conn.execute("DROP TABLE unidades_medida", []).unwrap();
            conn.execute(
                "CREATE TABLE unidades_medida (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    nombre TEXT NOT NULL,
                    created_at TEXT NOT NULL
                )",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO unidades_medida (nombre, created_at) VALUES
                    ('KG', '2026-01-01 10:00:00'),
                    ('kg', '2026-01-02 10:00:00'),
                    ('Libras', '2026-01-03 10:00:00')",
                [],
            )
            .unwrap();
            conn.execute("DELETE FROM schema_migrations WHERE version >= 38", [])
                .unwrap();
        }
        {
            let db = Database::new(dir.clone()).unwrap();
            let conn = db.conn.lock().unwrap();
            let duplicados: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM (
                        SELECT nombre FROM unidades_medida
                        GROUP BY nombre COLLATE NOCASE HAVING COUNT(*) > 1
                     )",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(duplicados, 0, "no deben quedar duplicados NOCASE");
            // Se conserva la fila más antigua (MIN(id)).
            let (id, created_at): (i64, String) = conn
                .query_row(
                    "SELECT id, created_at FROM unidades_medida WHERE nombre = 'KG' COLLATE NOCASE",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(id, 1);
            assert_eq!(created_at, "2026-01-01 10:00:00");
            // El índice único existe de verdad: 'kg' choca con 'KG' (NOCASE).
            let err = conn
                .execute(
                    "INSERT INTO unidades_medida (nombre, created_at) VALUES ('kg', '2026-01-04 10:00:00')",
                    [],
                )
                .unwrap_err();
            assert!(
                err.to_string().contains("UNIQUE"),
                "se esperaba error UNIQUE, llegó: {err}"
            );
        }
        fs::remove_dir_all(&dir).ok();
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
        fs::write(dir.join("ventaboxinventary.db"), b"vieja").unwrap();
        fs::write(dir.join("ventaboxinventory.db"), b"nueva").unwrap();

        let nuevo = dir.join("ventaboxinventory.db");
        Database::migrar_db_legacy(&dir, &nuevo);

        assert_eq!(fs::read(&nuevo).unwrap(), b"nueva");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn migra_licencia_legacy_aunque_ya_exista_la_db_nueva() {
        // Este es el hueco anterior: la build nueva ya había creado su BD,
        // `migrar_db_legacy` retornaba y la licencia nunca se copiaba.
        let raiz = temp_dir("lic_solo");
        let antiguo = raiz.join("com.jrr.ventaboxinventary");
        fs::create_dir_all(&antiguo).unwrap();
        fs::write(antiguo.join("licencia.lic"), b"licencia antigua").unwrap();
        fs::write(antiguo.join(".license_state"), b"estado").unwrap();
        fs::write(antiguo.join(".demo_usada"), b"demo").unwrap();

        let nuevo_dir = raiz.join("com.jrr.ventaboxinventory");
        fs::create_dir_all(&nuevo_dir).unwrap();
        fs::write(nuevo_dir.join("ventaboxinventory.db"), b"db nueva").unwrap();
        fs::write(nuevo_dir.join(".license_state"), b"estado nuevo").unwrap();

        Database::migrar_licencia_legacy(&nuevo_dir);

        assert_eq!(fs::read(nuevo_dir.join("licencia.lic")).unwrap(), b"licencia antigua");
        assert_eq!(fs::read(nuevo_dir.join(".demo_usada")).unwrap(), b"demo");
        // Lo ya presente en el directorio nuevo nunca se sobrescribe.
        assert_eq!(fs::read(nuevo_dir.join(".license_state")).unwrap(), b"estado nuevo");
        fs::remove_dir_all(&raiz).ok();
    }
}
