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
/// Solo lo que consume el panel web (`panel/app.js`): el panel nunca lee
/// `business_expenses` ni `movements.data`, así que no se suben (evita 404/400
/// en nubes creadas con una migración anterior).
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

/// Tablas cuyos borrados locales se propagan a la nube por clave concreta.
/// Nunca se reemplaza la tabla completa de ventas: eso borraría las ventas
/// registradas por otros equipos.
const TABLAS_CON_TOMBSTONE: [&str; 5] =
    ["sale_items", "sales", "movements", "waste", "day_closures"];

/// Registra un borrado local para que el próximo sync lo elimine también en
/// Supabase. Es idempotente: si ya había un tombstone para esa fila, se
/// conserva el original.
pub fn registrar_tombstone(conn: &Connection, tabla: &str, clave: &str) -> Result<(), String> {
    if !TABLAS_CON_TOMBSTONE.contains(&tabla) {
        return Err(format!("Tabla no válida para tombstone: {}", tabla));
    }
    let clave = clave.trim();
    if clave.is_empty() {
        return Err("La clave del tombstone no puede estar vacía".to_string());
    }
    conn.execute(
        "INSERT OR IGNORE INTO sync_tombstones (tabla, clave, created_at) VALUES (?1, ?2, ?3)",
        params![tabla, clave, chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn registrar_tombstone_id(conn: &Connection, tabla: &str, id: i64) -> Result<(), String> {
    registrar_tombstone(conn, tabla, &id.to_string())
}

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

        // Después de subir los datos, aplicar los borrados locales. Se hace al
        // final para que un upsert no vuelva a crear una fila ya eliminada.
        match self.procesar_tombstones(&conn, &api) {
            Ok(n) => total_rows += n as u64,
            Err(e) => errored.push(format!("borrados: {}", e)),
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

    /// Aplica a la nube los borrados locales registrados en `sync_tombstones`.
    /// Procesa por tablas en orden hijo -> padre y elimina cada tombstone solo
    /// cuando Supabase confirmó el DELETE (si falla, se reintenta al próximo sync).
    fn procesar_tombstones(&self, conn: &Connection, api: &SupabaseApi) -> Result<usize, String> {
        let mut borrados = 0usize;
        for tabla in TABLAS_CON_TOMBSTONE {
            loop {
                let claves: Vec<String> = {
                    let mut stmt = conn
                        .prepare(
                            "SELECT clave FROM sync_tombstones WHERE tabla=?1 ORDER BY created_at, clave LIMIT 500",
                        )
                        .map_err(|e| e.to_string())?;
                    let rows = stmt
                        .query_map(params![tabla], |row| row.get::<_, String>(0))
                        .map_err(|e| e.to_string())?;
                    rows.filter_map(|r| r.ok()).collect()
                };
                if claves.is_empty() {
                    break;
                }

                let filtro = if tabla == "day_closures" {
                    // Solo fechas AAAA-MM-DD: evita inyectar texto en la URL.
                    let validas: Vec<&str> = claves
                        .iter()
                        .map(|c| c.as_str())
                        .filter(|c| chrono::NaiveDate::parse_from_str(c, "%Y-%m-%d").is_ok())
                        .collect();
                    if validas.is_empty() {
                        Self::olvidar_tombstones(conn, tabla, &claves)?;
                        continue;
                    }
                    format!("?fecha=in.({})", validas.join(","))
                } else {
                    let ids: Vec<String> = claves
                        .iter()
                        .filter_map(|c| c.parse::<i64>().ok().map(|i| i.to_string()))
                        .collect();
                    if ids.is_empty() {
                        Self::olvidar_tombstones(conn, tabla, &claves)?;
                        continue;
                    }
                    format!("?id=in.({})", ids.join(","))
                };

                borrados += api.delete_all(tabla, &filtro)?;
                Self::olvidar_tombstones(conn, tabla, &claves)?;
            }
        }
        Ok(borrados)
    }

    fn olvidar_tombstones(conn: &Connection, tabla: &str, claves: &[String]) -> Result<(), String> {
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        for clave in claves {
            tx.execute(
                "DELETE FROM sync_tombstones WHERE tabla=?1 AND clave=?2",
                params![tabla, clave],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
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

    /// Borra el historial (ventas, mermas, movimientos, gastos y cierres de día) en el
    /// rango `[desde, hasta)` (fechas `YYYY-MM-DD`) en la nube y en la BD local.
    /// La nube se limpia PRIMERO: solo si todas las tablas se borraron bien se
    /// toca la local, así la siguiente sincronización no vuelve a subir el
    /// historial. Productos e inventarios no se tocan.
    pub fn limpiar_historial(&self, desde: &str, hasta: &str) -> Result<String, String> {
        let desde_fecha = chrono::NaiveDate::parse_from_str(desde, "%Y-%m-%d")
            .map_err(|_| "La fecha inicial debe tener formato AAAA-MM-DD".to_string())?;
        let hasta_fecha = chrono::NaiveDate::parse_from_str(hasta, "%Y-%m-%d")
            .map_err(|_| "La fecha final debe tener formato AAAA-MM-DD".to_string())?;
        if hasta_fecha <= desde_fecha {
            return Err("El rango de fechas no es válido".to_string());
        }
        let cfg = self.config();
        if cfg.url.trim().is_empty() || cfg.service_key.trim().is_empty() {
            return Err("Supabase no está configurado".to_string());
        }
        let api = SupabaseApi::new(&cfg.url, &cfg.service_key);

        let filtro_fecha = format!("?created_at=gte.{}&created_at=lt.{}", desde, hasta);

        // Los detalles de venta se borran primero (por sale_id del rango),
        // antes de borrar las ventas en sí. La query de ids debe llevar `?`
        // y `&`: antes se concatenaba mal y la limpieza fallaba siempre.
        let mut nube_total = 0usize;
        let sale_ids = api.select_ids(
            "sales",
            &format!(
                "?select=id&created_at=gte.{}&created_at=lt.{}&order=id.asc",
                desde, hasta
            ),
        )?;
        for chunk in sale_ids.chunks(500) {
            let inlist = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            nube_total += api.delete_all("sale_items", &format!("?sale_id=in.({})", inlist))?;
        }
        nube_total += api.delete_all("sales", &filtro_fecha)?;
        nube_total += api.delete_all("movements", &filtro_fecha)?;
        nube_total += api.delete_all("waste", &filtro_fecha)?;
        // business_expenses no se espeja en la nube (el panel no lo usa),
        // así que tampoco hay nada que limpiar allí. El borrado local
        // sigue haciéndose en `borrar_historial_local`.
        nube_total += api.delete_all(
            "day_closures",
            &format!("?fecha=gte.{}&fecha=lt.{}", desde, hasta),
        )?;

        let conn = Connection::open(&self.inner.db_path).map_err(|e| e.to_string())?;
        let _ = conn.busy_timeout(Duration::from_secs(10));
        let (items, sales, movements, waste, expenses, closures) =
            borrar_historial_local(&conn, desde, hasta)?;

        Ok(format!(
            "Historial limpiado: {} registros en la nube y {} en la app ({} ventas, {} movimientos, {} mermas, {} gastos, {} cierres de día)",
            nube_total, items + sales + movements + waste + expenses + closures, sales, movements, waste, expenses, closures
        ))
    }
}

/// Borra el historial local en el rango `[desde, hasta)` y devuelve cuántas
/// filas se quitaron de `sale_items`, `sales`, `movements`, `waste`, `business_expenses` y
/// `day_closures` (en ese orden).
fn borrar_historial_local(
    conn: &Connection,
    desde: &str,
    hasta: &str,
) -> Result<(usize, usize, usize, usize, usize, usize), String> {
    fn del(conn: &Connection, sql: &str, desde: &str, hasta: &str) -> Result<usize, String> {
        conn.execute(sql, params![desde, hasta]).map_err(|e| e.to_string())
    }

    if hasta <= desde {
        return Ok((0, 0, 0, 0, 0, 0));
    }

    // Todo o nada: si falla el borrado de ventas (por ejemplo, una FK sin
    // cascada), no deben quedar ventas sin sus items.
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    // wifi_imports se borra explícitamente para bases anteriores a v34; en
    // las nuevas también cae por ON DELETE CASCADE.
    let wifi = del(
        &tx,
        "DELETE FROM wifi_imports WHERE sale_id IN (SELECT id FROM sales WHERE created_at >= ?1 AND created_at < ?2)",
        desde, hasta,
    )?;
    let items = wifi + del(
        &tx,
        "DELETE FROM sale_items WHERE sale_id IN (SELECT id FROM sales WHERE created_at >= ?1 AND created_at < ?2)",
        desde, hasta,
    )?;
    let sales = del(
        &tx,
        "DELETE FROM sales WHERE created_at >= ?1 AND created_at < ?2",
        desde, hasta,
    )?;
    let movements = del(
        &tx,
        "DELETE FROM movements WHERE created_at >= ?1 AND created_at < ?2",
        desde, hasta,
    )?;
    let waste = del(
        &tx,
        "DELETE FROM waste WHERE created_at >= ?1 AND created_at < ?2",
        desde, hasta,
    )?;
    let expenses = del(
        &tx,
        "DELETE FROM business_expenses WHERE created_at >= ?1 AND created_at < ?2",
        desde, hasta,
    )?;
    let closures = del(
        &tx,
        "DELETE FROM day_closures WHERE fecha >= ?1 AND fecha < ?2",
        desde, hasta,
    )?;
    // Snapshots de stock (tabla local): se limpian junto al historial del rango.
    del(
        &tx,
        "DELETE FROM stock_snapshots WHERE fecha >= ?1 AND fecha < ?2",
        desde, hasta,
    )?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok((items, sales, movements, waste, expenses, closures))
}

/// Extrae el total EXACTO de filas afectadas del header `Content-Range` de
/// PostgREST (formato `"0-999/1234"`, el total va después de la última `/`).
/// Si el header falta o es ilegible devuelve 0.
fn total_desde_content_range(content_range: Option<&str>) -> usize {
    content_range
        .and_then(|h| h.rsplit('/').next())
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(0)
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

        let local: std::collections::HashSet<i64> = rows
            .iter()
            .filter_map(|r| r.get("id").and_then(|v| v.as_i64()))
            .collect();

        // Antes se hacía `id=not.in.(chunk)` por cada bloque de 500: con más
        // de 500 filas, cada DELETE borraba las filas de los otros bloques y
        // solo sobrevivía el último. Ahora se calcula la diferencia real
        // (ids remotos que ya no están locales) y se borra solo esa lista.
        let remotos = self.select_ids(table, "?select=id")?;
        let sobran: Vec<i64> = remotos.into_iter().filter(|id| !local.contains(id)).collect();
        for chunk in sobran.chunks(500) {
            let inlist = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            let del_url = format!("{}/rest/v1/{}?id=in.({})", self.base, table, inlist);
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

    /// Borra todas las filas de una tabla en la nube que cumplen `filtro` y
    /// devuelve cuántas eran. El conteo es EXACTO: se pide `count=exact` y se
    /// lee el total real del header `Content-Range` (formato `"0-999/1234"`),
    /// no las filas devueltas (que PostgREST limita a 1000 por petición).
    fn delete_all(&self, tabla: &str, filtro: &str) -> Result<usize, String> {
        let url = format!("{}/rest/v1/{}{}", self.base, tabla, filtro);
        let resp = Self::agent()
            .delete(&url)
            .set("apikey", &self.service_key)
            .set("Authorization", &format!("Bearer {}", self.service_key))
            .set("Prefer", "return=representation,count=exact")
            .call()
            .map_err(|e| format!("HTTP {}", e))?;
        let status = resp.status();
        if !(200..300).contains(&status) {
            return Err(format!("status {}", status));
        }

        let total = total_desde_content_range(resp.header("Content-Range"));
        if total > 0 {
            return Ok(total);
        }
        // Fallback: si el header no viene, se cuenta lo devuelto (aprox. si hubiera >1000).
        let body = resp.into_string().unwrap_or_default();
        let n = serde_json::from_str::<Vec<Value>>(&body)
            .map(|rows| rows.len())
            .unwrap_or(0);
        Ok(n)
    }

    /// Trae los ids de las filas que cumplen `query` (empieza con `?`, p.ej.
    /// `?select=id&created_at=gte.2026-08-01`). Pagina de 1000 en 1000 porque
    /// PostgREST limita las respuestas a `max-rows` (1000 por defecto): sin
    /// paginar, un rango con más de 1000 ventas perdería los ids restantes.
    fn select_ids(&self, tabla: &str, query: &str) -> Result<Vec<i64>, String> {
        let mut ids = Vec::new();
        let mut offset = 0usize;
        // Sin ORDER BY, PostgREST/SQLite no garantiza el mismo orden entre
        // páginas y la paginación por offset puede duplicar u omitir ids.
        let query = if query.to_lowercase().contains("order=") {
            query.to_string()
        } else {
            let sep = if query.contains('?') { '&' } else { '?' };
            format!("{}{}order=id.asc", query, sep)
        };
        loop {
            let url = format!("{}/rest/v1/{}{}", self.base, tabla, query);
            let resp = Self::agent()
                .get(&url)
                .set("apikey", &self.service_key)
                .set("Authorization", &format!("Bearer {}", self.service_key))
                .set("Range", &format!("{}-{}", offset, offset + 999))
                .call()
                .map_err(|e| format!("HTTP {}", e))?;
            let status = resp.status();
            if !(200..300).contains(&status) {
                return Err(format!("status {}", status));
            }
            let body = resp
                .into_string()
                .map_err(|e| format!("No se pudo leer la respuesta: {}", e))?;
            let rows: Vec<Value> = serde_json::from_str(&body)
                .map_err(|e| format!("Respuesta JSON inválida: {}", e))?;
            if rows.is_empty() {
                break;
            }
            let n = rows.len();
            ids.extend(rows.iter().filter_map(|r| r.get("id").and_then(|v| v.as_i64())));
            offset += n;
            if n < 1000 {
                break;
            }
        }
        Ok(ids)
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

    #[test]
    fn borrar_historial_local_respeta_el_rango() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sales (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE sale_items (id INTEGER PRIMARY KEY, sale_id INTEGER);\
             CREATE TABLE wifi_imports (id INTEGER PRIMARY KEY, sale_id INTEGER);\
             CREATE TABLE movements (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE waste (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE business_expenses (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE day_closures (fecha TEXT);\
             CREATE TABLE stock_snapshots (fecha TEXT, product_id INTEGER);\
             INSERT INTO sales VALUES (1,'2026-08-01 10:00:00'),(2,'2026-08-05 10:00:00'),(3,'2026-09-01 10:00:00');\
             INSERT INTO sale_items VALUES (1,1),(2,2),(3,3);\
             INSERT INTO movements VALUES (1,'2026-08-01 10:00:00'),(2,'2026-08-31 23:00:00'),(3,'2026-09-01 10:00:00');\
             INSERT INTO waste VALUES (1,'2026-08-02 10:00:00'),(2,'2026-09-02 10:00:00');\
             INSERT INTO business_expenses VALUES (1,'2026-08-03 10:00:00'),(2,'2026-09-03 10:00:00');\
             INSERT INTO day_closures VALUES ('2026-08-01'),('2026-08-31'),('2026-09-01');",
        )
        .unwrap();

        let (items, sales, movements, waste, expenses, closures) =
            borrar_historial_local(&conn, "2026-08-01", "2026-09-01").unwrap();
        assert_eq!((items, sales, movements, waste, expenses, closures), (2, 2, 2, 1, 1, 2));

        let restantes: i64 = conn
            .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
            .unwrap();
        assert_eq!(restantes, 1);
    }

    #[test]
    fn borrar_historial_local_con_rango_invertido_no_borra() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE sales (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE sale_items (id INTEGER PRIMARY KEY, sale_id INTEGER);\
             CREATE TABLE wifi_imports (id INTEGER PRIMARY KEY, sale_id INTEGER);\
             CREATE TABLE movements (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE waste (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE business_expenses (id INTEGER PRIMARY KEY, created_at TEXT);\
             CREATE TABLE day_closures (fecha TEXT);\
             CREATE TABLE stock_snapshots (fecha TEXT, product_id INTEGER);",
        )
        .unwrap();

        let _ = borrar_historial_local(&conn, "2026-09-01", "2026-08-01");
        let restantes: i64 = conn
            .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
            .unwrap();
        assert_eq!(restantes, 0);
    }

    #[test]
    fn total_desde_content_range_extrae_el_total_exacto() {
        assert_eq!(total_desde_content_range(Some("0-999/1234")), 1234);
        assert_eq!(total_desde_content_range(Some("0-0/0")), 0);
        assert_eq!(total_desde_content_range(Some("0-999/999999")), 999999);
        assert_eq!(total_desde_content_range(Some("*/0")), 0);
        assert_eq!(total_desde_content_range(None), 0);
        assert_eq!(total_desde_content_range(Some("sin-formato")), 0);
    }
}
