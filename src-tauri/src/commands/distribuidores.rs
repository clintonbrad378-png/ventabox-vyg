//! Distribuidores, catálogo de precios de costo e historial de compras.
//!
//! Cada entrada de mercancía (Entrantes) puede indicar el distribuidor; en ese
//! caso se registra la compra (cabecera + items) y se actualiza el precio de
//! costo de ese distribuidor para el producto. El análisis "más frecuentado"
//! se alimenta de `compras` por monto total y número de compras.

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::database::Database;
use crate::util::r2;

fn ahora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn hoy_fecha() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn validar_nombre(nombre: &str) -> Result<String, String> {
    let n = nombre.trim();
    if n.len() < 2 {
        return Err("El nombre del distribuidor debe tener al menos 2 caracteres".to_string());
    }
    if n.len() > 60 {
        return Err("El nombre del distribuidor no puede superar los 60 caracteres".to_string());
    }
    Ok(n.to_string())
}

fn validar_texto_corto(valor: &str, campo: &str) -> Result<String, String> {
    let v = valor.trim().to_string();
    if v.len() > 120 {
        return Err(format!("{} no puede superar los 120 caracteres", campo));
    }
    Ok(v)
}

/// Registra una compra dentro de una transacción ya abierta (la usa tanto
/// `registrar_compra` como los comandos de entrada `entrar_*`).
/// Devuelve `(compra_id, total)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn registrar_compra_interna(
    conn: &rusqlite::Connection,
    distribuidor_id: i64,
    negocio_id: Option<i64>,
    fecha: &str,
    factura: &str,
    notas: &str,
    items: &[(i64, f64, f64)],
    now: &str,
) -> Result<(i64, f64), String> {
    if items.is_empty() {
        return Err("La compra debe incluir al menos un producto".to_string());
    }
    let dist_activo: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM distribuidores WHERE id=?1 AND activo=1",
            rusqlite::params![distribuidor_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if dist_activo == 0 {
        return Err("El distribuidor no existe o está inactivo".to_string());
    }
    if let Some(nid) = negocio_id {
        let neg_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM negocios WHERE id=?1 AND activo=1",
                rusqlite::params![nid],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if neg_existe == 0 {
            return Err("El negocio seleccionado no existe".to_string());
        }
    }
    let mut total = 0.0;
    let mut filas: Vec<(i64, f64, f64, f64)> = Vec::with_capacity(items.len());
    for (product_id, cantidad, precio_costo) in items {
        let cantidad = r2(*cantidad);
        let precio_costo = r2(*precio_costo);
        if !(cantidad > 0.0) {
            return Err("La cantidad debe ser mayor a 0".to_string());
        }
        if !(precio_costo >= 0.0) {
            return Err("El precio de costo no puede ser negativo".to_string());
        }
        let prod_existe: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM products WHERE id=?1 AND activo=1",
                rusqlite::params![product_id],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if prod_existe == 0 {
            return Err("Un producto de la compra no existe o está inactivo".to_string());
        }
        let subtotal = r2(cantidad * precio_costo);
        total += subtotal;
        filas.push((*product_id, cantidad, precio_costo, subtotal));
    }
    total = r2(total);

    let compra_id: i64 = conn
        .query_row(
            "INSERT INTO compras (distribuidor_id, negocio_id, fecha, factura, notas, total, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) RETURNING id",
            rusqlite::params![distribuidor_id, negocio_id, fecha, factura, notas, total, now],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;

    for &(product_id, cantidad, precio_costo, subtotal) in &filas {
        conn.execute(
            "INSERT INTO compra_items (compra_id, product_id, cantidad, precio_costo, subtotal)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![compra_id, product_id, cantidad, precio_costo, subtotal],
        )
        .map_err(|e| e.to_string())?;
        // El último costo registrado es el vigente para ese distribuidor.
        conn.execute(
            "INSERT INTO distribuidor_productos (distribuidor_id, product_id, precio_costo, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(distribuidor_id, product_id) DO UPDATE SET precio_costo=?3, updated_at=?4",
            rusqlite::params![distribuidor_id, product_id, precio_costo, now],
        )
        .map_err(|e| e.to_string())?;
        // Toda compra es una observación del costo del producto; si la
        // ponderación está activa, el costo vigente se recalcula al promedio.
        crate::commands::pricing::registrar_observacion_costo(
            conn, product_id, precio_costo, cantidad, now,
        )?;
    }
    if crate::commands::pricing::ponderacion_activa(conn) {
        let productos: Vec<i64> = filas
            .iter()
            .map(|(product_id, _, _, _)| *product_id)
            .collect();
        for product_id in productos {
            crate::commands::pricing::aplicar_ponderacion(conn, product_id, now)?;
        }
    }
    Ok((compra_id, total))
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Distribuidor {
    pub id: i64,
    pub nombre: String,
    pub contacto: String,
    pub telefono: String,
    pub notas: String,
    pub activo: bool,
    pub num_productos: i64,
}

#[derive(Debug, Deserialize)]
pub struct DistribuidorInput {
    pub nombre: String,
    pub contacto: Option<String>,
    pub telefono: Option<String>,
    pub notas: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProductoDistribuidor {
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub unidad_medida: String,
    pub precio_costo: f64,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CompraItemInput {
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_costo: f64,
}

#[derive(Debug, Deserialize)]
pub struct CompraInput {
    pub distribuidor_id: i64,
    pub negocio_id: Option<i64>,
    pub fecha: Option<String>,
    pub factura: Option<String>,
    pub notas: Option<String>,
    pub items: Vec<CompraItemInput>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CompraResumen {
    pub id: i64,
    pub distribuidor_id: i64,
    pub distribuidor_nombre: String,
    pub negocio_id: Option<i64>,
    pub negocio_nombre: Option<String>,
    pub fecha: String,
    pub factura: String,
    pub total: f64,
    pub num_items: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RankingDistribuidor {
    pub distribuidor_id: i64,
    pub nombre: String,
    pub total: f64,
    pub num_compras: i64,
    pub ticket_promedio: f64,
    pub ultima_compra: Option<String>,
}

#[tauri::command]
pub fn listar_distribuidores(
    db: State<Database>,
    solo_activos: Option<bool>,
) -> Result<Vec<Distribuidor>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql = if solo_activos.unwrap_or(false) {
        "SELECT d.id, d.nombre, d.contacto, d.telefono, d.notas, d.activo,
                (SELECT COUNT(*) FROM distribuidor_productos dp WHERE dp.distribuidor_id=d.id)
         FROM distribuidores d WHERE d.activo=1 ORDER BY d.nombre"
    } else {
        "SELECT d.id, d.nombre, d.contacto, d.telefono, d.notas, d.activo,
                (SELECT COUNT(*) FROM distribuidor_productos dp WHERE dp.distribuidor_id=d.id)
         FROM distribuidores d ORDER BY d.activo DESC, d.nombre"
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], |row| {
            let activo: i64 = row.get(5)?;
            Ok(Distribuidor {
                id: row.get(0)?,
                nombre: row.get(1)?,
                contacto: row.get(2)?,
                telefono: row.get(3)?,
                notas: row.get(4)?,
                activo: activo == 1,
                num_productos: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[tauri::command]
pub fn crear_distribuidor(
    db: State<Database>,
    input: DistribuidorInput,
) -> Result<i64, String> {
    db.licencia.validar()?;
    let nombre = validar_nombre(&input.nombre)?;
    let contacto = validar_texto_corto(&input.contacto.unwrap_or_default(), "El contacto")?;
    let telefono = validar_texto_corto(&input.telefono.unwrap_or_default(), "El teléfono")?;
    let notas = validar_texto_corto(&input.notas.unwrap_or_default(), "Las notas")?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM distribuidores WHERE LOWER(nombre)=LOWER(?1) AND activo=1",
            rusqlite::params![nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un distribuidor activo con ese nombre".to_string());
    }
    let ts = ahora();
    let id: i64 = conn
        .query_row(
            "INSERT INTO distribuidores (nombre, contacto, telefono, notas, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5) RETURNING id",
            rusqlite::params![nombre, contacto, telefono, notas, ts],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
pub fn editar_distribuidor(
    db: State<Database>,
    id: i64,
    input: DistribuidorInput,
) -> Result<(), String> {
    db.licencia.validar()?;
    let nombre = validar_nombre(&input.nombre)?;
    let contacto = validar_texto_corto(&input.contacto.unwrap_or_default(), "El contacto")?;
    let telefono = validar_texto_corto(&input.telefono.unwrap_or_default(), "El teléfono")?;
    let notas = validar_texto_corto(&input.notas.unwrap_or_default(), "Las notas")?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM distribuidores WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        return Err("El distribuidor no existe".to_string());
    }
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM distribuidores WHERE LOWER(nombre)=LOWER(?1) AND activo=1 AND id<>?2",
            rusqlite::params![nombre, id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un distribuidor activo con ese nombre".to_string());
    }
    conn.execute(
        "UPDATE distribuidores SET nombre=?1, contacto=?2, telefono=?3, notas=?4, updated_at=?5 WHERE id=?6",
        rusqlite::params![nombre, contacto, telefono, notas, ahora(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn eliminar_distribuidor(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    // Borrado lógico para conservar el historial de compras.
    let cambios = conn
        .execute(
            "UPDATE distribuidores SET activo=0, updated_at=?1 WHERE id=?2",
            rusqlite::params![ahora(), id],
        )
        .map_err(|e| e.to_string())?;
    if cambios == 0 {
        return Err("El distribuidor no existe".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn catalogo_distribuidor(
    db: State<Database>,
    distribuidor_id: i64,
) -> Result<Vec<ProductoDistribuidor>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT dp.product_id, p.nombre, p.categoria, p.unidad_medida, dp.precio_costo, dp.updated_at
             FROM distribuidor_productos dp JOIN products p ON p.id = dp.product_id
             WHERE dp.distribuidor_id=?1 ORDER BY p.nombre",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![distribuidor_id], |row| {
            Ok(ProductoDistribuidor {
                product_id: row.get(0)?,
                nombre: row.get(1)?,
                categoria: row.get(2)?,
                unidad_medida: row.get(3)?,
                precio_costo: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Registro manual de una compra (sin movimiento de stock). Para compras con
/// entrada de mercancía se usa el selector de distribuidor en Entrantes.
#[tauri::command]
pub fn registrar_compra(db: State<Database>, input: CompraInput) -> Result<CompraResumen, String> {
    db.licencia.validar()?;
    let fecha = input.fecha.unwrap_or_else(hoy_fecha);
    if chrono::NaiveDate::parse_from_str(&fecha, "%Y-%m-%d").is_err() {
        return Err("Fecha inválida (AAAA-MM-DD)".to_string());
    }
    let factura = validar_texto_corto(&input.factura.unwrap_or_default(), "La factura")?;
    let notas = validar_texto_corto(&input.notas.unwrap_or_default(), "Las notas")?;
    let items: Vec<(i64, f64, f64)> = input
        .items
        .iter()
        .map(|i| (i.product_id, i.cantidad, i.precio_costo))
        .collect();
    let (compra_id, _) = db.with_transaction(|conn| {
        let now = ahora();
        registrar_compra_interna(
            conn,
            input.distribuidor_id,
            input.negocio_id,
            &fecha,
            &factura,
            &notas,
            &items,
            &now,
        )
    })?;
    obtener_compra(&db, compra_id)
}

fn obtener_compra(db: &Database, compra_id: i64) -> Result<CompraResumen, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT c.id, c.distribuidor_id, d.nombre, c.negocio_id, n.nombre, c.fecha,
                c.factura, c.total,
                (SELECT COUNT(*) FROM compra_items i WHERE i.compra_id=c.id), c.created_at
         FROM compras c
         JOIN distribuidores d ON d.id=c.distribuidor_id
         LEFT JOIN negocios n ON n.id=c.negocio_id
         WHERE c.id=?1",
        rusqlite::params![compra_id],
        |row| {
            Ok(CompraResumen {
                id: row.get(0)?,
                distribuidor_id: row.get(1)?,
                distribuidor_nombre: row.get(2)?,
                negocio_id: row.get(3)?,
                negocio_nombre: row.get(4)?,
                fecha: row.get(5)?,
                factura: row.get(6)?,
                total: row.get(7)?,
                num_items: row.get(8)?,
                created_at: row.get(9)?,
            })
        },
    )
    .map_err(|_| "Compra no encontrada".to_string())
}

#[tauri::command]
pub fn historial_compras(
    db: State<Database>,
    distribuidor_id: Option<i64>,
    desde: Option<String>,
    hasta: Option<String>,
    negocio_id: Option<i64>,
    page: Option<i64>,
    page_size: Option<i64>,
) -> Result<Vec<CompraResumen>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut filtros: Vec<String> = Vec::new();
    if distribuidor_id.is_some() {
        filtros.push("c.distribuidor_id = ?".to_string());
    }
    if desde.is_some() {
        filtros.push("c.fecha >= ?".to_string());
    }
    if hasta.is_some() {
        filtros.push("c.fecha <= ?".to_string());
    }
    if negocio_id.is_some() {
        filtros.push("c.negocio_id = ?".to_string());
    }
    // Nota: los params posicionales ?N deben numerarse según el orden real.
    // Se reconstruyen aquí en el mismo orden de los filtros.
    let mut sql = "SELECT c.id, c.distribuidor_id, d.nombre, c.negocio_id, n.nombre, c.fecha,
            c.factura, c.total,
            (SELECT COUNT(*) FROM compra_items i WHERE i.compra_id=c.id), c.created_at
     FROM compras c
     JOIN distribuidores d ON d.id=c.distribuidor_id
     LEFT JOIN negocios n ON n.id=c.negocio_id"
        .to_string();
    // Se numeran los placeholders en orden de aparición.
    let mut idx = 0;
    let mut numerados: Vec<String> = Vec::new();
    for f in &filtros {
        idx += 1;
        numerados.push(f.replace('?', &format!("?{}", idx)));
    }
    if !numerados.is_empty() {
        sql.push_str(" WHERE ");
        sql.push_str(&numerados.join(" AND "));
    }
    sql.push_str(" ORDER BY c.fecha DESC, c.id DESC");
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(200).clamp(1, 1000);
    sql.push_str(&format!(" LIMIT {} OFFSET {}", page_size, (page - 1) * page_size));

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let map = |row: &rusqlite::Row| {
        Ok(CompraResumen {
            id: row.get(0)?,
            distribuidor_id: row.get(1)?,
            distribuidor_nombre: row.get(2)?,
            negocio_id: row.get(3)?,
            negocio_nombre: row.get(4)?,
            fecha: row.get(5)?,
            factura: row.get(6)?,
            total: row.get(7)?,
            num_items: row.get(8)?,
            created_at: row.get(9)?,
        })
    };
    let mut params: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(v) = distribuidor_id {
        params.push(Box::new(v));
    }
    if let Some(v) = desde {
        params.push(Box::new(v));
    }
    if let Some(v) = hasta {
        params.push(Box::new(v));
    }
    if let Some(v) = negocio_id {
        params.push(Box::new(v));
    }
    let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let filas = stmt
        .query_map(refs.as_slice(), map)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Ranking de distribuidores más frecuentados por monto total y número de
/// compras en el periodo. `negocio_id=NULL` = todos (principal + cadena).
#[tauri::command]
pub fn ranking_distribuidores(
    db: State<Database>,
    desde: String,
    hasta: String,
    negocio_id: Option<i64>,
) -> Result<Vec<RankingDistribuidor>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let filtro_negocio = match negocio_id {
        Some(_) => "AND (c.negocio_id = ?3)",
        None => "",
    };
    let sql = format!(
        "SELECT c.distribuidor_id, d.nombre, COALESCE(SUM(c.total),0),
                COUNT(*), MAX(c.fecha)
         FROM compras c JOIN distribuidores d ON d.id=c.distribuidor_id
         WHERE c.fecha >= ?1 AND c.fecha <= ?2 {}
         GROUP BY c.distribuidor_id ORDER BY 3 DESC",
        filtro_negocio
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let map = |row: &rusqlite::Row| {
        let total: f64 = row.get(2)?;
        let num: i64 = row.get(3)?;
        Ok(RankingDistribuidor {
            distribuidor_id: row.get(0)?,
            nombre: row.get(1)?,
            total: r2(total),
            num_compras: num,
            ticket_promedio: if num > 0 { r2(total / num as f64) } else { 0.0 },
            ultima_compra: row.get(4)?,
        })
    };
    let filas: Vec<RankingDistribuidor> = match negocio_id {
        Some(nid) => stmt
            .query_map(rusqlite::params![desde, hasta, nid], map)
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect(),
        None => stmt
            .query_map(rusqlite::params![desde, hasta], map)
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect(),
    };
    Ok(filas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_dist_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    #[test]
    fn compra_interna_actualiza_catalogo_y_total() {
        let (db, dir) = db_temp("compra");
        let now = ahora();
        let (compra_id, total) = db
            .with_transaction(|conn| {
                conn.execute(
                    "INSERT INTO distribuidores (nombre, activo, created_at, updated_at)
                     VALUES ('Prueba SA', 1, ?1, ?1)",
                    rusqlite::params![now],
                )
                .unwrap();
                conn.execute(
                    "INSERT INTO products (nombre, precio_unitario, cantidad_general, created_at, updated_at)
                     VALUES ('Azúcar', 10, 0, ?1, ?1)",
                    rusqlite::params![now],
                )
                .unwrap();
                registrar_compra_interna(
                    conn, 1, None, "2026-02-01", "F-1", "", &[(1, 5.0, 12.0)], &now,
                )
            })
            .unwrap();
        assert!(compra_id > 0);
        assert_eq!(total, 60.0);
        let conn = db.conn.lock().unwrap();
        let costo: f64 = conn
            .query_row(
                "SELECT precio_costo FROM distribuidor_productos WHERE distribuidor_id=1 AND product_id=1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(costo, 12.0);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
