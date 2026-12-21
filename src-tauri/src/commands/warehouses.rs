use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::State;
use crate::database::Database;
use crate::commands::products::ProductInput;
use crate::util::r2;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Warehouse {
    pub id: i64,
    pub nombre: String,
    /// Bloqueado por el límite del Plan Básico (los datos se conservan).
    pub bloqueado: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WarehouseInventoryItem {
    pub id: i64,
    pub warehouse_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub descripcion: String,
    pub cantidad: f64,
    pub cantidad_general: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub stock_minimo: f64,
    pub updated_at: String,
}

#[tauri::command]
pub fn listar_almacenes(db: State<Database>) -> Result<Vec<Warehouse>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, nombre, COALESCE(bloqueado,0), created_at FROM warehouses ORDER BY nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(Warehouse {
            id: row.get(0)?,
            nombre: row.get(1)?,
            bloqueado: row.get::<_, i64>(2)? != 0,
            created_at: row.get(3)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[tauri::command]
pub fn crear_almacen(db: State<Database>, nombre: String) -> Result<Warehouse, String> {
    let es_pro = db.licencia.validar()?.es_pro();
    if nombre.trim().is_empty() {
        return Err("El nombre del almacén es obligatorio".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        // Plan Básico: como máximo 1 almacén extra activo.
        crate::plan::validar_limite_almacenes(conn, es_pro)?;
        conn.execute(
            "INSERT INTO warehouses (nombre, created_at, bloqueado) VALUES (?1, ?2, 0)",
            rusqlite::params![nombre.trim(), now],
        ).map_err(|e| {
            let msg = e.to_string();
            if msg.contains("UNIQUE") {
                format!("Ya existe un almacén con el nombre '{}'", nombre)
            } else {
                msg
            }
        })?;

        let id = conn.last_insert_rowid();
        Ok(Warehouse { id, nombre: nombre.trim().to_string(), bloqueado: false, created_at: now })
    })
}

/// Elige cuál almacén extra queda activo en Plan Básico; el resto se bloquea
/// (sin borrar datos) hasta una nueva renovación Pro.
#[tauri::command]
pub fn activar_almacen_plan(db: State<Database>, id: i64) -> Result<(), String> {
    let es_pro = db.licencia.validar()?.es_pro();
    db.with_transaction(|conn| crate::plan::activar_almacen(conn, es_pro, id))
}

#[tauri::command]
pub fn eliminar_almacen(db: State<Database>, id: i64) -> Result<(), String> {
    let data = db.licencia.validar()?;
    let es_pro = data.es_pro();
    let cajas_extra = data.cajas_extra;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad > 0",
            rusqlite::params![id],
            |row| row.get(0),
        ).unwrap_or(0);

        conn.execute("DELETE FROM warehouse_inventory WHERE warehouse_id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM warehouses WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('delete', ?1, ?2)",
            rusqlite::params![
                format!("Se eliminó el almacén '{}' con {} producto(s) con stock", nombre_almacen, count),
                now
            ],
        ).map_err(|e| e.to_string())?;

        // Si se borra el único almacén extra activo, el Plan Básico debe
        // habilitar otro de los bloqueados sin perder sus datos.
        crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;

        Ok(())
    })
}

#[tauri::command]
pub fn listar_inventario_almacen(db: State<Database>, warehouse_id: i64) -> Result<Vec<WarehouseInventoryItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_almacen_operable(&conn, warehouse_id)?;
    let mut stmt = conn.prepare(
        "SELECT wi.id, wi.warehouse_id, p.id, p.nombre, COALESCE(p.categoria,''),
                COALESCE(p.descripcion,''), wi.cantidad, COALESCE(p.cantidad_general, 0),
                p.unidad_medida, p.precio_unitario, COALESCE(p.stock_minimo,0), wi.updated_at
         FROM warehouse_inventory wi
         JOIN products p ON p.id = wi.product_id AND p.activo = 1
         WHERE wi.warehouse_id = ?1 AND wi.cantidad > 0
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![warehouse_id], |row| {
        Ok(WarehouseInventoryItem {
            id: row.get(0)?,
            warehouse_id: row.get(1)?,
            product_id: row.get(2)?,
            nombre: row.get(3)?,
            categoria: row.get(4)?,
            descripcion: row.get(5)?,
            cantidad: row.get(6)?,
            cantidad_general: row.get(7)?,
            unidad_medida: row.get(8)?,
            precio_unitario: row.get(9)?,
            stock_minimo: row.get(10)?,
            updated_at: row.get(11)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

// ---------------------------------------------------------------------------
// Resumen diario por almacén: Inicio del día / entradas / traslados /
// salidas / Final, por producto. No hay snapshot de almacén: el inicial se
// reconstruye revirtiendo los movimientos del día y se marca `es_estimado`
// cuando la atribución no es exacta.
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Clone)]
pub struct ResumenAlmacenItem {
    pub product_id: i64,
    pub nombre: String,
    pub unidad_medida: Option<String>,
    pub precio_costo: f64,
    pub inicial: f64,
    pub entradas: f64,
    /// Merma del almacén (hoy solo la genera `eliminar_producto_de_almacen`).
    pub traslados: f64,
    /// Transferencias del almacén a la tienda (punto de venta principal).
    pub salidas_tienda: f64,
    /// Transferencias del almacén a otro punto de venta (negocio de la cadena).
    pub salidas_negocio: f64,
    /// `final` es palabra reservada en Rust: el campo interno lleva `_` y el
    /// JSON que recibe el frontend conserva el nombre `final`.
    #[serde(rename = "final")]
    pub final_: f64,
    /// true cuando el inicial pudo desviarse: hubo movimientos del día que no
    /// se pudieron atribuir a un almacén o la atribución fue solo por texto.
    pub es_estimado: bool,
}

/// Resultado de atribuir un movimiento a un almacén.
enum AtribucionAlmacen {
    /// No es un movimiento de un almacén concreto (p.ej. una transferencia del
    /// inventario general a la tienda): no cuenta ni genera duda.
    Ajena,
    /// Atribuido a un almacén. `por_texto` indica que el movimiento no tenía
    /// `data.warehouse_id` y se dedujo del nombre en la descripción.
    Atribuida { warehouse_id: i64, por_texto: bool },
    /// Parece un movimiento de almacén pero no se pudo atribuir: los totales
    /// del día pueden estar incompletos.
    SinAtribuir,
}

/// Atribuye un movimiento (`transfer`, `transfer_negocio` o `stock_entry`) al
/// almacén de origen. `data.warehouse_id` es la fuente exacta (movimientos
/// nuevos); para los viejos se usa el nombre del almacén en la descripción.
fn atribuir_movimiento_almacen(
    tipo: &str,
    descripcion: &str,
    data: &str,
    almacenes: &[(i64, String)],
) -> AtribucionAlmacen {
    let data_json: Value = serde_json::from_str(data).unwrap_or(Value::Null);

    match tipo {
        // Solo las entradas al almacén compiten aquí; las de tienda/general
        // son ajenas. Sin `warehouse_id` no hay forma de saber el almacén.
        "stock_entry" => {
            if data_json.get("destino").and_then(|v| v.as_str()) != Some("almacen") {
                return AtribucionAlmacen::Ajena;
            }
            match data_json.get("warehouse_id").and_then(|v| v.as_i64()) {
                Some(id) => AtribucionAlmacen::Atribuida { warehouse_id: id, por_texto: false },
                None => AtribucionAlmacen::SinAtribuir,
            }
        }
        "transfer" | "transfer_negocio" => {
            if let Some(id) = data_json.get("warehouse_id").and_then(|v| v.as_i64()) {
                return AtribucionAlmacen::Atribuida { warehouse_id: id, por_texto: false };
            }
            // Formatos de almacén (warehouses.rs):
            //   "Transferencia desde '<nombre>': ..."
            //   "Distribución desde '<nombre>': ..."
            // Otros orígenes usan "Se transfirieron ..." (inventario general a
            // tienda) o "Transferido ... al negocio ..." (cadena): se ignoran.
            let prefijo = if tipo == "transfer" {
                "Transferencia desde '"
            } else {
                "Distribución desde '"
            };
            if !descripcion.starts_with(prefijo) {
                return AtribucionAlmacen::Ajena;
            }
            atribuir_por_nombre(descripcion, almacenes)
        }
        _ => AtribucionAlmacen::Ajena,
    }
}

/// Busca `desde '<nombre>'` en la descripción. Exige la comilla de cierre para
/// que un almacén cuyo nombre sea prefijo de otro no se confunda, y solo
/// atribuye si hay exactamente una coincidencia.
fn atribuir_por_nombre(descripcion: &str, almacenes: &[(i64, String)]) -> AtribucionAlmacen {
    let mut encontrados: Vec<i64> = almacenes
        .iter()
        .filter(|(_, nombre)| descripcion.contains(&format!("desde '{}'", nombre)))
        .map(|(id, _)| *id)
        .collect();
    match encontrados.len() {
        1 => AtribucionAlmacen::Atribuida {
            warehouse_id: encontrados.remove(0),
            por_texto: true,
        },
        _ => AtribucionAlmacen::SinAtribuir,
    }
}

/// Extrae el id del almacén de `waste.destino`. Formato real:
/// "Eliminado del almacén #<id>". Se parsea el número completo para que #1 no
/// se confunda con #12.
fn id_almacen_en_destino(destino: &str) -> Option<i64> {
    let (_, id) = destino.rsplit_once('#')?;
    id.trim().parse::<i64>().ok()
}

/// Lógica de `resumen_diario_almacen` separada del comando para poder testearla
/// sin `State`.
///
/// Día actual únicamente (ventana `hoy 00:00:00` ≤ `created_at` ≤
/// `hoy 23:59:59`, texto local). Filas base: todo producto con fila en
/// `warehouse_inventory` del almacén (sin filtrar cantidad > 0) y `final` =
/// `wi.cantidad` actual. `inicial` se revierte:
/// `final − entradas + salidas_tienda + salidas_negocio + traslados`.
///
/// `es_estimado` se marca cuando el inicial pudo desviarse:
/// - hubo un movimiento que parece de almacén pero no se pudo atribuir
///   (transferencia vieja sin `warehouse_id` cuyo almacén no aparece en la
///   descripción, entrada a almacén sin `warehouse_id` o merma con destino sin
///   `#<id>`), porque no se sabe a qué almacén pertenece; o
/// - se atribuyó por texto un movimiento a este almacén existiendo más de un
///   almacén (el nombre pudo cambiar y el texto es solo una heurística).
///
/// Limitación conocida: si un producto se eliminó del almacén durante el día,
/// su fila de `warehouse_inventory` ya no existe y no aparece en el resumen
/// aunque su merma sí se haya registrado.
pub(crate) fn resumen_diario_almacen_conn(
    conn: &rusqlite::Connection,
    warehouse_id: i64,
) -> Result<Vec<ResumenAlmacenItem>, String> {
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let desde = format!("{} 00:00:00", hoy);
    let hasta = format!("{} 23:59:59", hoy);

    let almacenes: Vec<(i64, String)> = {
        let mut stmt = conn
            .prepare("SELECT id, nombre FROM warehouses ORDER BY id")
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        filas
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };

    let mut entradas: HashMap<i64, f64> = HashMap::new();
    let mut salidas_tienda: HashMap<i64, f64> = HashMap::new();
    let mut salidas_negocio: HashMap<i64, f64> = HashMap::new();
    let mut sin_atribuir = false;
    let mut atribuido_por_texto = false;

    // Movimientos del día que pueden mover stock de un almacén.
    {
        let mut stmt = conn
            .prepare(
                "SELECT tipo, descripcion, COALESCE(product_id, 0), COALESCE(cantidad, 0),
                        COALESCE(data, '')
                 FROM movements
                 WHERE created_at >= ?1 AND created_at <= ?2
                   AND tipo IN ('transfer', 'transfer_negocio', 'stock_entry')",
            )
            .map_err(|e| e.to_string())?;
        let movimientos = stmt
            .query_map(rusqlite::params![&desde, &hasta], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for movimiento in movimientos {
            let (tipo, descripcion, product_id, cantidad, data) =
                movimiento.map_err(|e| e.to_string())?;
            match atribuir_movimiento_almacen(&tipo, &descripcion, &data, &almacenes) {
                AtribucionAlmacen::Ajena => {}
                AtribucionAlmacen::SinAtribuir => sin_atribuir = true,
                AtribucionAlmacen::Atribuida { warehouse_id: wid, por_texto } => {
                    if wid != warehouse_id {
                        continue;
                    }
                    if por_texto {
                        atribuido_por_texto = true;
                    }
                    if product_id <= 0 {
                        continue;
                    }
                    let suma = match tipo.as_str() {
                        "stock_entry" => &mut entradas,
                        "transfer" => &mut salidas_tienda,
                        "transfer_negocio" => &mut salidas_negocio,
                        _ => continue,
                    };
                    *suma.entry(product_id).or_insert(0.0) += cantidad;
                }
            }
        }
    }

    // Traslados = merma de almacén del día, atribuida por `destino`
    // ("Eliminado del almacén #<id>"). El movement `delete` asociado NO se
    // suma: la fila de `waste` es la fuente única y sumar ambos duplicaría.
    let mut traslados: HashMap<i64, f64> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT product_id, COALESCE(cantidad, 0), COALESCE(destino, '')
                 FROM waste
                 WHERE created_at >= ?1 AND created_at <= ?2 AND tipo_origen = 'almacen'",
            )
            .map_err(|e| e.to_string())?;
        let mermas = stmt
            .query_map(rusqlite::params![&desde, &hasta], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, f64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for merma in mermas {
            let (product_id, cantidad, destino) = merma.map_err(|e| e.to_string())?;
            match id_almacen_en_destino(&destino) {
                Some(id) if id == warehouse_id => {
                    *traslados.entry(product_id).or_insert(0.0) += cantidad;
                }
                Some(_) => {}
                None => sin_atribuir = true,
            }
        }
    }

    let es_estimado = sin_atribuir || (atribuido_por_texto && almacenes.len() > 1);

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.nombre, p.unidad_medida, p.precio_unitario, wi.cantidad
             FROM warehouse_inventory wi
             JOIN products p ON p.id = wi.product_id
             WHERE wi.warehouse_id = ?1
             ORDER BY p.nombre COLLATE NOCASE",
        )
        .map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map(rusqlite::params![warehouse_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, f64>(3)?,
                row.get::<_, f64>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut resultado = Vec::new();
    for fila in filas {
        let (product_id, nombre, unidad_medida, precio_costo, final_) =
            fila.map_err(|e| e.to_string())?;
        let entradas_p = *entradas.get(&product_id).unwrap_or(&0.0);
        let salidas_tienda_p = *salidas_tienda.get(&product_id).unwrap_or(&0.0);
        let salidas_negocio_p = *salidas_negocio.get(&product_id).unwrap_or(&0.0);
        let traslados_p = *traslados.get(&product_id).unwrap_or(&0.0);
        // Reversión: inicial = final − entradas + salidas + mermas del día.
        let inicial = r2(final_ - entradas_p + salidas_tienda_p + salidas_negocio_p + traslados_p);
        resultado.push(ResumenAlmacenItem {
            product_id,
            nombre,
            unidad_medida,
            precio_costo,
            inicial,
            entradas: r2(entradas_p),
            traslados: r2(traslados_p),
            salidas_tienda: r2(salidas_tienda_p),
            salidas_negocio: r2(salidas_negocio_p),
            final_: r2(final_),
            es_estimado,
        });
    }
    Ok(resultado)
}

#[tauri::command]
pub fn resumen_diario_almacen(
    db: State<Database>,
    warehouse_id: i64,
) -> Result<Vec<ResumenAlmacenItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_almacen_operable(&conn, warehouse_id)?;
    resumen_diario_almacen_conn(&conn, warehouse_id)
}

#[derive(Debug, Deserialize)]
pub struct WarehouseTransferInput {
    pub warehouse_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

#[tauri::command]
pub fn transferir_desde_almacen(db: State<Database>, input: WarehouseTransferInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = r2(input.precio_venta);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if !(precio_venta > 0.0) {
        return Err("El precio de venta debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        crate::commands::history::capturar_inicio_dia(conn)?;

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let (nombre, cant_almacen, um): (String, f64, String) = conn.query_row(
            "SELECT p.nombre, COALESCE(wi.cantidad, 0), p.unidad_medida
             FROM warehouse_inventory wi
             JOIN products p ON p.id = wi.product_id
             WHERE wi.warehouse_id=?1 AND wi.product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado en el almacén".to_string())?;

        if cant_almacen < cantidad {
            return Err(format!("Stock insuficiente en '{}': disponible {} {}, solicitado {}",
                nombre, cant_almacen, um, cantidad));
        }

        conn.execute(
            "UPDATE warehouse_inventory SET cantidad = cantidad - ?1, updated_at=?2 WHERE warehouse_id=?3 AND product_id=?4",
            rusqlite::params![cantidad, now, input.warehouse_id, input.product_id],
        ).map_err(|e| e.to_string())?;

        // Se conserva la fila aunque quede en 0: mantiene el producto en el
        // catálogo del almacén y evita perder su información al volver a entrar.

        let existing: Option<(i64, f64)> = conn.query_row(
            "SELECT id, cantidad FROM store_inventory WHERE product_id=?1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if let Some((inv_id, cant_actual)) = existing {
            conn.execute(
                "UPDATE store_inventory SET cantidad=?1, precio_venta=?2, updated_at=?3, origen_almacen=?4 WHERE id=?5",
                rusqlite::params![r2(cant_actual + cantidad), precio_venta, now, nombre_almacen, inv_id],
            ).map_err(|e| e.to_string())?;
            if let Some(sm) = stock_minimo {
                conn.execute(
                    "UPDATE store_inventory SET stock_minimo=?1, updated_at=?2 WHERE id=?3",
                    rusqlite::params![sm, now, inv_id],
                ).map_err(|e| e.to_string())?;
            }
        } else {
            conn.execute(
                "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, updated_at, origen_almacen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![input.product_id, cantidad, stock_minimo.unwrap_or(0.0), precio_venta, now, nombre_almacen],
            ).map_err(|e| e.to_string())?;
        }

        // `warehouse_id` permite atribuir la salida al almacén de origen en
        // resúmenes posteriores; los movimientos viejos no lo tienen y se
        // atribuyen por el nombre del almacén en la descripción.
        let data = json!({ "warehouse_id": input.warehouse_id });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('transfer', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Transferencia desde '{}': {} {} de '{}' a tienda (P.Venta: ${:.2})",
                    nombre_almacen, cantidad, um, nombre, precio_venta),
                input.product_id, cantidad, um, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!("Transferencia desde '{}' completada: {} {} de '{}'", nombre_almacen, cantidad, um, nombre))
    })
}

#[derive(Debug, Deserialize)]
pub struct WarehouseToNegocioInput {
    pub warehouse_id: i64,
    pub negocio_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
}

/// Distribuye stock desde un almacén hacia un punto de venta (negocio de la cadena).
/// Descuenta de `warehouse_inventory` y suma en `negocio_inventory`,
/// registrando el movimiento como `transfer_negocio` con el almacén de origen.
#[tauri::command]
pub fn transferir_desde_almacen_a_negocio(
    db: State<Database>,
    input: WarehouseToNegocioInput,
) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = r2(input.precio_venta);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if !(precio_venta > 0.0) {
        return Err("El precio de venta debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;
        let (nombre_negocio,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![input.negocio_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

        let (nombre, cant_almacen, um): (String, f64, String) = conn.query_row(
            "SELECT p.nombre, COALESCE(wi.cantidad, 0), p.unidad_medida
             FROM warehouse_inventory wi
             JOIN products p ON p.id = wi.product_id
             WHERE wi.warehouse_id=?1 AND wi.product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado en el almacén".to_string())?;

        if cant_almacen < cantidad {
            return Err(format!(
                "Stock insuficiente en '{}': disponible {} {}, solicitado {}",
                nombre_almacen, cant_almacen, um, cantidad
            ));
        }

        conn.execute(
            "UPDATE warehouse_inventory SET cantidad = cantidad - ?1, updated_at=?2 WHERE warehouse_id=?3 AND product_id=?4",
            rusqlite::params![cantidad, now, input.warehouse_id, input.product_id],
        ).map_err(|e| e.to_string())?;

        // La fila en 0 se conserva para no perder el catálogo del almacén.

        conn.execute(
            "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, unidad_medida, ?6 FROM products WHERE id = ?2
             ON CONFLICT(negocio_id, product_id) DO UPDATE SET
                cantidad     = cantidad + excluded.cantidad,
                precio_venta = excluded.precio_venta,
                stock_minimo = excluded.stock_minimo,
                updated_at   = excluded.updated_at",
            rusqlite::params![
                input.negocio_id,
                input.product_id,
                cantidad,
                precio_venta,
                stock_minimo.unwrap_or(0.0),
                now
            ],
        ).map_err(|e| e.to_string())?;

        let data = json!({ "warehouse_id": input.warehouse_id });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('transfer_negocio', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!(
                    "Distribución desde '{}': {} {} de '{}' al negocio '{}' (P.Venta: ${:.2})",
                    nombre_almacen, cantidad, um, nombre, nombre_negocio, precio_venta
                ),
                input.product_id, cantidad, um, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!(
            "{} {} de '{}' distribuido al negocio '{}' desde '{}'",
            cantidad, um, nombre, nombre_negocio, nombre_almacen
        ))
    })
}

#[derive(Debug, Deserialize)]
pub struct WarehouseEntryInput {
    pub warehouse_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub nuevo_costo: Option<f64>,
    pub distribuidor_id: Option<i64>,
}

#[tauri::command]
pub fn entrar_a_almacen(db: State<Database>, input: WarehouseEntryInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let nuevo_costo = input.nuevo_costo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        crate::plan::validar_almacen_operable(conn, input.warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![input.warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        let (nombre, um, costo_anterior): (String, String, f64) = conn.query_row(
            "SELECT nombre, unidad_medida, precio_unitario FROM products WHERE id=?1 AND activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|_| "Producto no encontrado o inactivo".to_string())?;

        // El costo se registra antes de sumar el stock: la ponderación usa la
        // existencia previa a esta compra.
        let costo_compra = nuevo_costo.unwrap_or(costo_anterior);
        crate::commands::pricing::registrar_compra_costo(
            conn, input.product_id, costo_compra, cantidad, &now,
        )?;

        let existing: Option<(i64, f64)> = conn.query_row(
            "SELECT id, cantidad FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2",
            rusqlite::params![input.warehouse_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if let Some((inv_id, cant_actual)) = existing {
            conn.execute(
                "UPDATE warehouse_inventory SET cantidad=?1, updated_at=?2 WHERE id=?3",
                rusqlite::params![r2(cant_actual + cantidad), now, inv_id],
            ).map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![input.warehouse_id, input.product_id, cantidad, now, now],
            ).map_err(|e| e.to_string())?;
        }

        let data = json!({
            "destino": "almacen",
            "warehouse_id": input.warehouse_id,
            "costo_anterior": costo_anterior,
        });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Entraron {} {} de '{}' al almacén '{}'", cantidad, um, nombre, nombre_almacen),
                input.product_id, cantidad, um, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        // Si se indicó distribuidor, se registra la compra (historial + catálogo).
        if let Some(dist_id) = input.distribuidor_id {
            let costo_final = nuevo_costo.unwrap_or(costo_anterior);
            let fecha_hoy = Local::now().format("%Y-%m-%d").to_string();
            crate::commands::distribuidores::registrar_compra_interna(
                conn, dist_id, None, &fecha_hoy, "", "", &[(input.product_id, cantidad, costo_final)], &now,
            )?;
        }

        Ok(format!("Entraron {} {} de '{}' al almacén '{}'", cantidad, um, nombre, nombre_almacen))
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProductoAlmacenDisponible {
    pub id: i64,
    pub nombre: String,
    pub categoria: String,
    pub descripcion: String,
    pub cantidad_general: f64,
    pub cantidad_en_almacen: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub stock_minimo: f64,
}

#[tauri::command]
pub fn listar_productos_para_almacen(db: State<Database>, warehouse_id: i64) -> Result<Vec<ProductoAlmacenDisponible>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_almacen_operable(&conn, warehouse_id)?;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.nombre, COALESCE(p.categoria,''), COALESCE(p.descripcion,''),
                p.cantidad_general, COALESCE(wi.cantidad, 0),
                p.unidad_medida, p.precio_unitario, COALESCE(p.stock_minimo, 0)
         FROM products p
         LEFT JOIN warehouse_inventory wi ON wi.product_id = p.id AND wi.warehouse_id = ?1
         WHERE p.activo = 1
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![warehouse_id], |row| {
        Ok(ProductoAlmacenDisponible {
            id: row.get(0)?,
            nombre: row.get(1)?,
            categoria: row.get(2)?,
            descripcion: row.get(3)?,
            cantidad_general: row.get(4)?,
            cantidad_en_almacen: row.get(5)?,
            unidad_medida: row.get(6)?,
            precio_unitario: row.get(7)?,
            stock_minimo: row.get(8)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WarehouseProductResult {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub unidad_medida: String,
    pub precio_unitario: f64,
    pub warehouse_id: i64,
}

#[tauri::command]
pub fn crear_producto_en_almacen(db: State<Database>, warehouse_id: i64, input: ProductInput) -> Result<WarehouseProductResult, String> {
    db.licencia.validar()?;
    let precio_unitario = r2(input.precio_unitario);
    let cantidad_general = r2(input.cantidad_general);
    let stock_minimo = input.stock_minimo.map(r2).unwrap_or(0.0);
    if input.nombre.trim().is_empty() {
        return Err("El nombre del producto es obligatorio".to_string());
    }
    if !(precio_unitario > 0.0) {
        return Err("El precio debe ser mayor a 0".to_string());
    }
    if !(cantidad_general >= 0.0) {
        return Err("La cantidad no puede ser negativa".to_string());
    }
    if input.unidad_medida.trim().is_empty() {
        return Err("La unidad de medida es obligatoria".to_string());
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let desc = input.descripcion.unwrap_or_default();
    let cat = input.categoria.unwrap_or_default();
    // Mismo normalizado que el inventario general: primera letra en mayúscula
    // y sin duplicados (insensible a mayúsculas).
    let nombre_normalizado = {
        let trimmed = input.nombre.trim();
        let mut chars = trimmed.chars();
        match chars.next() {
            None => String::new(),
            Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        }
    };

    db.with_transaction(|conn| {
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
        let (nombre_almacen,): (String,) = conn.query_row(
            "SELECT nombre FROM warehouses WHERE id=?1",
            rusqlite::params![warehouse_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Almacén no encontrado".to_string())?;

        crate::commands::products::check_nombre_duplicado(conn, &nombre_normalizado, None)?;

        conn.execute(
            "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8)",
            rusqlite::params![nombre_normalizado, desc, cat, precio_unitario, input.unidad_medida, stock_minimo, now, now],
        ).map_err(|e| e.to_string())?;

        let product_id = conn.last_insert_rowid();

        // Existencia inicial del almacén con su costo (stock previo = 0).
        crate::commands::pricing::registrar_compra_costo(
            conn, product_id, precio_unitario, cantidad_general, &now,
        )?;

        conn.execute(
            "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![warehouse_id, product_id, cantidad_general, now, now],
        ).map_err(|e| e.to_string())?;

        let data = json!({ "warehouse_id": warehouse_id });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('create', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Se creó el producto '{}' en el almacén '{}' ({})", nombre_normalizado, nombre_almacen, input.unidad_medida),
                product_id, cantidad_general, input.unidad_medida, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(WarehouseProductResult {
            id: product_id,
            product_id,
            nombre: nombre_normalizado,
            cantidad: cantidad_general,
            unidad_medida: input.unidad_medida,
            precio_unitario,
            warehouse_id,
        })
    })
}

#[tauri::command]
pub fn eliminar_producto_de_almacen(db: State<Database>, product_id: i64, warehouse_id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
        let (nombre, costo, cantidad): (String, f64, f64) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, COALESCE(wi.cantidad, 0)
             FROM products p
             LEFT JOIN warehouse_inventory wi ON wi.product_id=p.id AND wi.warehouse_id=?2
             WHERE p.id=?1",
            rusqlite::params![product_id, warehouse_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(|e| e.to_string())?;

        // Si aún queda existencia, quitarla del almacén sin registrarla como
        // merma haría desaparecer stock del negocio. Se registra la pérdida.
        if cantidad > 0.0 {
            conn.execute(
                "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'almacen', 1, ?5)",
                rusqlite::params![
                    product_id,
                    cantidad,
                    costo,
                    format!("Eliminado del almacén #{}", warehouse_id),
                    now
                ],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "DELETE FROM warehouse_inventory WHERE warehouse_id=?1 AND product_id=?2",
            rusqlite::params![warehouse_id, product_id],
        ).map_err(|e| e.to_string())?;

        let remaining: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE product_id=?1",
            rusqlite::params![product_id],
            |row| row.get(0),
        ).unwrap_or(0);

        if remaining == 0 {
            conn.execute(
                "UPDATE products SET activo=0, updated_at=?1 WHERE id=?2",
                rusqlite::params![now, product_id],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at) VALUES ('delete', ?1, ?2, ?3)",
            rusqlite::params![format!("Se eliminó el producto '{}' del almacén", nombre), product_id, now],
        ).map_err(|e| e.to_string())?;

        Ok(())
    })
}

#[tauri::command]
pub fn descontinuar_sin_stock_almacen(db: State<Database>, warehouse_id: i64) -> Result<i64, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        crate::plan::validar_almacen_operable(conn, warehouse_id)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad <= 0",
            rusqlite::params![warehouse_id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        if count == 0 { return Ok(0); }

        conn.execute(
            "DELETE FROM warehouse_inventory WHERE warehouse_id=?1 AND cantidad <= 0",
            rusqlite::params![warehouse_id],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('bulk_delete', ?1, ?2)",
            rusqlite::params![
                format!("Limpieza: {} producto(s) sin stock eliminados del almacén {}", count, warehouse_id),
                now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(count)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_almacen_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    fn crear_almacen(conn: &rusqlite::Connection, nombre: &str, now: &str) -> i64 {
        conn.execute(
            "INSERT INTO warehouses (nombre, bloqueado, created_at) VALUES (?1, 0, ?2)",
            rusqlite::params![nombre, now],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn crear_producto(conn: &rusqlite::Connection, nombre: &str, costo: f64, now: &str) -> i64 {
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, unidad_medida, activo, created_at, updated_at)
             VALUES (?1, ?2, 'Unidades', 1, ?3, ?3)",
            rusqlite::params![nombre, costo, now],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn sembrar_inventario(
        conn: &rusqlite::Connection,
        warehouse_id: i64,
        product_id: i64,
        cantidad: f64,
        now: &str,
    ) {
        conn.execute(
            "INSERT INTO warehouse_inventory (warehouse_id, product_id, cantidad, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            rusqlite::params![warehouse_id, product_id, cantidad, now],
        )
        .unwrap();
    }

    fn movimiento(
        conn: &rusqlite::Connection,
        tipo: &str,
        descripcion: &str,
        product_id: i64,
        cantidad: f64,
        data: Option<&str>,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES (?1, ?2, ?3, ?4, 'Unidades', ?5, ?6)",
            rusqlite::params![tipo, descripcion, product_id, cantidad, data, created_at],
        )
        .unwrap();
    }

    fn merma(
        conn: &rusqlite::Connection,
        product_id: i64,
        cantidad: f64,
        destino: &str,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO waste (product_id, cantidad, precio_costo, destino, tipo_origen, incluir_en_calculo, created_at)
             VALUES (?1, ?2, 10, ?3, 'almacen', 1, ?4)",
            rusqlite::params![product_id, cantidad, destino, created_at],
        )
        .unwrap();
    }

    /// El inicial se revierte desde el final: final − entradas + salidas
    /// (tienda y negocio) + traslados. Solo cuentan los movimientos del día y
    /// del almacén consultado.
    #[test]
    fn resumen_diario_almacen_revierte_los_movimientos_del_dia() {
        let (db, dir) = db_temp("resumen");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = format!("{} 10:00:00", hoy);

        let wa = crear_almacen(&conn, "Almacén Centro", &now);
        let wb = crear_almacen(&conn, "Almacén Norte", &now);
        let p = crear_producto(&conn, "Café", 10.0, &now);
        // Final del día ya aplicado: 8.
        sembrar_inventario(&conn, wa, p, 8.0, &now);

        movimiento(
            &conn,
            "stock_entry",
            "Entraron 5 Unidades de 'Café' al almacén 'Almacén Centro'",
            p,
            5.0,
            Some(&format!("{{\"destino\":\"almacen\",\"warehouse_id\":{}}}", wa)),
            &now,
        );
        movimiento(
            &conn,
            "transfer",
            "Transferencia desde 'Almacén Centro': 2 Unidades de 'Café' a tienda (P.Venta: $12.00)",
            p,
            2.0,
            Some(&format!("{{\"warehouse_id\":{}}}", wa)),
            &now,
        );
        movimiento(
            &conn,
            "transfer_negocio",
            "Distribución desde 'Almacén Centro': 1 Unidades de 'Café' al negocio 'Punto 2' (P.Venta: $12.00)",
            p,
            1.0,
            Some(&format!("{{\"warehouse_id\":{}}}", wa)),
            &now,
        );
        merma(&conn, p, 3.0, &format!("Eliminado del almacén #{}", wa), &now);

        // Ruido: otro almacén y otro día no deben afectar.
        movimiento(
            &conn,
            "stock_entry",
            "Entraron 7 Unidades de 'Café' al almacén 'Almacén Norte'",
            p,
            7.0,
            Some(&format!("{{\"destino\":\"almacen\",\"warehouse_id\":{}}}", wb)),
            &now,
        );
        movimiento(
            &conn,
            "stock_entry",
            "Entraron 100 Unidades de 'Café' al almacén 'Almacén Centro'",
            p,
            100.0,
            Some(&format!("{{\"destino\":\"almacen\",\"warehouse_id\":{}}}", wa)),
            "2020-01-01 10:00:00",
        );

        let filas = resumen_diario_almacen_conn(&conn, wa).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p).unwrap();
        assert_eq!(fila.final_, 8.0);
        assert_eq!(fila.entradas, 5.0);
        assert_eq!(fila.salidas_tienda, 2.0);
        assert_eq!(fila.salidas_negocio, 1.0);
        assert_eq!(fila.traslados, 3.0);
        // 8 − 5 + 2 + 1 + 3
        assert_eq!(fila.inicial, 9.0);
        assert_eq!(fila.precio_costo, 10.0);
        assert_eq!(fila.unidad_medida.as_deref(), Some("Unidades"));
        assert!(!fila.es_estimado);

        // El otro almacén no hereda los movimientos del primero.
        let filas = resumen_diario_almacen_conn(&conn, wb).unwrap();
        assert!(filas.iter().all(|f| f.product_id != p));
        sembrar_inventario(&conn, wb, p, 7.0, &now);
        let filas = resumen_diario_almacen_conn(&conn, wb).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p).unwrap();
        assert_eq!(fila.entradas, 7.0);
        assert_eq!(fila.salidas_tienda, 0.0);
        assert_eq!(fila.salidas_negocio, 0.0);
        assert_eq!(fila.traslados, 0.0);
        assert_eq!(fila.inicial, 0.0);

        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Con dos almacenes, una transferencia vieja sin `warehouse_id` se
    /// atribuye por el nombre de la descripción pero queda marcada como
    /// estimada; una que no coincide con ningún almacén también marca estimado
    /// (no se suma a nadie).
    #[test]
    fn resumen_diario_almacen_marca_estimado_sin_atribucion_exacta() {
        let (db, dir) = db_temp("estimado");
        let conn = db.conn.lock().unwrap();
        let hoy = Local::now().format("%Y-%m-%d").to_string();
        let now = format!("{} 10:00:00", hoy);

        let wa = crear_almacen(&conn, "Almacén A", &now);
        let wb = crear_almacen(&conn, "Almacén B", &now);
        let p = crear_producto(&conn, "Harina", 4.0, &now);
        sembrar_inventario(&conn, wa, p, 10.0, &now);
        sembrar_inventario(&conn, wb, p, 6.0, &now);

        // Legacy (sin data): se atribuye a A por el texto de la descripción.
        movimiento(
            &conn,
            "transfer",
            "Transferencia desde 'Almacén A': 2 Unidades de 'Harina' a tienda (P.Venta: $5.00)",
            p,
            2.0,
            None,
            &now,
        );

        let filas = resumen_diario_almacen_conn(&conn, wa).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p).unwrap();
        assert_eq!(fila.salidas_tienda, 2.0);
        assert_eq!(fila.inicial, 12.0); // 10 + 2
        assert!(fila.es_estimado, "atribución por texto con 2 almacenes");

        // B no recibió movimientos por texto: sigue exacto.
        let filas = resumen_diario_almacen_conn(&conn, wb).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p).unwrap();
        assert_eq!(fila.salidas_tienda, 0.0);
        assert_eq!(fila.inicial, 6.0);
        assert!(!fila.es_estimado);

        // Transferencia que no coincide con ningún almacén: no se suma a
        // nadie y todos los resúmenes quedan estimados.
        movimiento(
            &conn,
            "transfer",
            "Transferencia desde 'Almacén Fantasma': 5 Unidades de 'Harina' a tienda (P.Venta: $5.00)",
            p,
            5.0,
            None,
            &now,
        );
        for wid in [wa, wb] {
            let filas = resumen_diario_almacen_conn(&conn, wid).unwrap();
            let fila = filas.iter().find(|f| f.product_id == p).unwrap();
            assert!(fila.es_estimado);
        }
        let filas = resumen_diario_almacen_conn(&conn, wa).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p).unwrap();
        assert_eq!(fila.salidas_tienda, 2.0);

        // Transferencia del inventario general a tienda (otro origen): ajena,
        // no suma ni marca estimado.
        let (db2, dir2) = db_temp("ajena");
        let conn2 = db2.conn.lock().unwrap();
        let wc = crear_almacen(&conn2, "Almacén C", &now);
        let p2 = crear_producto(&conn2, "Azúcar", 3.0, &now);
        sembrar_inventario(&conn2, wc, p2, 5.0, &now);
        movimiento(
            &conn2,
            "transfer",
            "Se transfirieron 4 Unidades de 'Azúcar' a tienda (P.Venta: $6.00)",
            p2,
            4.0,
            None,
            &now,
        );
        let filas = resumen_diario_almacen_conn(&conn2, wc).unwrap();
        let fila = filas.iter().find(|f| f.product_id == p2).unwrap();
        assert_eq!(fila.salidas_tienda, 0.0);
        assert_eq!(fila.inicial, 5.0);
        assert!(!fila.es_estimado);

        drop(conn2);
        std::fs::remove_dir_all(&dir2).ok();
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
