// =============================================
//  Módulo: commands/cadena.rs
//  Gestión de Mi Cadena (múltiples negocios)
// =============================================

use chrono::Local;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use tauri::State;
use crate::database::Database;
use crate::util::r2;

// ---------- Structs públicos ----------

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Negocio {
    pub id: i64,
    pub nombre: String,
    pub descripcion: String,
    pub activo: bool,
    /// Bloqueado por el límite del Plan Básico (los datos se conservan).
    pub bloqueado: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct NegocioInventoryItem {
    pub id: i64,
    pub negocio_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub categoria: String,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub precio_costo: f64,
    pub stock_minimo: f64,
    pub unidad_medida: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct NegocioSale {
    pub id: i64,
    pub negocio_id: i64,
    pub total: f64,
    pub dependiente: String,
    pub notas: String,
    pub modo_pago: String,
    pub monto_transferencia: f64,
    pub monto_efectivo: f64,
    pub created_at: String,
    pub items: Vec<NegocioSaleItem>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NegocioSaleItem {
    pub id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub precio_unitario: f64,
    pub subtotal: f64,
    pub precio_costo: f64,
    pub ganancia: f64,
}

#[derive(Debug, Serialize, Clone)]
pub struct NegocioGasto {
    pub id: i64,
    pub negocio_id: i64,
    pub categoria: String,
    pub descripcion: String,
    pub monto: f64,
    pub fecha: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct NegocioKpi {
    pub negocio_id: i64,
    pub nombre: String,
    pub ventas_hoy: f64,
    pub ganancia_hoy: f64,
    pub gastos_mes: f64,
    pub ganancia_neta_mes: f64,
    pub valor_inventario: f64,
    pub productos_bajo_stock: i64,
    /// Valor del inventario a precio costo (lo que costó).
    pub valor_inventario_costo: f64,
    /// Valor del inventario a precio venta (si se vendiera todo).
    pub valor_inventario_venta: f64,
    /// Ganancia bruta potencial (venta - costo) del inventario actual.
    pub ganancia_bruta_potencial: f64,
    /// Ganancia neta potencial del mes (potencial - gastos del mes).
    pub ganancia_neta_potencial_mes: f64,
    /// Cantidad de productos con stock en el inventario del negocio.
    pub num_productos: i64,
}

#[derive(Debug, Serialize)]
pub struct CadenaDashboard {
    pub negocios: Vec<NegocioKpi>,
    pub total_ventas_hoy: f64,
    pub total_ganancia_hoy: f64,
    pub total_gastos_mes: f64,
    pub total_ganancia_neta_mes: f64,
    pub total_valor_inventario: f64,
}

// ---------- Inputs ----------

#[derive(Debug, Deserialize)]
pub struct NegocioInput {
    pub nombre: String,
    pub descripcion: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TransferirANegocioInput {
    pub negocio_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: f64,
    pub stock_minimo: Option<f64>,
    /// Origen del stock: "general" (almacén, por defecto), "tienda" o "mixto".
    pub origen: Option<String>,
    /// Solo para origen "mixto": cuánto de la cantidad total sale de tienda.
    /// El resto sale del inventario general.
    pub cantidad_tienda: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct NegocioCartItem {
    pub product_id: i64,
    pub cantidad: f64,
}

#[derive(Debug, Deserialize)]
pub struct NegocioSaleInput {
    pub negocio_id: i64,
    pub items: Vec<NegocioCartItem>,
    pub dependiente: Option<String>,
    pub notas: Option<String>,
    pub modo_pago: Option<String>,
    pub monto_transferencia: Option<f64>,
    pub monto_efectivo: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct NegocioGastoInput {
    pub negocio_id: i64,
    pub categoria: String,
    pub descripcion: Option<String>,
    pub monto: f64,
    pub fecha: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct NegocioMerma {
    pub id: i64,
    pub negocio_id: i64,
    pub product_id: i64,
    pub nombre: String,
    pub cantidad: f64,
    pub precio_costo: f64,
    pub precio_venta: f64,
    pub unidad_medida: String,
    pub destino: String,
    pub monto: f64,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct NegocioMermaInput {
    pub negocio_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub destino: Option<String>,
}

// ---------- Comandos ----------

/// Lista todos los negocios activos de la cadena.
#[tauri::command]
pub fn listar_negocios(db: State<Database>) -> Result<Vec<Negocio>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, nombre, descripcion, activo, COALESCE(bloqueado,0), created_at FROM negocios WHERE activo=1 ORDER BY nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map([], |row| {
        Ok(Negocio {
            id: row.get(0)?,
            nombre: row.get(1)?,
            descripcion: row.get(2)?,
            activo: row.get::<_, i64>(3)? != 0,
            bloqueado: row.get::<_, i64>(4)? != 0,
            created_at: row.get(5)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

/// Crea un nuevo negocio en la cadena.
#[tauri::command]
pub fn crear_negocio(db: State<Database>, input: NegocioInput) -> Result<Negocio, String> {
    let es_pro = db.licencia.validar()?.es_pro();
    if input.nombre.trim().is_empty() {
        return Err("El nombre del negocio es obligatorio".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let desc = input.descripcion.unwrap_or_default();

    db.with_transaction(|conn| {
        // Plan Básico: como máximo 1 negocio extra activo.
        crate::plan::validar_limite_negocios(conn, es_pro)?;
        conn.execute(
            "INSERT INTO negocios (nombre, descripcion, activo, bloqueado, created_at) VALUES (?1, ?2, 1, 0, ?3)",
            rusqlite::params![input.nombre.trim(), desc.trim(), now],
        ).map_err(|e| {
            if e.to_string().contains("UNIQUE") {
                format!("Ya existe un negocio con el nombre '{}'", input.nombre)
            } else {
                e.to_string()
            }
        })?;
        let id = conn.last_insert_rowid();
        Ok(Negocio {
            id, nombre: input.nombre.trim().to_string(),
            descripcion: desc, activo: true, bloqueado: false, created_at: now,
        })
    })
}

/// Elige cuál negocio extra queda activo en Plan Básico; el resto se bloquea
/// (sin borrar datos) hasta una nueva renovación Pro.
#[tauri::command]
pub fn activar_negocio_plan(db: State<Database>, id: i64) -> Result<(), String> {
    let es_pro = db.licencia.validar()?.es_pro();
    db.with_transaction(|conn| crate::plan::activar_negocio(conn, es_pro, id))
}

/// Edita nombre/descripcion de un negocio.
#[tauri::command]
pub fn editar_negocio(db: State<Database>, id: i64, input: NegocioInput) -> Result<(), String> {
    db.licencia.validar()?;
    if input.nombre.trim().is_empty() {
        return Err("El nombre del negocio es obligatorio".to_string());
    }
    let desc = input.descripcion.unwrap_or_default();
    db.with_transaction(|conn| {
        conn.execute(
            "UPDATE negocios SET nombre=?1, descripcion=?2 WHERE id=?3",
            rusqlite::params![input.nombre.trim(), desc.trim(), id],
        ).map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// Elimina un negocio y en cascada su inventario, ventas y gastos.
#[tauri::command]
pub fn eliminar_negocio(db: State<Database>, id: i64) -> Result<(), String> {
    let data = db.licencia.validar()?;
    let es_pro = data.es_pro();
    let cajas_extra = data.cajas_extra;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let (nombre,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

        // ON DELETE CASCADE en FK elimina negocio_inventory, negocio_sales,
        // negocio_sale_items y negocio_gastos automáticamente.
        conn.execute("DELETE FROM negocios WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at) VALUES ('delete', ?1, ?2)",
            rusqlite::params![format!("Se eliminó el negocio '{}' de la cadena", nombre), now],
        ).map_err(|e| e.to_string())?;

        // Si se borra el único negocio extra activo, el Plan Básico debe
        // habilitar otro de los bloqueados (sin perder datos) y recalcular
        // qué puntos WiFi pueden operar.
        crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;
        Ok(())
    })
}

// ---- Inventario del negocio ----

/// Lista el inventario disponible de un negocio específico.
#[tauri::command]
pub fn listar_inventario_negocio(db: State<Database>, negocio_id: i64) -> Result<Vec<NegocioInventoryItem>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let mut stmt = conn.prepare(
        "SELECT ni.id, ni.negocio_id, p.id, p.nombre, COALESCE(p.categoria,''),
                ni.cantidad, ni.precio_venta, p.precio_unitario,
                ni.stock_minimo, COALESCE(ni.unidad_medida, p.unidad_medida), ni.updated_at
         FROM negocio_inventory ni
         JOIN products p ON p.id = ni.product_id AND p.activo = 1
         WHERE ni.negocio_id = ?1 AND ni.cantidad > 0
         ORDER BY p.nombre COLLATE NOCASE"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![negocio_id], |row| {
        Ok(NegocioInventoryItem {
            id: row.get(0)?,
            negocio_id: row.get(1)?,
            product_id: row.get(2)?,
            nombre: row.get(3)?,
            categoria: row.get(4)?,
            cantidad: row.get(5)?,
            precio_venta: row.get(6)?,
            precio_costo: row.get(7)?,
            stock_minimo: row.get(8)?,
            unidad_medida: row.get(9)?,
            updated_at: row.get(10)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

/// Transfiere productos al inventario del negocio desde el origen que elija el
/// gerente: inventario general (almacén), tienda o mixto (parte y parte).
/// Solo se valida y descuenta el origen elegido — antes se mostraba el stock
/// del almacén pero se exigía y descontaba también el de tienda.
#[tauri::command]
pub fn transferir_a_negocio(db: State<Database>, input: TransferirANegocioInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    let origen = input.origen.as_deref().unwrap_or("general");
    if origen != "general" && origen != "tienda" && origen != "mixto" {
        return Err("El origen debe ser 'general', 'tienda' o 'mixto'".to_string());
    }
    // Desglose por fuente según el origen elegido.
    let (cant_general, cant_tienda) = match origen {
        "general" => (cantidad, 0.0),
        "tienda" => (0.0, cantidad),
        _ => {
            let ct = r2(input.cantidad_tienda.unwrap_or(0.0));
            if !(ct > 0.0) || !(ct < cantidad) {
                return Err("En origen mixto la cantidad desde tienda debe ser mayor a 0 y menor al total".to_string());
            }
            (r2(cantidad - ct), ct)
        }
    };

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        // Verificar negocio existe y no está bloqueado
        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;
        let (nombre_negocio,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![input.negocio_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

        // Verificar stock disponible en inventario general (products.cantidad_general)
        let (nombre_producto, stock_general): (String, f64) = conn.query_row(
            "SELECT nombre, cantidad_general FROM products WHERE id=?1 AND activo=1",
            rusqlite::params![input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(|_| "Producto no encontrado".to_string())?;

        if cant_general > 0.0 && stock_general < cant_general {
            return Err(format!(
                "Stock insuficiente en inventario general de '{}': disponible {}, solicitado {}",
                nombre_producto, stock_general, cant_general
            ));
        }

        // Verificar stock en store_inventory (tienda principal)
        let stock_tienda: f64 = conn.query_row(
            "SELECT COALESCE(cantidad, 0) FROM store_inventory WHERE product_id=?1",
            rusqlite::params![input.product_id],
            |row| row.get(0),
        ).unwrap_or(0.0);

        if cant_tienda > 0.0 && stock_tienda < cant_tienda {
            return Err(format!(
                "Stock insuficiente en tienda de '{}': disponible {}, solicitado {}",
                nombre_producto, stock_tienda, cant_tienda
            ));
        }

        let precio_venta = r2(input.precio_venta);
        let stock_minimo = r2(input.stock_minimo.unwrap_or(0.0));

        // Descontar del inventario general (products.cantidad_general)
        if cant_general > 0.0 {
            conn.execute(
                "UPDATE products SET cantidad_general = cantidad_general - ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![cant_general, now, input.product_id],
            ).map_err(|e| e.to_string())?;
        }

        // Descontar de store_inventory (tienda principal)
        if cant_tienda > 0.0 {
            conn.execute(
                "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id = ?3",
                rusqlite::params![cant_tienda, now, input.product_id],
            ).map_err(|e| e.to_string())?;

            // Limpiar store_inventory si cantidad <= 0
            conn.execute(
                "DELETE FROM store_inventory WHERE product_id=?1 AND cantidad<=0",
                rusqlite::params![input.product_id],
            ).map_err(|e| e.to_string())?;
        }

        // Añadir/actualizar en negocio_inventory
        conn.execute(
            "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
             SELECT ?1, ?2, ?3, ?4, ?5, unidad_medida, ?6 FROM products WHERE id = ?2
             ON CONFLICT(negocio_id, product_id) DO UPDATE SET
                cantidad     = cantidad + excluded.cantidad,
                precio_venta = excluded.precio_venta,
                stock_minimo = excluded.stock_minimo,
                updated_at   = excluded.updated_at",
            rusqlite::params![input.negocio_id, input.product_id, cantidad, precio_venta, stock_minimo, now],
        ).map_err(|e| e.to_string())?;

        let detalle_origen = match origen {
            "tienda" => "desde tienda".to_string(),
            "mixto" => format!("mixto ({} de almacén + {} de tienda)", cant_general, cant_tienda),
            _ => "desde almacén".to_string(),
        };
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, created_at)
             VALUES ('transfer_negocio', ?1, ?2, ?3, ?4)",
            rusqlite::params![
                format!("Transferido {}x '{}' al negocio '{}' {}", cantidad, nombre_producto, nombre_negocio, detalle_origen),
                input.product_id, cantidad, now
            ],
        ).map_err(|e| e.to_string())?;

        Ok(format!("{}x '{}' transferido al negocio '{}' ({})", cantidad, nombre_producto, nombre_negocio, detalle_origen))
    })
}

// ---- Ventas del negocio ----

/// Registra el resumen del día de un negocio (carrito manual del gerente).
/// Descuenta del negocio_inventory, NO del store_inventory principal.
#[tauri::command]
pub fn registrar_venta_negocio(db: State<Database>, input: NegocioSaleInput) -> Result<NegocioSale, String> {
    db.licencia.validar()?;
    if input.items.is_empty() {
        return Err("El carrito está vacío".to_string());
    }

    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    db.with_transaction(|conn| {
        // Verificar negocio (existe, activo y no bloqueado por plan)
        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;

        let mut total = 0.0f64;
        let mut items_data: Vec<(i64, f64, f64, f64, f64, f64, String)> = Vec::new();

        for item in &input.items {
            let cantidad = r2(item.cantidad);
            if !(cantidad > 0.0) {
                return Err("La cantidad debe ser mayor a 0".to_string());
            }

            let (nombre, precio_costo, precio_venta, stock): (String, f64, f64, f64) = conn.query_row(
                "SELECT p.nombre, p.precio_unitario, ni.precio_venta, ni.cantidad
                 FROM negocio_inventory ni
                 JOIN products p ON p.id = ni.product_id
                 WHERE ni.negocio_id = ?1 AND ni.product_id = ?2",
                rusqlite::params![input.negocio_id, item.product_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            ).map_err(|_| format!("Producto ID {} no está en el inventario de este negocio", item.product_id))?;

            if stock < cantidad {
                return Err(format!(
                    "Stock insuficiente de '{}': disponible {}, solicitado {}", nombre, stock, cantidad
                ));
            }

            let subtotal = r2(precio_venta * cantidad);
            let ganancia = r2((precio_venta - precio_costo) * cantidad);
            total = r2(total + subtotal);
            items_data.push((item.product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia, nombre));
        }

        let dependiente = input.dependiente.unwrap_or_default();
        let notas = input.notas.unwrap_or_default();

        // Modo de pago: efectivo | transferencia | mixto (igual que la venta principal).
        let modo_pago = input.modo_pago.unwrap_or_else(|| "efectivo".to_string());
        if modo_pago != "efectivo" && modo_pago != "transferencia" && modo_pago != "mixto" {
            return Err("El modo de pago debe ser 'efectivo', 'transferencia' o 'mixto'".to_string());
        }
        // Límite de transferencia configurable por negocio (0 = sin límite).
        let limite: f64 = conn.query_row(
            "SELECT COALESCE(limite_transferencia, 0) FROM negocio_config WHERE negocio_id=?1",
            rusqlite::params![input.negocio_id],
            |row| row.get(0),
        ).unwrap_or(0.0);
        let (monto_transferencia, monto_efectivo) = match modo_pago.as_str() {
            "transferencia" => {
                if limite > 0.0 && total > limite {
                    return Err(format!(
                        "El total (${:.2}) supera el límite de transferencia (${:.2}). Usa pago mixto.",
                        total, limite
                    ));
                }
                (total, 0.0)
            }
            "mixto" => {
                let tr = r2(input.monto_transferencia.unwrap_or(0.0));
                let ef = r2(input.monto_efectivo.unwrap_or(0.0));
                if !(tr >= 0.0) || !(ef >= 0.0) {
                    return Err("Los montos de pago no pueden ser negativos".to_string());
                }
                if (r2(tr + ef) - total).abs() > 0.01 {
                    return Err(format!(
                        "Los montos de pago ({:.2}) no coinciden con el total ({:.2})",
                        r2(tr + ef), total
                    ));
                }
                if limite > 0.0 && tr > limite {
                    return Err(format!(
                        "La transferencia (${:.2}) supera el límite del negocio (${:.2})",
                        tr, limite
                    ));
                }
                (tr, ef)
            }
            _ => (0.0, total),
        };

        conn.execute(
            "INSERT INTO negocio_sales (negocio_id, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![input.negocio_id, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, now],
        ).map_err(|e| e.to_string())?;
        let sale_id = conn.last_insert_rowid();

        let mut result_items = Vec::new();
        for (product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia, nombre) in &items_data {
            conn.execute(
                "INSERT INTO negocio_sale_items (negocio_sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![sale_id, product_id, cantidad, precio_venta, subtotal, precio_costo, ganancia],
            ).map_err(|e| e.to_string())?;
            let item_id = conn.last_insert_rowid();

            conn.execute(
                "UPDATE negocio_inventory SET cantidad = cantidad - ?1, updated_at = ?2
                 WHERE negocio_id = ?3 AND product_id = ?4",
                rusqlite::params![cantidad, now, input.negocio_id, product_id],
            ).map_err(|e| e.to_string())?;

            // La fila en 0 se conserva para mantener precio y stock mínimo.

            result_items.push(NegocioSaleItem {
                id: item_id,
                product_id: *product_id,
                nombre: nombre.clone(),
                cantidad: *cantidad,
                precio_unitario: *precio_venta,
                subtotal: *subtotal,
                precio_costo: *precio_costo,
                ganancia: *ganancia,
            });
        }

        Ok(NegocioSale {
            id: sale_id,
            negocio_id: input.negocio_id,
            total,
            dependiente,
            notas,
            modo_pago,
            monto_transferencia,
            monto_efectivo,
            created_at: now,
            items: result_items,
        })
    })
}

/// Lista ventas de un negocio: por fecha exacta (YYYY-MM-DD) o por rango
/// [desde, hasta] (ambos YYYY-MM-DD). El rango tiene prioridad si se indica.
#[tauri::command]
pub fn listar_ventas_negocio(
    db: State<Database>,
    negocio_id: i64,
    fecha: Option<String>,
    desde: Option<String>,
    hasta: Option<String>,
) -> Result<Vec<NegocioSale>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;

    let filter = if desde.is_some() || hasta.is_some() {
        let mut parts = Vec::new();
        if let Some(d) = &desde {
            parts.push(format!("AND DATE(ns.created_at) >= '{}'", d.replace('\'', "''")));
        }
        if let Some(h) = &hasta {
            parts.push(format!("AND DATE(ns.created_at) <= '{}'", h.replace('\'', "''")));
        }
        parts.join(" ")
    } else if let Some(f) = &fecha {
        format!("AND DATE(ns.created_at) = '{}'", f.replace('\'', "''"))
    } else {
        String::new()
    };

    let sql = format!(
        "SELECT ns.id, ns.negocio_id, ns.total, ns.dependiente, ns.notas,
                COALESCE(ns.modo_pago, 'efectivo'),
                COALESCE(ns.monto_transferencia, 0),
                COALESCE(ns.monto_efectivo, ns.total),
                ns.created_at
         FROM negocio_sales ns
         WHERE ns.negocio_id = ?1 {}
         ORDER BY ns.created_at DESC",
        filter
    );

    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let sales: Vec<(i64, i64, f64, String, String, String, f64, f64, String)> = stmt.query_map(
        rusqlite::params![negocio_id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?, row.get(8)?)),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut result = Vec::new();
    for (id, nid, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, created_at) in sales {
        let mut stmt2 = conn.prepare(
            "SELECT nsi.id, nsi.product_id, p.nombre, nsi.cantidad,
                    nsi.precio_unitario, nsi.subtotal, nsi.precio_costo, nsi.ganancia
             FROM negocio_sale_items nsi
             JOIN products p ON p.id = nsi.product_id
             WHERE nsi.negocio_sale_id = ?1"
        ).map_err(|e| e.to_string())?;
        let items = stmt2.query_map(rusqlite::params![id], |row| {
            Ok(NegocioSaleItem {
                id: row.get(0)?,
                product_id: row.get(1)?,
                nombre: row.get(2)?,
                cantidad: row.get(3)?,
                precio_unitario: row.get(4)?,
                subtotal: row.get(5)?,
                precio_costo: row.get(6)?,
                ganancia: row.get(7)?,
            })
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

        result.push(NegocioSale { id, negocio_id: nid, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, created_at, items });
    }
    Ok(result)
}

#[derive(Debug, Deserialize)]
pub struct NegocioEntryInput {
    pub negocio_id: i64,
    pub product_id: i64,
    pub cantidad: f64,
    pub precio_venta: Option<f64>,
    pub nuevo_costo: Option<f64>,
    pub stock_minimo: Option<f64>,
    pub distribuidor_id: Option<i64>,
}

/// Entrada directa de stock al inventario de un negocio (p. ej. el proveedor
/// entrega en la sucursal). Crea la fila si no existe. No descuenta de
/// ningún otro inventario.
#[tauri::command]
pub fn entrar_a_negocio(db: State<Database>, input: NegocioEntryInput) -> Result<String, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    let precio_venta = input.precio_venta.map(r2);
    let nuevo_costo = input.nuevo_costo.map(r2);
    let stock_minimo = input.stock_minimo.map(r2);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    if let Some(pv) = precio_venta {
        if !(pv > 0.0) {
            return Err("El precio de venta debe ser mayor a 0".to_string());
        }
    }

    db.with_transaction(|conn| {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;
        let (nombre_negocio,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![input.negocio_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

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

        let existing: Option<(f64, f64)> = conn.query_row(
            "SELECT cantidad, precio_venta FROM negocio_inventory WHERE negocio_id=?1 AND product_id=?2",
            rusqlite::params![input.negocio_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        let pv_final = match (precio_venta, existing) {
            (Some(pv), _) => pv,
            (None, Some((_, pv))) if pv > 0.0 => pv,
            _ => return Err("El precio de venta es obligatorio para productos nuevos en el negocio".to_string()),
        };

        if let Some((cant_actual, _)) = existing {
            conn.execute(
                "UPDATE negocio_inventory SET cantidad=?1, precio_venta=?2, updated_at=?3
                 WHERE negocio_id=?4 AND product_id=?5",
                rusqlite::params![r2(cant_actual + cantidad), pv_final, now, input.negocio_id, input.product_id],
            ).map_err(|e| e.to_string())?;
            if let Some(sm) = stock_minimo {
                conn.execute(
                    "UPDATE negocio_inventory SET stock_minimo=?1, updated_at=?2
                     WHERE negocio_id=?3 AND product_id=?4",
                    rusqlite::params![sm, now, input.negocio_id, input.product_id],
                ).map_err(|e| e.to_string())?;
            }
        } else {
            conn.execute(
                "INSERT INTO negocio_inventory (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
                 SELECT ?1, ?2, ?3, ?4, ?5, unidad_medida, ?6 FROM products WHERE id=?2",
                rusqlite::params![input.negocio_id, input.product_id, cantidad, pv_final, stock_minimo.unwrap_or(0.0), now],
            ).map_err(|e| e.to_string())?;
        }

        let data = serde_json::json!({
            "destino": "negocio",
            "negocio_id": input.negocio_id,
            "negocio": nombre_negocio,
            "costo_anterior": costo_anterior,
        });

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, data, created_at)
             VALUES ('stock_entry', ?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![
                format!("Entraron {} {} de '{}' al negocio '{}' (P.Venta: ${:.2})", cantidad, um, nombre, nombre_negocio, pv_final),
                input.product_id, cantidad, um, data.to_string(), now
            ],
        ).map_err(|e| e.to_string())?;

        // Si se indicó distribuidor, se registra la compra (historial + catálogo).
        if let Some(dist_id) = input.distribuidor_id {
            let costo_final = nuevo_costo.unwrap_or(costo_anterior);
            let fecha_hoy = Local::now().format("%Y-%m-%d").to_string();
            crate::commands::distribuidores::registrar_compra_interna(
                conn, dist_id, Some(input.negocio_id), &fecha_hoy, "", "", &[(input.product_id, cantidad, costo_final)], &now,
            )?;
        }

        Ok(format!("Entraron {} {} de '{}' al negocio '{}'", cantidad, um, nombre, nombre_negocio))
    })
}

/// Quita un producto del inventario de un negocio (p. ej. desde Entrantes).
/// Solo borra la fila de `negocio_inventory` y deja constancia en movimientos;
/// el producto global y el historial de ventas se conservan.
#[tauri::command]
pub fn eliminar_producto_de_negocio(
    db: State<Database>,
    negocio_id: i64,
    product_id: i64,
) -> Result<(), String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        crate::plan::validar_negocio_operable(conn, negocio_id)?;
        let (nombre_negocio,): (String,) = conn.query_row(
            "SELECT nombre FROM negocios WHERE id=?1 AND activo=1",
            rusqlite::params![negocio_id],
            |row| Ok((row.get(0)?,)),
        ).map_err(|_| "Negocio no encontrado".to_string())?;

        let (nombre, costo, disponible, precio_venta): (String, f64, f64, f64) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, COALESCE(ni.cantidad, 0), COALESCE(ni.precio_venta, 0)
             FROM products p
             LEFT JOIN negocio_inventory ni ON ni.product_id=p.id AND ni.negocio_id=?2
             WHERE p.id=?1",
            rusqlite::params![product_id, negocio_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|_| "Producto no encontrado".to_string())?;

        // Quitar existencia sin merma ocultaría pérdidas reales del negocio.
        if disponible > 0.0 {
            conn.execute(
                "INSERT INTO negocio_mermas
                    (negocio_id, product_id, cantidad, precio_costo, precio_venta, destino, gasto_id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?7)",
                rusqlite::params![
                    negocio_id,
                    product_id,
                    disponible,
                    costo,
                    precio_venta,
                    "Eliminado del inventario del negocio",
                    now
                ],
            ).map_err(|e| e.to_string())?;
        }

        conn.execute(
            "DELETE FROM negocio_inventory WHERE negocio_id=?1 AND product_id=?2",
            rusqlite::params![negocio_id, product_id],
        ).map_err(|e| e.to_string())?;

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, created_at)
             VALUES ('delete', ?1, ?2, ?3)",
            rusqlite::params![
                format!("Se quitó '{}' del inventario del negocio '{}'", nombre, nombre_negocio),
                product_id, now
            ],
        ).map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// Elimina del inventario del negocio las filas sin stock (cantidad <= 0).
#[tauri::command]
pub fn descontinuar_sin_stock_negocio(db: State<Database>, negocio_id: i64) -> Result<i64, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        crate::plan::validar_negocio_operable(conn, negocio_id)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM negocio_inventory WHERE negocio_id=?1 AND cantidad <= 0",
            rusqlite::params![negocio_id],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        if count == 0 {
            return Ok(0);
        }
        conn.execute(
            "DELETE FROM negocio_inventory WHERE negocio_id=?1 AND cantidad <= 0",
            rusqlite::params![negocio_id],
        ).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, created_at)
             VALUES ('bulk_delete', ?1, ?2)",
            rusqlite::params![
                format!("Limpieza: {} producto(s) sin stock eliminados del negocio {}", count, negocio_id),
                now
            ],
        ).map_err(|e| e.to_string())?;
        Ok(count)
    })
}

/// Edita los datos administrativos de una venta del negocio/// (dependiente y notas). No toca stock, items ni pagos.
#[tauri::command]
pub fn editar_venta_negocio(
    db: State<Database>,
    negocio_sale_id: i64,
    dependiente: Option<String>,
    notas: Option<String>,
) -> Result<String, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let negocio_id: i64 = conn.query_row(
            "SELECT negocio_id FROM negocio_sales WHERE id=?1",
            rusqlite::params![negocio_sale_id],
            |row| row.get(0),
        ).map_err(|_| "Venta de negocio no encontrada".to_string())?;
        crate::plan::validar_negocio_operable(conn, negocio_id)?;
        conn.execute(
            "UPDATE negocio_sales SET dependiente=?1, notas=?2 WHERE id=?3",
            rusqlite::params![
                dependiente.unwrap_or_default(),
                notas.unwrap_or_default(),
                negocio_sale_id
            ],
        ).map_err(|e| e.to_string())?;
        Ok(format!("Venta #{} actualizada", negocio_sale_id))
    })
}

/// Deshace una venta de negocio y restaura el stock.
#[tauri::command]
pub fn deshacer_venta_negocio(db: State<Database>, negocio_sale_id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let (negocio_id, total): (i64, f64) = conn.query_row(
            "SELECT negocio_id, total FROM negocio_sales WHERE id=?1",
            rusqlite::params![negocio_sale_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).map_err(|_| "Venta de negocio no encontrada".to_string())?;
        crate::plan::validar_negocio_operable(conn, negocio_id)?;

        let items: Vec<(i64, f64)> = {
            let mut stmt = conn.prepare(
                "SELECT product_id, cantidad FROM negocio_sale_items WHERE negocio_sale_id=?1"
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(rusqlite::params![negocio_sale_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            }).map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();
            rows
        };

        for (product_id, cantidad) in &items {
            let updated = conn.execute(
                "UPDATE negocio_inventory SET cantidad = cantidad + ?1, updated_at = ?2
                 WHERE negocio_id = ?3 AND product_id = ?4",
                rusqlite::params![cantidad, now, negocio_id, product_id],
            ).map_err(|e| e.to_string())?;

            if updated == 0 {
                // El producto ya no estaba — lo reinsertar
                conn.execute(
                    "INSERT OR IGNORE INTO negocio_inventory
                     (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
                     SELECT ?1, ?2, ?3, precio_unitario, 0, unidad_medida, ?4 FROM products WHERE id=?2",
                    rusqlite::params![negocio_id, product_id, cantidad, now],
                ).map_err(|e| e.to_string())?;
            }
        }

        conn.execute("DELETE FROM negocio_sale_items WHERE negocio_sale_id=?1", rusqlite::params![negocio_sale_id]).map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM negocio_sales WHERE id=?1", rusqlite::params![negocio_sale_id]).map_err(|e| e.to_string())?;

        Ok(format!("Venta #{} de negocio deshecha. Stock restaurado. Total: ${:.2}", negocio_sale_id, total))
    })
}

// ---- Gastos ----

/// Registra un gasto en un negocio.
#[tauri::command]
pub fn registrar_gasto_negocio(db: State<Database>, input: NegocioGastoInput) -> Result<NegocioGasto, String> {
    db.licencia.validar()?;
    let monto = r2(input.monto);
    if !(monto > 0.0) {
        return Err("El monto del gasto debe ser mayor a 0".to_string());
    }
    if input.categoria.trim().is_empty() {
        return Err("La categoría del gasto es obligatoria".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let fecha = input.fecha.unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());
    let desc = input.descripcion.unwrap_or_default();

    db.with_transaction(|conn| {
        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;
        conn.execute(
            "INSERT INTO negocio_gastos (negocio_id, categoria, descripcion, monto, fecha, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![input.negocio_id, input.categoria.trim(), desc.trim(), monto, fecha, now],
        ).map_err(|e| e.to_string())?;
        let id = conn.last_insert_rowid();
        Ok(NegocioGasto {
            id, negocio_id: input.negocio_id, categoria: input.categoria,
            descripcion: desc, monto, fecha, created_at: now,
        })
    })
}

/// Lista gastos de un negocio (opcionalmente filtrado por mes YYYY-MM).
#[tauri::command]
pub fn listar_gastos_negocio(
    db: State<Database>,
    negocio_id: i64,
    mes: Option<String>,
) -> Result<Vec<NegocioGasto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let filter = if let Some(m) = &mes {
        format!("AND strftime('%Y-%m', fecha) = '{}'", m.replace('\'', "''"))
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT id, negocio_id, categoria, descripcion, monto, fecha, created_at
         FROM negocio_gastos WHERE negocio_id=?1 {} ORDER BY fecha DESC",
        filter
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![negocio_id], |row| {
        Ok(NegocioGasto {
            id: row.get(0)?, negocio_id: row.get(1)?,
            categoria: row.get(2)?, descripcion: row.get(3)?,
            monto: row.get(4)?, fecha: row.get(5)?, created_at: row.get(6)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

/// Elimina un gasto de negocio.
#[tauri::command]
pub fn eliminar_gasto_negocio(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let negocio_id: Option<i64> = conn
            .query_row(
                "SELECT negocio_id FROM negocio_gastos WHERE id=?1",
                rusqlite::params![id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        if let Some(nid) = negocio_id {
            crate::plan::validar_negocio_operable(conn, nid)?;
        }
        conn.execute("DELETE FROM negocio_gastos WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    })
}

// ---- Mermas del negocio ----

/// Registra una merma del inventario de un negocio.
/// Descuenta el stock del negocio y genera automáticamente el gasto
/// correspondiente (categoría "Mermas") para ese negocio.
#[tauri::command]
pub fn registrar_merma_negocio(db: State<Database>, input: NegocioMermaInput) -> Result<NegocioMerma, String> {
    db.licencia.validar()?;
    let cantidad = r2(input.cantidad);
    if !(cantidad > 0.0) {
        return Err("La cantidad debe ser mayor a 0".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let destino = input.destino.unwrap_or_default();

    db.with_transaction(|conn| {
        crate::plan::validar_negocio_operable(conn, input.negocio_id)?;

        let (nombre, precio_costo, precio_venta, stock, um): (String, f64, f64, f64, String) = conn.query_row(
            "SELECT p.nombre, p.precio_unitario, ni.precio_venta, ni.cantidad,
                    COALESCE(ni.unidad_medida, p.unidad_medida)
             FROM negocio_inventory ni
             JOIN products p ON p.id = ni.product_id
             WHERE ni.negocio_id = ?1 AND ni.product_id = ?2",
            rusqlite::params![input.negocio_id, input.product_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).map_err(|_| "El producto no está en el inventario de este negocio".to_string())?;

        if stock < cantidad {
            return Err(format!(
                "Stock insuficiente de '{}' en el negocio: disponible {}, solicitado {}",
                nombre, stock, cantidad
            ));
        }

        let monto = r2(precio_costo * cantidad);

        // Descontar del inventario del negocio
        conn.execute(
            "UPDATE negocio_inventory SET cantidad = cantidad - ?1, updated_at = ?2
             WHERE negocio_id = ?3 AND product_id = ?4",
            rusqlite::params![cantidad, now, input.negocio_id, input.product_id],
        ).map_err(|e| e.to_string())?;
        // La fila en 0 se conserva para mantener precio y stock mínimo.

        // Registrar el gasto correspondiente en el negocio
        let desc_gasto = if destino.trim().is_empty() {
            format!("Merma: {} {} de '{}'", cantidad, um, nombre)
        } else {
            format!("Merma: {} {} de '{}' ({})", cantidad, um, nombre, destino.trim())
        };
        conn.execute(
            "INSERT INTO negocio_gastos (negocio_id, categoria, descripcion, monto, fecha, created_at)
             VALUES (?1, 'Mermas', ?2, ?3, ?4, ?5)",
            rusqlite::params![input.negocio_id, desc_gasto, monto, hoy, now],
        ).map_err(|e| e.to_string())?;
        let gasto_id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO negocio_mermas (negocio_id, product_id, cantidad, precio_costo, precio_venta, destino, gasto_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![input.negocio_id, input.product_id, cantidad, precio_costo, r2(precio_venta), destino.trim(), gasto_id, now],
        ).map_err(|e| e.to_string())?;
        let id = conn.last_insert_rowid();

        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
             VALUES ('waste_negocio', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![format!("{} (costo: ${:.2})", desc_gasto, monto), input.product_id, cantidad, um, now],
        ).map_err(|e| e.to_string())?;

        Ok(NegocioMerma {
            id,
            negocio_id: input.negocio_id,
            product_id: input.product_id,
            nombre,
            cantidad,
            precio_costo,
            precio_venta: r2(precio_venta),
            unidad_medida: um,
            destino: destino.trim().to_string(),
            monto,
            created_at: now,
        })
    })
}

/// Lista las mermas de un negocio (opcionalmente filtradas por mes YYYY-MM).
#[tauri::command]
pub fn listar_mermas_negocio(
    db: State<Database>,
    negocio_id: i64,
    mes: Option<String>,
) -> Result<Vec<NegocioMerma>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let filter = if let Some(m) = &mes {
        format!("AND strftime('%Y-%m', nm.created_at) = '{}'", m.replace('\'', "''"))
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT nm.id, nm.negocio_id, nm.product_id, p.nombre, nm.cantidad,
                nm.precio_costo, nm.precio_venta,
                COALESCE(ni.unidad_medida, p.unidad_medida), nm.destino, nm.created_at
         FROM negocio_mermas nm
         JOIN products p ON p.id = nm.product_id
         LEFT JOIN negocio_inventory ni ON ni.negocio_id = nm.negocio_id AND ni.product_id = nm.product_id
         WHERE nm.negocio_id=?1 {} ORDER BY nm.created_at DESC",
        filter
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let items = stmt.query_map(rusqlite::params![negocio_id], |row| {
        let cantidad: f64 = row.get(4)?;
        let precio_costo: f64 = row.get(5)?;
        Ok(NegocioMerma {
            id: row.get(0)?, negocio_id: row.get(1)?, product_id: row.get(2)?,
            nombre: row.get(3)?, cantidad, precio_costo,
            precio_venta: row.get(6)?, unidad_medida: row.get(7)?,
            destino: row.get(8)?, monto: r2(precio_costo * cantidad),
            created_at: row.get(9)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}

/// Elimina una merma del negocio: restaura el stock y borra su gasto asociado.
#[tauri::command]
pub fn eliminar_merma_negocio(db: State<Database>, id: i64) -> Result<String, String> {
    db.licencia.validar()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        let (negocio_id, product_id, cantidad, nombre): (i64, i64, f64, String) = conn.query_row(
            "SELECT nm.negocio_id, nm.product_id, nm.cantidad, p.nombre
             FROM negocio_mermas nm JOIN products p ON p.id = nm.product_id
             WHERE nm.id=?1",
            rusqlite::params![id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).map_err(|_| "Merma no encontrada".to_string())?;
        crate::plan::validar_negocio_operable(conn, negocio_id)?;

        let gasto_id: Option<i64> = conn.query_row(
            "SELECT gasto_id FROM negocio_mermas WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        ).unwrap_or(None);

        // Restaurar stock en el negocio (reinsertar si la fila ya no existe)
        let updated = conn.execute(
            "UPDATE negocio_inventory SET cantidad = cantidad + ?1, updated_at = ?2
             WHERE negocio_id = ?3 AND product_id = ?4",
            rusqlite::params![cantidad, now, negocio_id, product_id],
        ).map_err(|e| e.to_string())?;
        if updated == 0 {
            conn.execute(
                "INSERT OR IGNORE INTO negocio_inventory
                 (negocio_id, product_id, cantidad, precio_venta, stock_minimo, unidad_medida, updated_at)
                 SELECT ?1, ?2, ?3, precio_unitario, 0, unidad_medida, ?4 FROM products WHERE id=?2",
                rusqlite::params![negocio_id, product_id, cantidad, now],
            ).map_err(|e| e.to_string())?;
        }

        if let Some(gid) = gasto_id {
            conn.execute("DELETE FROM negocio_gastos WHERE id=?1", rusqlite::params![gid])
                .map_err(|e| e.to_string())?;
        }
        conn.execute("DELETE FROM negocio_mermas WHERE id=?1", rusqlite::params![id])
            .map_err(|e| e.to_string())?;

        Ok(format!("Merma de '{}' eliminada. Stock restaurado.", nombre))
    })
}

// ---- Configuración del negocio ----

#[derive(Debug, Serialize, Clone)]
pub struct NegocioConfig {
    pub negocio_id: i64,
    pub limite_transferencia: f64,
}

/// Límite de transferencia por venta del negocio (0 = sin límite).
#[tauri::command]
pub fn obtener_config_negocio(db: State<Database>, negocio_id: i64) -> Result<NegocioConfig, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let limite: f64 = conn.query_row(
        "SELECT COALESCE(limite_transferencia, 0) FROM negocio_config WHERE negocio_id=?1",
        rusqlite::params![negocio_id],
        |row| row.get(0),
    ).unwrap_or(0.0);
    Ok(NegocioConfig { negocio_id, limite_transferencia: r2(limite) })
}

/// Guarda el límite de transferencia por venta del negocio (0 = sin límite).
#[tauri::command]
pub fn guardar_config_negocio(db: State<Database>, negocio_id: i64, limite_transferencia: f64) -> Result<NegocioConfig, String> {
    db.licencia.validar()?;
    let limite = r2(limite_transferencia);
    if !(limite >= 0.0) {
        return Err("El límite no puede ser negativo".to_string());
    }
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.with_transaction(|conn| {
        crate::plan::validar_negocio_operable(conn, negocio_id)?;
        conn.execute(
            "INSERT INTO negocio_config (negocio_id, limite_transferencia, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(negocio_id) DO UPDATE SET limite_transferencia=excluded.limite_transferencia, updated_at=excluded.updated_at",
            rusqlite::params![negocio_id, limite, now],
        ).map_err(|e| e.to_string())?;
        Ok(NegocioConfig { negocio_id, limite_transferencia: limite })
    })
}

// ---- Resúmenes del negocio ----

#[derive(Debug, Serialize)]
pub struct NegocioResumenPagos {
    pub total_ventas: i64,
    pub ventas_efectivo: i64,
    pub ventas_transferencia: i64,
    pub ventas_mixto: i64,
    pub total_efectivo: f64,
    pub total_transferencia: f64,
    pub total_recaudado: f64,
}

/// Totales de efectivo vs transferencia de un negocio en [desde, hasta] (YYYY-MM-DD).
#[tauri::command]
pub fn obtener_resumen_pagos_negocio(
    db: State<Database>,
    negocio_id: i64,
    desde: String,
    hasta: String,
) -> Result<NegocioResumenPagos, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(CASE WHEN COALESCE(modo_pago,'efectivo') = 'efectivo' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN modo_pago = 'transferencia' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN modo_pago = 'mixto' THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(COALESCE(monto_efectivo, total)), 0),
                COALESCE(SUM(COALESCE(monto_transferencia, 0)), 0),
                COALESCE(SUM(total), 0)
         FROM negocio_sales
         WHERE negocio_id=?1 AND DATE(created_at) >= ?2 AND DATE(created_at) <= ?3",
        rusqlite::params![negocio_id, desde, hasta],
        |row| Ok(NegocioResumenPagos {
            total_ventas: row.get(0)?,
            ventas_efectivo: row.get(1)?,
            ventas_transferencia: row.get(2)?,
            ventas_mixto: row.get(3)?,
            total_efectivo: row.get(4)?,
            total_transferencia: row.get(5)?,
            total_recaudado: row.get(6)?,
        }),
    ).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct NegocioCategoriaTotal {
    pub categoria: String,
    pub total: f64,
}

#[derive(Debug, Serialize)]
pub struct NegocioResumenGastos {
    pub total_gastos: f64,
    pub gastos_operativos: f64,
    pub total_mermas: f64,
    pub total_por_categoria: Vec<NegocioCategoriaTotal>,
}

/// Desglose de gastos por categoría de un negocio en [desde, hasta].
/// Las mermas (categoría "Mermas", generadas en automático) se separan
/// de los gastos operativos sin duplicar el total.
#[tauri::command]
pub fn obtener_resumen_gastos_negocio(
    db: State<Database>,
    negocio_id: i64,
    desde: String,
    hasta: String,
) -> Result<NegocioResumenGastos, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let mut stmt = conn.prepare(
        "SELECT categoria, COALESCE(SUM(monto), 0) as total
         FROM negocio_gastos
         WHERE negocio_id=?1 AND fecha >= ?2 AND fecha <= ?3
         GROUP BY categoria ORDER BY total DESC"
    ).map_err(|e| e.to_string())?;
    let total_por_categoria: Vec<NegocioCategoriaTotal> = stmt.query_map(
        rusqlite::params![negocio_id, desde, hasta],
        |row| Ok(NegocioCategoriaTotal { categoria: row.get(0)?, total: row.get(1)? }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let total_mermas: f64 = total_por_categoria.iter()
        .filter(|c| c.categoria == "Mermas")
        .map(|c| c.total).sum();
    let total_gastos: f64 = total_por_categoria.iter().map(|c| c.total).sum();

    Ok(NegocioResumenGastos {
        total_gastos: r2(total_gastos),
        gastos_operativos: r2(total_gastos - total_mermas),
        total_mermas: r2(total_mermas),
        total_por_categoria,
    })
}

#[derive(Debug, Serialize)]
pub struct NegocioEvolucionMensual {
    pub mes: String,
    pub ganancia_bruta: f64,
    pub gastos_operativos: f64,
    pub mermas: f64,
    pub gastos: f64,
    pub ganancia_neta: f64,
}

fn dias_del_mes(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
        _ => 28,
    }
}

/// Evolución mensual del negocio (ganancia, gastos operativos, mermas, neta).
#[tauri::command]
pub fn obtener_evolucion_mensual_negocio(
    db: State<Database>,
    negocio_id: i64,
    meses: i64,
) -> Result<Vec<NegocioEvolucionMensual>, String> {
    use chrono::Datelike;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let meses = meses.clamp(1, 36);
    let now = Local::now();
    let (mut y, mut m) = (now.year(), now.month());
    let mut results = Vec::new();

    for _ in 0..meses {
        let mes = format!("{:04}-{:02}", y, m);
        let desde = format!("{}-01", mes);
        let hasta = format!("{}-{:02}", mes, dias_del_mes(y, m));

        let ganancia_bruta: f64 = conn.query_row(
            "SELECT COALESCE(SUM(nsi.ganancia), 0)
             FROM negocio_sale_items nsi
             JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
             WHERE ns.negocio_id=?1 AND DATE(ns.created_at) >= ?2 AND DATE(ns.created_at) <= ?3",
            rusqlite::params![negocio_id, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        let gastos: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0) FROM negocio_gastos
             WHERE negocio_id=?1 AND fecha >= ?2 AND fecha <= ?3",
            rusqlite::params![negocio_id, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        let mermas: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0) FROM negocio_gastos
             WHERE negocio_id=?1 AND categoria='Mermas' AND fecha >= ?2 AND fecha <= ?3",
            rusqlite::params![negocio_id, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        results.push(NegocioEvolucionMensual {
            mes,
            ganancia_bruta: r2(ganancia_bruta),
            gastos_operativos: r2(gastos - mermas),
            mermas: r2(mermas),
            gastos: r2(gastos),
            ganancia_neta: r2(ganancia_bruta - gastos),
        });

        if m == 1 { m = 12; y -= 1; } else { m -= 1; }
    }

    results.reverse();
    Ok(results)
}

// ---- Analítica consolidada de la cadena ----

#[derive(Debug, Serialize)]
pub struct NegocioVentasPeriodo {
    pub negocio_id: i64,
    pub nombre: String,
    pub total_ventas: f64,
    pub ganancia_bruta: f64,
    pub num_ventas: i64,
    pub gastos: f64,
    pub ganancia_neta: f64,
    pub efectivo: f64,
    pub transferencia: f64,
}

#[derive(Debug, Serialize)]
pub struct CadenaDia {
    pub fecha: String,
    pub ventas: f64,
    pub ganancia: f64,
    pub gastos: f64,
    pub efectivo: f64,
    pub transferencia: f64,
}

#[derive(Debug, Serialize)]
pub struct CadenaTotales {
    pub total_ventas: f64,
    pub ganancia_bruta: f64,
    pub gastos: f64,
    pub ganancia_neta: f64,
    pub efectivo: f64,
    pub transferencia: f64,
    pub num_ventas: i64,
}

#[derive(Debug, Serialize)]
pub struct CadenaAnalitica {
    pub ventas_por_negocio: Vec<NegocioVentasPeriodo>,
    pub evolucion: Vec<CadenaDia>,
    pub gastos_por_categoria: Vec<NegocioCategoriaTotal>,
    pub totales: CadenaTotales,
}

/// Analítica global de la cadena en [desde, hasta] (YYYY-MM-DD):
/// ranking por negocio, evolución diaria, pagos y gastos por categoría.
/// Con incluir_principal=false se excluye la tienda principal de todo.
#[tauri::command]
pub fn obtener_analitica_cadena(
    db: State<Database>,
    desde: String,
    hasta: String,
    incluir_principal: Option<bool>,
) -> Result<CadenaAnalitica, String> {
    use std::collections::BTreeMap;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let incluir_principal = incluir_principal.unwrap_or(true);

    let negocios: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, nombre FROM negocios
             WHERE activo=1 AND COALESCE(bloqueado,0)=0
             ORDER BY nombre COLLATE NOCASE"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();
        rows
    };

    let mut ventas_por_negocio = Vec::new();
    let (mut t_ventas, mut t_gan, mut t_gastos, mut t_ef, mut t_tr, mut t_num) =
        (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64, 0i64);

    // La tienda principal compite con los mismos stats (negocio_id 0).
    if incluir_principal {
    {
        let nombre_p: String = conn.query_row(
            "SELECT value FROM app_config WHERE key='business_name'",
            [],
            |row| row.get(0),
        ).unwrap_or_default();
        let v: f64 = conn.query_row(
            "SELECT COALESCE(SUM(total), 0) FROM sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let g: f64 = conn.query_row(
            "SELECT COALESCE(SUM(si.ganancia), 0)
             FROM sale_items si JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) >= ?1 AND DATE(s.created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let ge: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0) FROM business_expenses
             WHERE activo=1 AND fecha >= ?1 AND fecha <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let gm: f64 = conn.query_row(
            "SELECT COALESCE(SUM(precio_costo * cantidad), 0) FROM waste
             WHERE incluir_en_calculo=1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let ef: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(monto_efectivo, total)), 0) FROM sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let tr: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(monto_transferencia, 0)), 0) FROM sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
            rusqlite::params![desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let gastos_p = ge + gm;
        t_ventas += v; t_gan += g; t_gastos += gastos_p;
        t_ef += ef; t_tr += tr; t_num += n;
        ventas_por_negocio.push(NegocioVentasPeriodo {
            negocio_id: 0,
            nombre: nombre_p,
            total_ventas: r2(v),
            ganancia_bruta: r2(g),
            num_ventas: n,
            gastos: r2(gastos_p),
            ganancia_neta: r2(g - gastos_p),
            efectivo: r2(ef),
            transferencia: r2(tr),
        });
    }
    }

    for (nid, nombre) in &negocios {
        let total_ventas: f64 = conn.query_row(
            "SELECT COALESCE(SUM(total), 0) FROM negocio_sales
             WHERE negocio_id=?1 AND DATE(created_at) >= ?2 AND DATE(created_at) <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let ganancia_bruta: f64 = conn.query_row(
            "SELECT COALESCE(SUM(nsi.ganancia), 0)
             FROM negocio_sale_items nsi
             JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
             WHERE ns.negocio_id=?1 AND DATE(ns.created_at) >= ?2 AND DATE(ns.created_at) <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let num_ventas: i64 = conn.query_row(
            "SELECT COUNT(*) FROM negocio_sales
             WHERE negocio_id=?1 AND DATE(created_at) >= ?2 AND DATE(created_at) <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let gastos: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0) FROM negocio_gastos
             WHERE negocio_id=?1 AND fecha >= ?2 AND fecha <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let efectivo: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(monto_efectivo, total)), 0) FROM negocio_sales
             WHERE negocio_id=?1 AND DATE(created_at) >= ?2 AND DATE(created_at) <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;
        let transferencia: f64 = conn.query_row(
            "SELECT COALESCE(SUM(COALESCE(monto_transferencia, 0)), 0) FROM negocio_sales
             WHERE negocio_id=?1 AND DATE(created_at) >= ?2 AND DATE(created_at) <= ?3",
            rusqlite::params![nid, desde, hasta],
            |row| row.get(0),
        ).map_err(|e| e.to_string())?;

        t_ventas += total_ventas;
        t_gan += ganancia_bruta;
        t_gastos += gastos;
        t_ef += efectivo;
        t_tr += transferencia;
        t_num += num_ventas;

        ventas_por_negocio.push(NegocioVentasPeriodo {
            negocio_id: *nid,
            nombre: nombre.clone(),
            total_ventas: r2(total_ventas),
            ganancia_bruta: r2(ganancia_bruta),
            num_ventas,
            gastos: r2(gastos),
            ganancia_neta: r2(ganancia_bruta - gastos),
            efectivo: r2(efectivo),
            transferencia: r2(transferencia),
        });
    }
    // Ranking: el más próspero (mayor ganancia neta) primero.
    ventas_por_negocio.sort_by(|a, b| b.ganancia_neta.partial_cmp(&a.ganancia_neta).unwrap_or(std::cmp::Ordering::Equal));

    // Evolución diaria (se combinan fuentes de negocios + tienda principal).
    let mut dias: BTreeMap<String, (f64, f64, f64, f64, f64)> = BTreeMap::new();
    if incluir_principal {
    // Tienda principal: ventas y pagos por día.
    {
        let mut stmt = conn.prepare(
            "SELECT DATE(created_at), COALESCE(SUM(total), 0),
                    COALESCE(SUM(COALESCE(monto_efectivo, total)), 0),
                    COALESCE(SUM(COALESCE(monto_transferencia, 0)), 0)
             FROM sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2
             GROUP BY DATE(created_at)"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?, row.get::<_, f64>(3)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, v, ef, tr) in rows {
            let e = dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0));
            e.0 += v; e.3 += ef; e.4 += tr;
        }
    }
    // Tienda principal: ganancia por día.
    {
        let mut stmt = conn.prepare(
            "SELECT DATE(s.created_at), COALESCE(SUM(si.ganancia), 0)
             FROM sale_items si
             JOIN sales s ON s.id = si.sale_id
             WHERE DATE(s.created_at) >= ?1 AND DATE(s.created_at) <= ?2
             GROUP BY DATE(s.created_at)"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, g) in rows {
            dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0)).1 += g;
        }
    }
    // Tienda principal: gastos operativos por día.
    {
        let mut stmt = conn.prepare(
            "SELECT fecha, COALESCE(SUM(monto), 0) FROM business_expenses
             WHERE activo=1 AND fecha >= ?1 AND fecha <= ?2
             GROUP BY fecha"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, g) in rows {
            dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0)).2 += g;
        }
    }
    // Tienda principal: mermas por día.
    {
        let mut stmt = conn.prepare(
            "SELECT DATE(created_at), COALESCE(SUM(precio_costo * cantidad), 0) FROM waste
             WHERE incluir_en_calculo=1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2
             GROUP BY DATE(created_at)"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, g) in rows {
            dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0)).2 += g;
        }
    }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT DATE(created_at), COALESCE(SUM(total), 0),
                    COALESCE(SUM(COALESCE(monto_efectivo, total)), 0),
                    COALESCE(SUM(COALESCE(monto_transferencia, 0)), 0)
             FROM negocio_sales
             WHERE DATE(created_at) >= ?1 AND DATE(created_at) <= ?2
             GROUP BY DATE(created_at)"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?, row.get::<_, f64>(2)?, row.get::<_, f64>(3)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, v, ef, tr) in rows {
            let e = dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0));
            e.0 += v; e.3 += ef; e.4 += tr;
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT DATE(ns.created_at), COALESCE(SUM(nsi.ganancia), 0)
             FROM negocio_sale_items nsi
             JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
             WHERE DATE(ns.created_at) >= ?1 AND DATE(ns.created_at) <= ?2
             GROUP BY DATE(ns.created_at)"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, g) in rows {
            dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0)).1 += g;
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT fecha, COALESCE(SUM(monto), 0) FROM negocio_gastos
             WHERE fecha >= ?1 AND fecha <= ?2
             GROUP BY fecha"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map(rusqlite::params![desde, hasta], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?))
        }).map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();
        for (f, g) in rows {
            dias.entry(f).or_insert((0.0, 0.0, 0.0, 0.0, 0.0)).2 += g;
        }
    }
    let evolucion: Vec<CadenaDia> = dias.into_iter().map(|(fecha, (ventas, ganancia, gastos, efectivo, transferencia))| {
        CadenaDia {
            fecha,
            ventas: r2(ventas),
            ganancia: r2(ganancia),
            gastos: r2(gastos),
            efectivo: r2(efectivo),
            transferencia: r2(transferencia),
        }
    }).collect();

    // Gastos globales por categoría (negocios + tienda principal).
    // Las mermas de la tienda (waste) se suman a la categoría "Mermas".
    let mut stmt = conn.prepare(
        "SELECT categoria, COALESCE(SUM(monto), 0) as total
         FROM negocio_gastos
         WHERE fecha >= ?1 AND fecha <= ?2
         GROUP BY categoria ORDER BY total DESC"
    ).map_err(|e| e.to_string())?;
    let mut gastos_por_categoria: Vec<NegocioCategoriaTotal> = stmt.query_map(
        rusqlite::params![desde, hasta],
        |row| Ok(NegocioCategoriaTotal { categoria: row.get(0)?, total: row.get(1)? }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();

    let mut stmt = conn.prepare(
        "SELECT categoria, COALESCE(SUM(monto), 0) as total
         FROM business_expenses
         WHERE activo=1 AND fecha >= ?1 AND fecha <= ?2
         GROUP BY categoria"
    ).map_err(|e| e.to_string())?;
    let cats_principal = stmt.query_map(
        rusqlite::params![desde, hasta],
        |row| Ok(NegocioCategoriaTotal { categoria: row.get(0)?, total: row.get(1)? }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect::<Vec<_>>();
    // Todo lo de la tienda principal solo si está incluida.
    if incluir_principal {
    for c in cats_principal {
        if let Some(ex) = gastos_por_categoria.iter_mut().find(|x| x.categoria == c.categoria) {
            ex.total = r2(ex.total + c.total);
        } else {
            gastos_por_categoria.push(c);
        }
    }
    let mermas_principal: f64 = conn.query_row(
        "SELECT COALESCE(SUM(precio_costo * cantidad), 0) FROM waste
         WHERE incluir_en_calculo=1 AND DATE(created_at) >= ?1 AND DATE(created_at) <= ?2",
        rusqlite::params![desde, hasta],
        |row| row.get(0),
    ).map_err(|e| e.to_string())?;
    if mermas_principal > 0.0 {
        if let Some(ex) = gastos_por_categoria.iter_mut().find(|x| x.categoria == "Mermas") {
            ex.total = r2(ex.total + mermas_principal);
        } else {
            gastos_por_categoria.push(NegocioCategoriaTotal { categoria: "Mermas".to_string(), total: r2(mermas_principal) });
        }
    }
    }
    gastos_por_categoria.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap_or(std::cmp::Ordering::Equal));

    Ok(CadenaAnalitica {
        ventas_por_negocio,
        evolucion,
        gastos_por_categoria,
        totales: CadenaTotales {
            total_ventas: r2(t_ventas),
            ganancia_bruta: r2(t_gan),
            gastos: r2(t_gastos),
            ganancia_neta: r2(t_gan - t_gastos),
            efectivo: r2(t_ef),
            transferencia: r2(t_tr),
            num_ventas: t_num,
        },
    })
}

// ---- Dashboard de la cadena ----

/// KPI de la tienda principal (negocio_id 0) con la misma forma que un
/// negocio de la cadena: ventas/ganancia de `sales`, gastos de
/// `business_expenses` + mermas (`waste`, como los auto-gastos de negocio)
/// e inventario de `store_inventory`.
fn kpi_tienda_principal(conn: &rusqlite::Connection, hoy: &str, mes_actual: &str) -> NegocioKpi {
    // Nombre configurado en Ajustes (vacío = sin configurar, lo traduce el frontend).
    let nombre: String = conn.query_row(
        "SELECT value FROM app_config WHERE key='business_name'",
        [],
        |row| row.get(0),
    ).unwrap_or_default();

    let ventas_hoy: f64 = conn.query_row(
        "SELECT COALESCE(SUM(total), 0) FROM sales WHERE DATE(created_at)=?1",
        rusqlite::params![hoy],
        |row| row.get(0),
    ).unwrap_or(0.0);

    let ganancia_hoy: f64 = conn.query_row(
        "SELECT COALESCE(SUM(si.ganancia), 0)
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         WHERE DATE(s.created_at)=?1",
        rusqlite::params![hoy],
        |row| row.get(0),
    ).unwrap_or(0.0);

    let gastos_exp: f64 = conn.query_row(
        "SELECT COALESCE(SUM(monto), 0) FROM business_expenses
         WHERE activo=1 AND strftime('%Y-%m', fecha)=?1",
        rusqlite::params![mes_actual],
        |row| row.get(0),
    ).unwrap_or(0.0);
    let gastos_mermas: f64 = conn.query_row(
        "SELECT COALESCE(SUM(precio_costo * cantidad), 0) FROM waste
         WHERE incluir_en_calculo=1 AND strftime('%Y-%m', created_at)=?1",
        rusqlite::params![mes_actual],
        |row| row.get(0),
    ).unwrap_or(0.0);
    let gastos_mes = gastos_exp + gastos_mermas;

    let ganancia_bruta_mes: f64 = conn.query_row(
        "SELECT COALESCE(SUM(si.ganancia), 0)
         FROM sale_items si JOIN sales s ON s.id = si.sale_id
         WHERE strftime('%Y-%m', s.created_at)=?1",
        rusqlite::params![mes_actual],
        |row| row.get(0),
    ).unwrap_or(0.0);
    let ganancia_neta_mes = r2(ganancia_bruta_mes - gastos_mes);

    let valor_inventario: f64 = conn.query_row(
        "SELECT COALESCE(SUM(COALESCE(si.precio_venta, p.precio_unitario) * si.cantidad), 0)
         FROM store_inventory si
         JOIN products p ON p.id = si.product_id AND p.activo=1",
        [],
        |row| row.get(0),
    ).unwrap_or(0.0);
    let valor_inventario_costo: f64 = conn.query_row(
        "SELECT COALESCE(SUM(p.precio_unitario * si.cantidad), 0)
         FROM store_inventory si
         JOIN products p ON p.id = si.product_id AND p.activo=1",
        [],
        |row| row.get(0),
    ).unwrap_or(0.0);
    let ganancia_bruta_potencial = r2(valor_inventario - valor_inventario_costo);
    let ganancia_neta_potencial_mes = r2(ganancia_bruta_potencial - gastos_mes);

    let productos_bajo_stock: i64 = conn.query_row(
        "SELECT COUNT(*) FROM store_inventory si
         WHERE si.stock_minimo > 0 AND si.cantidad <= si.stock_minimo",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    let num_productos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM store_inventory si
         JOIN products p ON p.id = si.product_id AND p.activo=1
         WHERE si.cantidad > 0",
        [],
        |row| row.get(0),
    ).unwrap_or(0);

    NegocioKpi {
        negocio_id: 0,
        nombre,
        ventas_hoy: r2(ventas_hoy),
        ganancia_hoy: r2(ganancia_hoy),
        gastos_mes: r2(gastos_mes),
        ganancia_neta_mes,
        valor_inventario: r2(valor_inventario),
        productos_bajo_stock,
        valor_inventario_costo: r2(valor_inventario_costo),
        valor_inventario_venta: r2(valor_inventario),
        ganancia_bruta_potencial,
        ganancia_neta_potencial_mes,
        num_productos,
    }
}
/// Retorna KPIs consolidados y por negocio para el dashboard de Mi Cadena.
#[tauri::command]
pub fn obtener_dashboard_cadena(db: State<Database>) -> Result<CadenaDashboard, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let hoy = Local::now().format("%Y-%m-%d").to_string();
    let mes_actual = Local::now().format("%Y-%m").to_string();

    let negocios_raw: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, nombre FROM negocios
             WHERE activo=1 AND COALESCE(bloqueado,0)=0
             ORDER BY nombre COLLATE NOCASE"
        ).map_err(|e| e.to_string())?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();
        rows
    };

    let mut kpis = Vec::new();
    let (mut sum_ventas, mut sum_ganancia, mut sum_gastos, mut sum_inv) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);

    // La tienda principal primero, con los mismos stats que los negocios.
    let principal = kpi_tienda_principal(&conn, &hoy, &mes_actual);
    sum_ventas += principal.ventas_hoy;
    sum_ganancia += principal.ganancia_hoy;
    sum_gastos += principal.gastos_mes;
    sum_inv += principal.valor_inventario;
    kpis.push(principal);

    for (nid, nombre) in negocios_raw {
        let ventas_hoy: f64 = conn.query_row(
            "SELECT COALESCE(SUM(total), 0) FROM negocio_sales WHERE negocio_id=?1 AND DATE(created_at)=?2",
            rusqlite::params![nid, hoy],
            |row| row.get(0),
        ).unwrap_or(0.0);

        let ganancia_hoy: f64 = conn.query_row(
            "SELECT COALESCE(SUM(nsi.ganancia), 0)
             FROM negocio_sale_items nsi
             JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
             WHERE ns.negocio_id=?1 AND DATE(ns.created_at)=?2",
            rusqlite::params![nid, hoy],
            |row| row.get(0),
        ).unwrap_or(0.0);

        let gastos_mes: f64 = conn.query_row(
            "SELECT COALESCE(SUM(monto), 0) FROM negocio_gastos WHERE negocio_id=?1 AND strftime('%Y-%m', fecha)=?2",
            rusqlite::params![nid, mes_actual],
            |row| row.get(0),
        ).unwrap_or(0.0);

        // Ganancia bruta del mes - gastos del mes = ganancia neta
        let ganancia_bruta_mes: f64 = conn.query_row(
            "SELECT COALESCE(SUM(nsi.ganancia), 0)
             FROM negocio_sale_items nsi
             JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
             WHERE ns.negocio_id=?1 AND strftime('%Y-%m', ns.created_at)=?2",
            rusqlite::params![nid, mes_actual],
            |row| row.get(0),
        ).unwrap_or(0.0);
        let ganancia_neta_mes = r2(ganancia_bruta_mes - gastos_mes);

        let valor_inventario: f64 = conn.query_row(
            "SELECT COALESCE(SUM(ni.precio_venta * ni.cantidad), 0)
             FROM negocio_inventory ni
             JOIN products p ON p.id = ni.product_id AND p.activo=1
             WHERE ni.negocio_id=?1",
            rusqlite::params![nid],
            |row| row.get(0),
        ).unwrap_or(0.0);

        // Valor a precio costo (lo que costó el inventario actual)
        let valor_inventario_costo: f64 = conn.query_row(
            "SELECT COALESCE(SUM(p.precio_unitario * ni.cantidad), 0)
             FROM negocio_inventory ni
             JOIN products p ON p.id = ni.product_id AND p.activo=1
             WHERE ni.negocio_id=?1",
            rusqlite::params![nid],
            |row| row.get(0),
        ).unwrap_or(0.0);

        // Ganancia bruta potencial: vender todo (venta - costo)
        let ganancia_bruta_potencial = r2(valor_inventario - valor_inventario_costo);
        // Ganancia neta potencial del mes: potencial - gastos del mes
        let ganancia_neta_potencial_mes = r2(ganancia_bruta_potencial - gastos_mes);

        let productos_bajo_stock: i64 = conn.query_row(
            "SELECT COUNT(*) FROM negocio_inventory ni
             WHERE ni.negocio_id=?1 AND ni.stock_minimo > 0 AND ni.cantidad <= ni.stock_minimo",
            rusqlite::params![nid],
            |row| row.get(0),
        ).unwrap_or(0);

        let num_productos: i64 = conn.query_row(
            "SELECT COUNT(*) FROM negocio_inventory ni
             JOIN products p ON p.id = ni.product_id AND p.activo=1
             WHERE ni.negocio_id=?1 AND ni.cantidad > 0",
            rusqlite::params![nid],
            |row| row.get(0),
        ).unwrap_or(0);

        sum_ventas += ventas_hoy;
        sum_ganancia += ganancia_hoy;
        sum_gastos += gastos_mes;
        sum_inv += valor_inventario;

        kpis.push(NegocioKpi {
            negocio_id: nid,
            nombre,
            ventas_hoy: r2(ventas_hoy),
            ganancia_hoy: r2(ganancia_hoy),
            gastos_mes: r2(gastos_mes),
            ganancia_neta_mes,
            valor_inventario: r2(valor_inventario),
            productos_bajo_stock,
            valor_inventario_costo: r2(valor_inventario_costo),
            valor_inventario_venta: r2(valor_inventario),
            ganancia_bruta_potencial,
            ganancia_neta_potencial_mes,
            num_productos,
        });
    }

    // ganancia neta total del mes = suma de ganancia bruta mes - suma de gastos mes
    let gneta_total: f64 = kpis.iter().map(|k| k.ganancia_neta_mes).sum();

    Ok(CadenaDashboard {
        negocios: kpis,
        total_ventas_hoy: r2(sum_ventas),
        total_ganancia_hoy: r2(sum_ganancia),
        total_gastos_mes: r2(sum_gastos),
        total_ganancia_neta_mes: r2(gneta_total),
        total_valor_inventario: r2(sum_inv),
    })
}

#[derive(Debug, Serialize)]
pub struct NegocioTopProducto {
    pub product_id: i64,
    pub nombre: String,
    pub unidad_medida: String,
    pub cantidad: f64,
    pub total: f64,
    pub ganancia: f64,
}

/// Top de productos vendidos de un negocio en [desde, hasta] (YYYY-MM-DD),
/// ordenado por cantidad vendida. El frontend deriva estrella y top ganancias.
#[tauri::command]
pub fn obtener_top_productos_negocio(
    db: State<Database>,
    negocio_id: i64,
    desde: String,
    hasta: String,
    limite: Option<i64>,
) -> Result<Vec<NegocioTopProducto>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    crate::plan::validar_negocio_operable(&conn, negocio_id)?;
    let limite = limite.unwrap_or(20).clamp(1, 100);
    let mut stmt = conn.prepare(
        "SELECT nsi.product_id, p.nombre,
                COALESCE(MAX(ni.unidad_medida), p.unidad_medida),
                COALESCE(SUM(nsi.cantidad), 0),
                COALESCE(SUM(nsi.subtotal), 0),
                COALESCE(SUM(nsi.ganancia), 0)
         FROM negocio_sale_items nsi
         JOIN negocio_sales ns ON ns.id = nsi.negocio_sale_id
         JOIN products p ON p.id = nsi.product_id
         LEFT JOIN negocio_inventory ni
           ON ni.negocio_id = ns.negocio_id AND ni.product_id = nsi.product_id
         WHERE ns.negocio_id=?1 AND DATE(ns.created_at) >= ?2 AND DATE(ns.created_at) <= ?3
         GROUP BY nsi.product_id
         ORDER BY SUM(nsi.cantidad) DESC
         LIMIT ?4"
    ).map_err(|e| e.to_string())?;
    let items = stmt.query_map(
        rusqlite::params![negocio_id, desde, hasta, limite],
        |row| Ok(NegocioTopProducto {
            product_id: row.get(0)?,
            nombre: row.get(1)?,
            unidad_medida: row.get(2)?,
            cantidad: row.get(3)?,
            total: row.get(4)?,
            ganancia: row.get(5)?,
        }),
    ).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(items)
}