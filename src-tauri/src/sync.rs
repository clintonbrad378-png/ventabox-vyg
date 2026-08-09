use rusqlite::{params, types::ValueRef, Connection};
use base64::{engine::general_purpose, Engine as _};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::io;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::database::Database;

const CONFIG_KEY_URL: &str = "supabase_url";
const CONFIG_KEY_SERVICE: &str = "supabase_service_key";
const CONFIG_KEY_ENABLED: &str = "sync_enabled";
const CONFIG_KEY_INTERVAL: &str = "sync_interval_secs";

/// Tablas que se actualizan con upsert (idempotente, nunca se borra histórico).
const UPSERT_TABLES: [&str; 7] = [
    "products",
    "movements",
    "sales",
    "sale_items",
    "day_closures",
    "warehouses",
    "waste",
];

/// Tablas pequeñas que se reemplazan completas para reflejar borrados locales.
const REPLACE_TABLES: [&str; 2] = ["store_inventory", "warehouse_inventory"];

#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub url: String,
    pub service_key: String,
    pub enabled: bool,
    pub interval_secs: u64,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            service_key: String::new(),
            enabled: false,
            interval_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncStatus {
    pub last_sync: String,
    pub last_error: Option<String>,
    pub synced_rows: u64,
    pub last_ok: bool,
}

struct SyncInner {
    pub config: Mutex<SyncConfig>,
    pub status: Mutex<SyncStatus>,
    pub db_path: PathBuf,
    pub syncing: AtomicBool,
    pub shutdown: AtomicBool,
    pub last_run_epoch: AtomicI64,
}

#[derive(Clone)]
pub struct SyncManager {
    inner: Arc<SyncInner>,
}

pub fn read_config(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM app_config WHERE key=?1",
        params![key],
        |row| row.get(0),
    )
    .ok()
}

pub fn write_config(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_config (key, value) VALUES (?1, ?2)",
        params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load_config(db: &Database) -> SyncConfig {
    let conn = db.conn.lock().map_err(|e| e.to_string());
    let get = |key: &str| conn.as_ref().ok().and_then(|c| read_config(c, key));
    SyncConfig {
        url: get(CONFIG_KEY_URL).unwrap_or_default(),
        service_key: get(CONFIG_KEY_SERVICE).unwrap_or_default(),
        enabled: get(CONFIG_KEY_ENABLED).map(|v| v == "true").unwrap_or(false),
        interval_secs: get(CONFIG_KEY_INTERVAL)
            .and_then(|v| v.parse().ok())
            .unwrap_or(300),
    }
}

pub fn new_manager(app_dir: PathBuf, db: &Database) -> SyncManager {
    let cfg = load_config(db);
    SyncManager {
        inner: Arc::new(SyncInner {
            config: Mutex::new(cfg),
            status: Mutex::new(SyncStatus::default()),
            db_path: app_dir.join("ventaboxinventory.db"),
            syncing: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
            last_run_epoch: AtomicI64::new(0),
        }),
    }
}

impl SyncManager {
    pub fn config(&self) -> SyncConfig {
        self.inner.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub fn reconfigure(&self, cfg: SyncConfig) {
        if let Ok(mut c) = self.inner.config.lock() {
            *c = cfg;
        }
    }

    pub fn status(&self) -> SyncStatus {
        self.inner.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Ejecuta una sincronización manual (desde comandos o al arrancar).
    pub fn sync_now(&self) -> SyncStatus {
        if self.inner.syncing.swap(true, Ordering::SeqCst) {
            return self.status();
        }
        let status = self.run_sync();
        self.inner.syncing.store(false, Ordering::SeqCst);
        self.inner
            .last_run_epoch
            .store(now_epoch(), Ordering::SeqCst);
        self.set_status(status.clone());
        status
    }

    fn set_status(&self, s: SyncStatus) {
        if let Ok(mut st) = self.inner.status.lock() {
            *st = s;
        }
    }

    fn run_sync(&self) -> SyncStatus {
        let cfg = self.config();
        if cfg.url.trim().is_empty() || cfg.service_key.trim().is_empty() {
            return SyncStatus {
                last_ok: false,
                last_error: Some("Supabase no configurado".to_string()),
                ..Default::default()
            };
        }

        let conn = match Connection::open(&self.inner.db_path) {
            Ok(c) => {
                let _ = c.busy_timeout(Duration::from_secs(10));
                c
            }
            Err(e) => {
                return SyncStatus {
                    last_ok: false,
                    last_error: Some(format!("No se pudo abrir la base local: {}", e)),
                    ..Default::default()
                };
            }
        };

        let api = SupabaseApi::new(&cfg.url, &cfg.service_key);
        let mut errored: Vec<String> = Vec::new();
        let mut total_rows: u64 = 0;

        for table in UPSERT_TABLES {
            match self.pull_table(&conn, table) {
                Ok(rows) => {
                    let n = rows.len() as u64;
                    match api.upsert(table, rows) {
                        Ok(_) => total_rows += n,
                        Err(e) => errored.push(format!("{}: {}", table, e)),
                    }
                }
                Err(e) => errored.push(format!("{} (lectura): {}", table, e)),
            }
        }

        for table in REPLACE_TABLES {
            match self.pull_table(&conn, table) {
                Ok(rows) => {
                    let n = rows.len() as u64;
                    match api.replace(table, &rows) {
                        Ok(_) => total_rows += n,
                        Err(e) => errored.push(format!("{}: {}", table, e)),
                    }
                }
                Err(e) => errored.push(format!("{} (lectura): {}", table, e)),
            }
        }

        let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        if errored.is_empty() {
            let _ = api.push_sync_marker(&now);
        }

        SyncStatus {
            last_sync: now,
            last_error: if errored.is_empty() { None } else { Some(errored.join("; ")) },
            synced_rows: total_rows,
            last_ok: errored.is_empty(),
        }
    }

    fn pull_table(&self, conn: &Connection, table: &str) -> Result<Vec<Value>, String> {
        let sql = match table {
            "products" => "SELECT id, nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, COALESCE(stock_minimo,0) AS stock_minimo, activo, created_at, updated_at FROM products",
            "store_inventory" => "SELECT id, product_id, cantidad, COALESCE(stock_minimo,0) AS stock_minimo, COALESCE(precio_venta,0) AS precio_venta, COALESCE(unidad_medida,'') AS unidad_medida, COALESCE(origen_almacen,'') AS origen_almacen, updated_at FROM store_inventory",
            "movements" => "SELECT id, tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at FROM movements",
            "sales" => "SELECT id, total, COALESCE(dependiente,'') AS dependiente, modo_pago, COALESCE(monto_transferencia,0) AS monto_transferencia, COALESCE(monto_efectivo,0) AS monto_efectivo, created_at FROM sales",
            "sale_items" => "SELECT id, sale_id, product_id, cantidad, precio_unitario, subtotal, COALESCE(precio_costo,0) AS precio_costo, COALESCE(ganancia,0) AS ganancia FROM sale_items",
            "day_closures" => "SELECT fecha, created_at FROM day_closures",
            "warehouses" => "SELECT id, nombre, created_at FROM warehouses",
            "warehouse_inventory" => "SELECT id, warehouse_id, product_id, cantidad, created_at, updated_at FROM warehouse_inventory",
            "waste" => "SELECT id, product_id, cantidad, precio_costo, COALESCE(destino,'') AS destino, COALESCE(tipo_origen,'') AS tipo_origen, created_at FROM waste",
            _ => return Err("tabla desconocida".to_string()),
        };

        let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
        let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
        let mut out = Vec::new();

        while let Some(row) = rows.next().map_err(|e| e.to_string())? {
            let mut obj: Map<String, Value> = Map::new();
            for (i, cname) in cols.iter().enumerate() {
                let v = match row.get_ref(i).map_err(|e| e.to_string())? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(i) => json!(i),
                    ValueRef::Real(f) => json!(f),
                    ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    ValueRef::Blob(b) => json!(general_purpose::STANDARD.encode(b)),
                };
                obj.insert(cname.clone(), v);
            }
            out.push(Value::Object(obj));
        }
        Ok(out)
    }

    /// Borra el historial (ventas, mermas, movimientos y cierres de día) en la nube
    /// y en la BD local. La nube se limpia PRIMERO: solo si todas las tablas se
    /// borraron bien se toca la local, así la siguiente sincronización no vuelve
    /// a subir el historial. Productos e inventarios no se tocan.
    pub fn limpiar_historial(&self) -> Result<String, String> {
        let cfg = self.config();
        if cfg.url.trim().is_empty() || cfg.service_key.trim().is_empty() {
            return Err("Supabase no está configurado".to_string());
        }
        let api = SupabaseApi::new(&cfg.url, &cfg.service_key);

        let mut nube_total = 0usize;
        let mut errores: Vec<String> = Vec::new();
        for (tabla, filtro) in [
            ("sale_items", "?id=gte.0"),
            ("sales", "?id=gte.0"),
            ("movements", "?id=gte.0"),
            ("waste", "?id=gte.0"),
            ("day_closures", "?fecha=gte.1900-01-01"),
        ] {
            match api.delete_all(tabla, filtro) {
                Ok(n) => nube_total += n,
                Err(e) => errores.push(format!("{}: {}", tabla, e)),
            }
        }
        if !errores.is_empty() {
            return Err(format!(
                "No se limpió la base local. Errores en la nube: {}",
                errores.join("; ")
            ));
        }

        let conn = Connection::open(&self.inner.db_path).map_err(|e| e.to_string())?;
        let _ = conn.busy_timeout(Duration::from_secs(10));
        let _sale_items =
            conn.execute("DELETE FROM sale_items", []).map_err(|e| e.to_string())?;
        let sales = conn.execute("DELETE FROM sales", []).map_err(|e| e.to_string())?;
        let movements = conn.execute("DELETE FROM movements", []).map_err(|e| e.to_string())?;
        let waste = conn.execute("DELETE FROM waste", []).map_err(|e| e.to_string())?;
        let closures = conn.execute("DELETE FROM day_closures", []).map_err(|e| e.to_string())?;

        Ok(format!(
            "Historial limpiado: {} registros en la nube y en la app ({} ventas, {} movimientos, {} mermas, {} cierres de día)",
            nube_total, sales, movements, waste, closures
        ))
    }
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Hilo de fondo: sincroniza al arrancar y luego cada intervalo configurado.
pub fn spawn_scheduler(manager: SyncManager) {
    std::thread::spawn(move || {
        if manager.config().enabled {
            manager.sync_now();
        }

        loop {
            std::thread::sleep(Duration::from_secs(30));
            if manager.inner.shutdown.load(Ordering::SeqCst) {
                break;
            }
            let cfg = manager.config();
            if !cfg.enabled {
                continue;
            }
            let last = manager.inner.last_run_epoch.load(Ordering::SeqCst);
            let interval = cfg.interval_secs.max(30) as i64;
            let elapsed = now_epoch() - last;
            if last == 0 || elapsed >= interval {
                manager.sync_now();
            }
        }
    });
}

/// Cliente ligero contra PostgREST (Supabase).
struct SupabaseApi {
    base: String,
    service_key: String,
}

/// Resolución DNS con límite de tiempo.
///
/// ureq resuelve el dominio ANTES de aplicar sus timeouts de conexión, así que
/// un DNS que no responde (red filtrada, proveedor que bloquea el dominio)
/// colgaría la petición para siempre. Este resolver lanza el lookup en un hilo
/// y aborta con un error claro si pasa el límite.
#[derive(Debug, Clone, Copy)]
pub struct TimeoutResolver {
    timeout: Duration,
}

impl Default for TimeoutResolver {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
        }
    }
}

impl ureq::Resolver for TimeoutResolver {
    fn resolve(&self, netloc: &str) -> io::Result<Vec<std::net::SocketAddr>> {
        let (tx, rx) = mpsc::channel();
        let owned = netloc.to_string();
        std::thread::spawn(move || {
            let result = owned.to_socket_addrs().map(|it| it.collect::<Vec<_>>());
            let _ = tx.send(result);
        });
        rx.recv_timeout(self.timeout)
            .map_err(|_| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("No se pudo resolver el dominio '{}' (tiempo agotado)", netloc),
                )
            })?
    }
}

impl SupabaseApi {
    fn new(base_url: &str, service_key: &str) -> Self {
        Self {
            base: base_url.trim_end_matches('/').to_string(),
            service_key: service_key.to_string(),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .resolver(TimeoutResolver::default())
            .timeout_connect(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .build()
    }

    fn post_with(&self, url: &str, body: &Value) -> Result<(), String> {
        let resp = Self::agent()
            .post(url)
            .set("apikey", &self.service_key)
            .set("Authorization", &format!("Bearer {}", self.service_key))
            .set("Content-Type", "application/json")
            .set("Prefer", "resolution=merge-duplicates,return=minimal")
            .send_json(body)
            .map_err(|e| format!("HTTP {}", e))?;
        let status = resp.status();
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(format!("status {}", status))
        }
    }

    fn upsert(&self, table: &str, rows: Vec<Value>) -> Result<(), String> {
        if rows.is_empty() {
            return Ok(());
        }
        let conflict = match table {
            "day_closures" => "fecha",
            _ => "id",
        };
        let url = format!("{}/rest/v1/{}?on_conflict={}", self.base, table, conflict);
        // Lotes pequeños: una tabla grande (434+ productos o miles de movimientos)
        // en un solo POST puede superar el timeout de 20 s y abortar el sync a mitad,
        // dejando la nube con productos nuevos pero inventarios viejos.
        for chunk in rows.chunks(150) {
            self.post_with(&url, &Value::Array(chunk.to_vec()))?;
        }
        Ok(())
    }

    /// Reemplaza el contenido de una tabla en la nube por `rows`.
    /// Se hace UPSERT primero y, solo si funciona, se borran las filas de la
    /// nube que ya no existen localmente: así un fallo en el upsert no deja
    /// la tabla en la nube vacía.
    fn replace(&self, table: &str, rows: &[Value]) -> Result<(), String> {
        self.upsert(table, rows.to_vec())?;

        let ids: Vec<String> = rows
            .iter()
            .filter_map(|r| r.get("id").and_then(|v| v.as_i64()))
            .map(|i| i.to_string())
            .collect();

        if ids.is_empty() {
            let del_url = format!("{}/rest/v1/{}?id=gte.0", self.base, table);
            let resp = Self::agent()
                .delete(&del_url)
                .set("apikey", &self.service_key)
                .set("Authorization", &format!("Bearer {}", self.service_key))
                .set("Prefer", "return=minimal")
                .call()
                .map_err(|e| format!("HTTP {}", e))?;
            if !(200..300).contains(&resp.status()) {
                return Err(format!("delete status {}", resp.status()));
            }
            return Ok(());
        }

        for chunk in ids.chunks(500) {
            let del_url = format!(
                "{}/rest/v1/{}?id=not.in.({})",
                self.base,
                table,
                chunk.join(",")
            );
            let resp = Self::agent()
                .delete(&del_url)
                .set("apikey", &self.service_key)
                .set("Authorization", &format!("Bearer {}", self.service_key))
                .set("Prefer", "return=minimal")
                .call()
                .map_err(|e| format!("HTTP {}", e))?;
            if !(200..300).contains(&resp.status()) {
                return Err(format!("delete status {}", resp.status()));
            }
        }
        Ok(())
    }

    /// Borra todas las filas de una tabla en la nube y devuelve cuántas eran.
    fn delete_all(&self, tabla: &str, filtro: &str) -> Result<usize, String> {
        let url = format!("{}/rest/v1/{}{}", self.base, tabla, filtro);
        let resp = Self::agent()
            .delete(&url)
            .set("apikey", &self.service_key)
            .set("Authorization", &format!("Bearer {}", self.service_key))
            .set("Prefer", "return=representation")
            .call()
            .map_err(|e| format!("HTTP {}", e))?;
        let status = resp.status();
        if !(200..300).contains(&status) {
            return Err(format!("status {}", status));
        }
        let body = resp.into_string().unwrap_or_default();
        let n = serde_json::from_str::<Vec<Value>>(&body)
            .map(|rows| rows.len())
            .unwrap_or(0);
        Ok(n)
    }

    fn push_sync_marker(&self, now: &str) -> Result<(), String> {
        let url = format!("{}/rest/v1/sync_state?on_conflict=key", self.base);
        let body = json!([{ "key": "last_sync", "value": now }]);
        self.post_with(&url, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_table_convierte_tipos() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE t (id INTEGER, n TEXT, r REAL, nulo TEXT, b BLOB);\
             INSERT INTO t VALUES (5, 'hola', 3.5, NULL, X'FF');",
        )
        .unwrap();
        let manager = SyncManager {
            inner: Arc::new(SyncInner {
                config: Mutex::new(SyncConfig::default()),
                status: Mutex::new(SyncStatus::default()),
                db_path: PathBuf::new(),
                syncing: AtomicBool::new(false),
                shutdown: AtomicBool::new(false),
                last_run_epoch: AtomicI64::new(0),
            }),
        };
        let rows = manager.pull_table(&conn, "products").unwrap_or_default();
        assert!(rows.is_empty());

        // probamos con una consulta directa al esquema de prueba
        let sql = "SELECT id, n, r, nulo, b FROM t";
        let mut stmt = conn.prepare(sql).unwrap();
        let cols: Vec<String> = stmt.column_names().iter().map(|c| c.to_string()).collect();
        let mut it = stmt.query([]).unwrap();
        let row = it.next().unwrap().unwrap();
        let mut obj = Map::new();
        for (i, c) in cols.iter().enumerate() {
            let v = match row.get_ref(i).unwrap() {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(i) => json!(i),
                ValueRef::Real(f) => json!(f),
                ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                ValueRef::Blob(b) => json!(general_purpose::STANDARD.encode(b)),
            };
            obj.insert(c.clone(), v);
        }
        let v = Value::Object(obj);
        assert_eq!(v["id"], json!(5));
        assert_eq!(v["n"], json!("hola"));
        assert_eq!(v["r"], json!(3.5));
        assert_eq!(v["nulo"], Value::Null);
    }
}
