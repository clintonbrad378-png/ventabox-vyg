//! Enganche de ventas y anulaciones con el módulo «Vuelve y gana».
//!
//! Todas las funciones reciben `&rusqlite::Connection` y NO abren
//! transacciones propias: se ejecutan dentro de la transacción de
//! `crear_venta`, `deshacer_venta` o `resetear_ventas_dia`
//! (`Database::with_transaction`, que no es reentrante).
//!
//! Convención FIFO al anular: se reconstruyen las capas de puntos del cliente
//! en orden de `id` de sus movimientos. Los canjes consumen primero los puntos
//! más antiguos disponibles; los vencimientos expiran lo disponible; las
//! reversiones previas eliminan su lote y cancelan capas disponibles/deuda.
//! Al revertir una venta se revierte `original - vencido` de su lote (incluye
//! lo consumido por canjes y lo que cubrió deuda previa). Los canjes ajenos a
//! la venta no generan aviso; solo un canje que consumió su lote o un saldo
//! final negativo lo hacen.

use rusqlite::{Connection, OptionalExtension};

use super::clientes::obtener_cliente;
use super::config::modulo_activo;
use super::puntos::{
    fecha_posterior_a, fin_de_vigencia, normalizar_fecha, procesar_vencimiento_cliente,
    registrar_compra, ResultadoSuma, TIPO_CANJE, TIPO_CORRECCION, TIPO_REVERSION, TIPO_SUMA,
    TIPO_VENCIMIENTO,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ResultadoReversion {
    pub cliente_id: i64,
    pub puntos_revertidos: i64,
    pub saldo_final: i64,
    pub vencen_en: Option<String>,
    pub aviso_id: Option<i64>,
}

/// Aplica los puntos de una venta recién creada, dentro de su transacción.
///
/// Devuelve `Ok(None)` sin tocar nada si el módulo está desactivado, si la
/// venta es a crédito o si no trae cliente VYG. Con cliente VYG registra
/// siempre el movimiento `suma` (aunque la compra sume 0 puntos) y reinicia
/// el plazo según el saldo resultante.
pub(crate) fn aplicar_puntos_venta(
    conn: &Connection,
    venta_id: i64,
    vyg_cliente_id: Option<i64>,
    modo_pago: &str,
    items: &[(i64, f64)],
    usuario: &str,
    fecha: &str,
) -> Result<Option<ResultadoSuma>, String> {
    if !modulo_activo(conn)? {
        return Ok(None);
    }
    if modo_pago.trim().eq_ignore_ascii_case("credito") {
        return Ok(None);
    }
    let Some(cliente_id) = vyg_cliente_id else {
        return Ok(None);
    };
    let usuario = usuario.trim();
    let usuario = if usuario.is_empty() { "sistema" } else { usuario };
    let resultado = registrar_compra(conn, cliente_id, venta_id, items, usuario, fecha)?;
    Ok(Some(resultado))
}

const PREMIO_SIN_CANJE_RELACIONADO: &str = "Ninguno (sin canje relacionado con la venta)";
const PREMIO_SIN_DESCRIPCION: &str = "Canje sin descripción";

/// Lote de puntos de una compra para reconstruir el consumo FIFO.
///
/// `original` son los puntos que sumó la venta. `disponible` es lo que aún no
/// se consumió ni venció; `consumido` acumula lo usado por canjes (que sí se
/// revierte si se anula la venta); `vencido` lo expirado (que no se revierte).
/// `canjes` guarda las descripciones de los canjes que consumieron este lote
/// en orden cronológico (orden de `id` de los movimientos).
#[derive(Debug, Clone)]
struct LotePuntos {
    venta_id: Option<i64>,
    original: i64,
    disponible: i64,
    consumido: i64,
    vencido: i64,
    canjes: Vec<String>,
}

/// Reconstruye las capas de puntos de un cliente procesando sus movimientos
/// en orden de `id` (antes de la reversión actual):
/// - `suma`: crea un lote; si hay deuda previa (saldo negativo), primero la
///   cubre y solo el resto queda disponible (M2).
/// - `canje`: consume lotes disponibles FIFO y anota el consumo por lote.
/// - `vencimiento`: marca como vencido todo lo disponible de cada lote.
/// - `reversion` previa: elimina el lote de esa venta y descuenta su importe
///   cancelando capas disponibles FIFO y luego deuda.
/// - `correccion`: ajusta saldo/disponibilidad sin contar como canje.
fn reconstruir_lotes_fifo(
    conn: &Connection,
    cliente_id: i64,
) -> Result<Vec<LotePuntos>, String> {
    let movimientos: Vec<(Option<i64>, String, i64, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT venta_id, tipo, puntos, descripcion
                 FROM vyg_movimientos
                 WHERE cliente_id = ?1
                 ORDER BY id ASC",
            )
            .map_err(|e| e.to_string())?;
        let filas = stmt
            .query_map(rusqlite::params![cliente_id], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(|e| e.to_string())?;
        let mut lista = Vec::new();
        for fila in filas {
            lista.push(fila.map_err(|e| e.to_string())?);
        }
        lista
    };

    let mut lotes: Vec<LotePuntos> = Vec::new();
    let mut deuda: i64 = 0;

    for (venta_id, tipo, puntos, descripcion) in movimientos {
        match tipo.as_str() {
            TIPO_SUMA => {
                let original = puntos.max(0);
                let cubierto = original.min(deuda);
                deuda -= cubierto;
                lotes.push(LotePuntos {
                    venta_id,
                    original,
                    disponible: original - cubierto,
                    consumido: 0,
                    vencido: 0,
                    canjes: Vec::new(),
                });
            }
            TIPO_CANJE => {
                let mut restante = (-puntos).max(0);
                for lote in lotes.iter_mut() {
                    if restante == 0 {
                        break;
                    }
                    let toma = lote.disponible.min(restante);
                    if toma > 0 {
                        lote.disponible -= toma;
                        lote.consumido += toma;
                        lote.canjes.push(descripcion.clone());
                        restante -= toma;
                    }
                }
                deuda += restante;
            }
            TIPO_VENCIMIENTO => {
                for lote in lotes.iter_mut() {
                    if lote.disponible > 0 {
                        lote.vencido += lote.disponible;
                        lote.disponible = 0;
                    }
                }
            }
            TIPO_REVERSION => {
                let mut restante = (-puntos).max(0);
                if let Some(venta_revertida) = venta_id {
                    if let Some(indice) = lotes
                        .iter()
                        .position(|lote| lote.venta_id == Some(venta_revertida))
                    {
                        let lote = lotes.remove(indice);
                        restante = (restante - lote.disponible).max(0);
                    }
                }
                for lote in lotes.iter_mut() {
                    if restante == 0 {
                        break;
                    }
                    let toma = lote.disponible.min(restante);
                    if toma > 0 {
                        lote.disponible -= toma;
                        restante -= toma;
                    }
                }
                deuda += restante;
            }
            TIPO_CORRECCION => {
                if puntos > 0 {
                    let cubierto = puntos.min(deuda);
                    deuda -= cubierto;
                    lotes.push(LotePuntos {
                        venta_id: None,
                        original: puntos,
                        disponible: puntos - cubierto,
                        consumido: 0,
                        vencido: 0,
                        canjes: Vec::new(),
                    });
                } else if puntos < 0 {
                    let mut restante = -puntos;
                    for lote in lotes.iter_mut() {
                        if restante == 0 {
                            break;
                        }
                        let toma = lote.disponible.min(restante);
                        if toma > 0 {
                            lote.disponible -= toma;
                            restante -= toma;
                        }
                    }
                    deuda += restante;
                }
            }
            _ => {}
        }
    }

    Ok(lotes)
}

/// Descripciones únicas de canjes en orden cronológico para
/// `premio_canjeado` (se unen luego con `", "`).
fn premios_unicos(canjes: &[String]) -> Vec<String> {
    let mut premios: Vec<String> = Vec::new();
    for descripcion in canjes {
        if descripcion.trim().is_empty() {
            continue;
        }
        if !premios.iter().any(|p| p == descripcion) {
            premios.push(descripcion.clone());
        }
    }
    premios
}

/// Revierte los puntos de una venta anulada, dentro de su transacción.
///
/// Devuelve `Ok(None)` si la venta nunca sumó puntos (sin cliente VYG,
/// crédito, etc.). Si la venta ya fue revertida devuelve error (integridad
/// por índice único `(venta_id, tipo)`). Con el módulo desactivado NO se omite
/// la reversión: si la venta tiene un movimiento `suma`, sus puntos se
/// revierten igualmente.
///
/// Reglas:
/// - Antes de revertir procesa vencimientos a la fecha de anulación.
/// - Reconstruye las capas FIFO del cliente en orden de `id` (ver
///   `reconstruir_lotes_fifo`) antes de insertar la reversión actual y del
///   vencimiento que pueda generar el recálculo del plazo (orden B1).
/// - `puntos_revertidos = original - vencido` del lote de esta venta: lo que
///   quedó disponible, lo consumido por canjes o lo que cubrió deuda previa se
///   revierte; lo ya vencido no se descuenta otra vez.
/// - El movimiento `reversion` se registra siempre, aunque sean 0 puntos. El
///   saldo puede quedar negativo y no se bloquea la anulación.
/// - Se crea un aviso `revision` pendiente en `vyg_avisos` (solo con
///   `puntos_revertidos > 0`) cuando algún `canje` consumió puntos de esta
///   venta o cuando el saldo final queda negativo. Si lo motivó un canje de la
///   venta, `premio_canjeado` une las descripciones únicas de esos canjes en
///   orden cronológico separadas por `", "` (B2). Si solo lo motivó el saldo
///   negativo sin canje asociado a la venta, se usa
///   `PREMIO_SIN_CANJE_RELACIONADO` y la descripción lo explica.
/// - Si el saldo restante es positivo se recalcula el plazo con la compra
///   (`suma`) válida más reciente que no tenga `reversion`; si no queda
///   ninguna compra válida, se usa la `correccion` positiva más reciente
///   (B4); si tampoco existe, se fija el plazo desde la fecha de anulación.
///   Si la fecha de referencia ya pasó respecto a la anulación, los puntos
///   restantes vencen en el acto (movimiento `vencimiento`), sin revivir
///   puntos vencidos. `vencen_en` queda `NULL` solo si el saldo final es
///   `<= 0` (o si venció en el recálculo).
pub(crate) fn revertir_puntos_venta(
    conn: &Connection,
    venta_id: i64,
    usuario: &str,
    fecha: &str,
) -> Result<Option<ResultadoReversion>, String> {
    let fecha = normalizar_fecha(fecha)?;
    let usuario = usuario.trim();
    let usuario = if usuario.is_empty() { "sistema" } else { usuario };

    let suma: Option<i64> = conn
        .query_row(
            "SELECT cliente_id
             FROM vyg_movimientos
             WHERE venta_id = ?1 AND tipo = ?2",
            rusqlite::params![venta_id, TIPO_SUMA],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(cliente_id) = suma else {
        return Ok(None);
    };

    let reversion_existente: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM vyg_movimientos
             WHERE venta_id = ?1 AND tipo = ?2",
            rusqlite::params![venta_id, TIPO_REVERSION],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if reversion_existente > 0 {
        return Err(format!("La venta #{} ya fue revertida en puntos", venta_id));
    }

    // Los puntos vencidos se procesan antes de revertir.
    procesar_vencimiento_cliente(conn, cliente_id, usuario, &fecha)?;

    // Reconstrucción FIFO antes de insertar la reversión actual y del
    // vencimiento que pueda generar el recálculo del plazo (orden B1): ese
    // vencimiento posterior no debe alterar la atribución de canjes.
    let lotes = reconstruir_lotes_fifo(conn, cliente_id)?;
    let objetivo = lotes
        .iter()
        .find(|lote| lote.venta_id == Some(venta_id))
        .ok_or_else(|| {
            format!(
                "No se encontró el movimiento de puntos de la venta #{}",
                venta_id
            )
        })?;

    // Lo vencido de esta venta ya no está en el saldo; el resto (disponible,
    // consumido por canjes o usado para cubrir deuda previa) se revierte.
    let puntos_revertidos = (objetivo.original - objetivo.vencido).max(0);
    let canje_consumio_venta = objetivo.consumido > 0;
    let premios = premios_unicos(&objetivo.canjes);

    let saldo_actual: i64 = conn
        .query_row(
            "SELECT saldo_puntos FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![cliente_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Cliente no encontrado".to_string())?;

    let mut saldo_final = saldo_actual - puntos_revertidos;

    // El movimiento `reversion` se registra SIEMPRE (aunque sean 0 puntos).
    let descripcion_reversion = format!("Anulación de venta #{}", venta_id);
    match conn.execute(
        "INSERT INTO vyg_movimientos
            (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            cliente_id,
            venta_id,
            TIPO_REVERSION,
            -puntos_revertidos,
            saldo_final,
            descripcion_reversion,
            usuario,
            fecha
        ],
    ) {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            return Err(format!("La venta #{} ya fue revertida en puntos", venta_id));
        }
        Err(e) => return Err(e.to_string()),
    }

    // Recálculo del plazo con la compra válida más reciente que quede.
    let mut vencen_en: Option<String> = None;
    if saldo_final > 0 {
        let ultima_suma: Option<String> = conn
            .query_row(
                "SELECT m.created_at
                 FROM vyg_movimientos m
                 WHERE m.cliente_id = ?1
                   AND m.tipo = ?2
                   AND m.venta_id IS NOT NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM vyg_movimientos r
                       WHERE r.cliente_id = m.cliente_id
                         AND r.venta_id = m.venta_id
                         AND r.tipo = ?3
                   )
                 ORDER BY m.created_at DESC, m.id DESC
                 LIMIT 1",
                rusqlite::params![cliente_id, TIPO_SUMA, TIPO_REVERSION],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        // Sin compras válidas, los puntos restantes pueden venir de una
        // corrección positiva (B4). Si tampoco hay corrección, se usa la
        // fecha de anulación para no dejar saldo positivo sin vencimiento.
        let fecha_referencia = match ultima_suma {
            Some(fecha_compra) => fecha_compra,
            None => conn
                .query_row(
                    "SELECT created_at
                     FROM vyg_movimientos
                     WHERE cliente_id = ?1
                       AND tipo = ?2
                       AND puntos > 0
                     ORDER BY created_at DESC, id DESC
                     LIMIT 1",
                    rusqlite::params![cliente_id, TIPO_CORRECCION],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(|e| e.to_string())?
                .unwrap_or_else(|| fecha.clone()),
        };
        let nuevo_vencimiento = fin_de_vigencia(&fecha_referencia)?;
        if fecha_posterior_a(&fecha, &nuevo_vencimiento)? {
            // No se reviven puntos vencidos: el saldo restante vence en el acto.
            conn.execute(
                "INSERT INTO vyg_movimientos
                    (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                 VALUES (?1, NULL, ?2, ?3, 0, 'Vencimiento de puntos', ?4, ?5)",
                rusqlite::params![
                    cliente_id,
                    TIPO_VENCIMIENTO,
                    -saldo_final,
                    usuario,
                    fecha
                ],
            )
            .map_err(|e| e.to_string())?;
            saldo_final = 0;
            vencen_en = None;
        } else {
            vencen_en = Some(nuevo_vencimiento);
        }
    }

    // Aviso de revisión solo si se revirtieron puntos y (un canje consumió
    // puntos de esta venta o el saldo final quedó negativo). Un canje ajeno a
    // la venta no debe generar aviso.
    let mut aviso_id: Option<i64> = None;
    if puntos_revertidos > 0 && (canje_consumio_venta || saldo_final < 0) {
        let premio_canjeado = if canje_consumio_venta {
            if premios.is_empty() {
                PREMIO_SIN_DESCRIPCION.to_string()
            } else {
                premios.join(", ")
            }
        } else {
            PREMIO_SIN_CANJE_RELACIONADO.to_string()
        };
        let cliente = obtener_cliente(conn, cliente_id)?
            .ok_or_else(|| "Cliente no encontrado".to_string())?;
        let detalle_canje = if canje_consumio_venta {
            format!("premio canjeado: {}", premio_canjeado)
        } else {
            format!(
                "sin canje asociado a la venta anulada; premio canjeado: {}",
                premio_canjeado
            )
        };
        let descripcion = format!(
            "Cliente {} ({}): se anuló la venta #{}; se revirtieron {} puntos; {}; saldo actual: {}; usuario: {}; fecha: {}",
            cliente.nombre,
            cliente.telefono,
            venta_id,
            puntos_revertidos,
            detalle_canje,
            saldo_final,
            usuario,
            fecha
        );
        conn.execute(
            "INSERT INTO vyg_avisos
                (cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                 premio_canjeado, saldo_actual, estado, usuario, created_at)
             VALUES (?1, ?2, 'revision', ?3, ?4, ?5, ?6, 'pendiente', ?7, ?8)",
            rusqlite::params![
                cliente_id,
                venta_id,
                descripcion,
                puntos_revertidos,
                premio_canjeado,
                saldo_final,
                usuario,
                fecha
            ],
        )
        .map_err(|e| e.to_string())?;
        aviso_id = Some(conn.last_insert_rowid());
    }

    conn.execute(
        "UPDATE vyg_clientes
         SET saldo_puntos = ?1, vencen_en = ?2, updated_at = ?3
         WHERE id = ?4",
        rusqlite::params![saldo_final, vencen_en, fecha, cliente_id],
    )
    .map_err(|e| e.to_string())?;

    Ok(Some(ResultadoReversion {
        cliente_id,
        puntos_revertidos,
        saldo_final,
        vencen_en,
        aviso_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::vuelve_y_gana::clientes::{crear_cliente, obtener_cliente};
    use crate::vuelve_y_gana::config::set_modulo_activo;
    use crate::vuelve_y_gana::puntos::{
        marcar_producto_sin_puntos, procesar_vencimiento_cliente, TIPO_VENCIMIENTO,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    fn db_temporal(nombre: &str) -> (Database, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "vyg_vent_{}_{}",
            nombre,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    fn limpiar(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    fn crear_cliente_prueba(conn: &Connection, telefono: &str) -> i64 {
        crear_cliente(conn, telefono, "Cliente Prueba", "2026-01-01 09:00:00").unwrap()
    }

    fn activar_modulo(conn: &Connection) {
        set_modulo_activo(conn, true).unwrap();
    }

    fn contar_movimientos(conn: &Connection, cliente_id: i64, tipo: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_movimientos WHERE cliente_id = ?1 AND tipo = ?2",
            rusqlite::params![cliente_id, tipo],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn contar_todos_los_movimientos(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM vyg_movimientos", [], |r| r.get(0))
            .unwrap()
    }

    fn contar_avisos(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM vyg_avisos", [], |r| r.get(0))
            .unwrap()
    }

    /// Último movimiento del cliente con ese tipo:
    /// `(id, venta_id, puntos, saldo_despues, descripcion, usuario, created_at)`.
    fn movimiento_por_tipo(
        conn: &Connection,
        cliente_id: i64,
        tipo: &str,
    ) -> (i64, Option<i64>, i64, i64, String, String, String) {
        conn.query_row(
            "SELECT id, venta_id, puntos, saldo_despues, descripcion, usuario, created_at
             FROM vyg_movimientos
             WHERE cliente_id = ?1 AND tipo = ?2
             ORDER BY id DESC LIMIT 1",
            rusqlite::params![cliente_id, tipo],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .unwrap()
    }

    fn crear_producto_con_stock(
        conn: &Connection,
        nombre: &str,
        costo: f64,
        precio_venta: f64,
        stock: f64,
        fecha: &str,
    ) -> i64 {
        conn.execute(
            "INSERT INTO products (nombre, precio_unitario, cantidad_general, unidad_medida, activo, created_at, updated_at)
             VALUES (?1, ?2, 0, 'Unidades', 1, ?3, ?3)",
            rusqlite::params![nombre, costo, fecha],
        )
        .unwrap();
        let product_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at)
             VALUES (?1, ?2, 0, ?3, 'Unidades', ?4)",
            rusqlite::params![product_id, stock, precio_venta, fecha],
        )
        .unwrap();
        product_id
    }

    fn crear_venta_con_item(
        conn: &Connection,
        product_id: i64,
        cantidad: f64,
        precio_venta: f64,
        dependiente: &str,
        fecha: &str,
    ) -> i64 {
        let total = crate::util::r2(precio_venta * cantidad);
        conn.execute(
            "INSERT INTO sales (total, dependiente, modo_pago, monto_transferencia, monto_efectivo, estado, cliente, created_at)
             VALUES (?1, ?2, 'efectivo', 0, ?1, 'completada', '', ?3)",
            rusqlite::params![total, dependiente, fecha],
        )
        .unwrap();
        let sale_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO sale_items (sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
             VALUES (?1, ?2, ?3, ?4, ?5, 0, ?5)",
            rusqlite::params![sale_id, product_id, cantidad, precio_venta, total],
        )
        .unwrap();
        conn.execute(
            "UPDATE store_inventory SET cantidad = cantidad - ?1, updated_at = ?2 WHERE product_id = ?3",
            rusqlite::params![cantidad, fecha, product_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO movements (tipo, descripcion, product_id, cantidad, referencia_id, created_at)
             VALUES ('sale', ?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![
                format!("Venta #{}: {}x", sale_id, cantidad),
                product_id,
                cantidad,
                sale_id,
                fecha
            ],
        )
        .unwrap();
        sale_id
    }

    /// Inserta un canje como dato de prueba (en Fase 3 aún no hay comando de
    /// canje) y deja el saldo/plazo del cliente como lo dejaría el canje.
    fn insertar_canje(
        conn: &Connection,
        cliente_id: i64,
        puntos: i64,
        premio: &str,
        usuario: &str,
        fecha: &str,
        saldo_despues: i64,
    ) -> i64 {
        conn.execute(
            "INSERT INTO vyg_movimientos
                (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
             VALUES (?1, NULL, 'canje', ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![cliente_id, -puntos, saldo_despues, premio, usuario, fecha],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        conn.execute(
            "UPDATE vyg_clientes SET saldo_puntos = ?1, vencen_en = NULL, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![saldo_despues, fecha, cliente_id],
        )
        .unwrap();
        id
    }

    type FilaAviso = (
        i64,
        i64,
        Option<i64>,
        String,
        String,
        i64,
        String,
        i64,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
    );

    fn stock_de(conn: &Connection, product_id: i64) -> f64 {
        conn.query_row(
            "SELECT cantidad FROM store_inventory WHERE product_id = ?1",
            rusqlite::params![product_id],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn vigencia_hasta_fin_dia_15_local() {
        let (db, dir) = db_temporal("vigencia_fin_dia");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1001");

            let r = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.puntos_sumados, 2);
            assert_eq!(r.saldo_final, 2);
            assert_eq!(r.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // A las 23:59:59 del día 15 aún valen.
            let antes = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-16 23:59:59",
            )
            .unwrap();
            assert_eq!(antes, 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 0);

            // A las 00:00:00 del día siguiente vencen y registran movimiento.
            let vencidos = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-17 00:00:00",
            )
            .unwrap();
            assert_eq!(vencidos, 2);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_VENCIMIENTO);
            assert_eq!(venta_id, None);
            assert_eq!(puntos, -2);
            assert_eq!(saldo, 0);
            assert_eq!(usuario, "sistema");
            assert_eq!(created_at, "2026-01-17 00:00:00");

            // El movimiento `suma` guarda fecha y usuario.
            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_SUMA);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, 2);
            assert_eq!(saldo, 2);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-01 10:00:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn compra_sin_puntos_registra_suma_cero_y_reinicia_plazo() {
        let (db, dir) = db_temporal("suma_cero");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1002");
            marcar_producto_sin_puntos(&conn, 2, "dueno", "2026-01-01 09:00:00").unwrap();

            let r1 = aplicar_puntos_venta(
                &conn,
                10,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero1",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.puntos_sumados, 2);
            assert_eq!(r1.saldo_final, 2);
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Compra solo con productos sin puntos: 0 puntos, movimiento
            // `suma` con venta_id y plazo reiniciado por el saldo previo.
            let r2 = aplicar_puntos_venta(
                &conn,
                11,
                Some(cliente_id),
                "efectivo",
                &[(2, 500.0)],
                "cajero2",
                "2026-01-10 09:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.puntos_sumados, 0);
            assert_eq!(r2.puntos_vencidos, 0);
            assert_eq!(r2.saldo_final, 2);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));

            let (puntos, saldo, usuario, created_at): (i64, i64, String, String) = conn
                .query_row(
                    "SELECT puntos, saldo_despues, usuario, created_at
                     FROM vyg_movimientos
                     WHERE venta_id = 11 AND tipo = 'suma'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(puntos, 0);
            assert_eq!(saldo, 2);
            assert_eq!(usuario, "cajero2");
            assert_eq!(created_at, "2026-01-10 09:00:00");

            // Dos compras en días distintos = dos movimientos `suma` (base
            // para contar compras/«volvió»).
            let sumas: Vec<(Option<i64>, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT venta_id, created_at FROM vyg_movimientos
                         WHERE cliente_id = ?1 AND tipo = 'suma' ORDER BY id",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map(rusqlite::params![cliente_id], |r| {
                        Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, String>(1)?))
                    })
                    .unwrap();
                filas.map(|r| r.unwrap()).collect()
            };
            assert_eq!(
                sumas,
                vec![
                    (Some(10), "2026-01-01 10:00:00".to_string()),
                    (Some(11), "2026-01-10 09:00:00".to_string()),
                ]
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn no_se_procesa_dos_veces_misma_venta_con_y_sin_puntos() {
        let (db, dir) = db_temporal("no_doble");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1003");
            marcar_producto_sin_puntos(&conn, 2, "dueno", "2026-01-01 09:00:00").unwrap();

            // Con puntos: el segundo intento falla y no duplica nada.
            aplicar_puntos_venta(
                &conn,
                10,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            let err = aplicar_puntos_venta(
                &conn,
                10,
                Some(cliente_id),
                "efectivo",
                &[(1, 500.0)],
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap_err();
            assert_eq!(err, "La venta #10 ya fue registrada en puntos");
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);

            // Con 0 puntos: también bloquea el segundo intento y conserva el
            // plazo del primero.
            aplicar_puntos_venta(
                &conn,
                11,
                Some(cliente_id),
                "efectivo",
                &[(2, 500.0)],
                "cajero",
                "2026-01-10 09:00:00",
            )
            .unwrap()
            .unwrap();
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));
            let err = aplicar_puntos_venta(
                &conn,
                11,
                Some(cliente_id),
                "efectivo",
                &[(2, 500.0)],
                "cajero",
                "2026-01-12 09:00:00",
            )
            .unwrap_err();
            assert_eq!(err, "La venta #11 ya fue registrada en puntos");
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 2);
            let movs_11: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos
                     WHERE venta_id = 11 AND tipo = 'suma'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movs_11, 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_simple_revierte_y_no_permite_doble_reversion() {
        let (db, dir) = db_temporal("anulacion_simple");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1005");
            marcar_producto_sin_puntos(&conn, 2, "dueno", "2026-01-01 09:00:00").unwrap();
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();

            let rev = revertir_puntos_venta(&conn, 1, "supervisor", "2026-01-02 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(
                rev,
                ResultadoReversion {
                    cliente_id,
                    puntos_revertidos: 2,
                    saldo_final: 0,
                    vencen_en: None,
                    aviso_id: None,
                }
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let updated_at: String = conn
                .query_row(
                    "SELECT updated_at FROM vyg_clientes WHERE id = ?1",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(updated_at, "2026-01-02 10:00:00");

            let (_, venta_id, puntos, saldo, descripcion, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, -2);
            assert_eq!(saldo, 0);
            assert!(!descripcion.is_empty());
            assert_eq!(usuario, "supervisor");
            assert_eq!(created_at, "2026-01-02 10:00:00");

            // Segunda reversión de la misma venta: error de integridad.
            let err = revertir_puntos_venta(&conn, 1, "supervisor", "2026-01-03 10:00:00")
                .unwrap_err();
            assert_eq!(err, "La venta #1 ya fue revertida en puntos");
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
            assert_eq!(obtener_cliente(&conn, cliente_id).unwrap().unwrap().saldo_puntos, 0);

            // Venta que nunca sumó puntos (p. ej. crédito/sin cliente): None.
            assert_eq!(
                revertir_puntos_venta(&conn, 999, "supervisor", "2026-01-03 10:00:00").unwrap(),
                None
            );

            // Venta con 0 puntos: la reversión se registra con 0 y bloquea doble.
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(2, 500.0)],
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap()
            .unwrap();
            let rev0 = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-05 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev0.puntos_revertidos, 0);
            assert_eq!(rev0.saldo_final, 0);
            assert_eq!(rev0.vencen_en, None);
            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, 0);
            assert_eq!(saldo, 0);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-05 10:00:00");
            assert_eq!(
                revertir_puntos_venta(&conn, 2, "cajero", "2026-01-06 10:00:00").unwrap_err(),
                "La venta #2 ya fue revertida en puntos"
            );
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 2);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_de_puntos_ya_vencidos_no_descuenta_dos_veces() {
        let (db, dir) = db_temporal("anular_vencidos");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1006");

            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Vence el 16/01 23:59:59; al 17/01 se registra vencimiento -2.
            let vencidos = procesar_vencimiento_cliente(
                &conn,
                cliente_id,
                "sistema",
                "2026-01-17 00:00:00",
            )
            .unwrap();
            assert_eq!(vencidos, 2);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 1);

            // Compra nueva posterior (20/01): 4 puntos vigentes.
            let r2 = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 200.0)],
                "cajero",
                "2026-01-20 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.saldo_final, 4);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-02-04 23:59:59"));

            // Anular la venta 1 (ya vencida): reversión con 0 puntos, no
            // descuenta del saldo ni toca los puntos vigentes de la venta 2.
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-21 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 0);
            assert_eq!(rev.saldo_final, 4);
            assert_eq!(rev.vencen_en.as_deref(), Some("2026-02-04 23:59:59"));
            assert_eq!(rev.aviso_id, None);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 4);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-02-04 23:59:59"));

            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, 0);
            assert_eq!(saldo, 4);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-21 10:00:00");

            // No se creó ni tocó otro vencimiento y la venta 2 sigue intacta.
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 1);
            let suma2: (i64, i64) = conn
                .query_row(
                    "SELECT puntos, saldo_despues FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = 'suma'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(suma2, (4, 4));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn recalculo_de_plazo_al_anular() {
        let (db, dir) = db_temporal("recalculo_plazo");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);

            // Caso 1: al anular la última compra, el plazo pasa a la compra
            // válida anterior. Como esa fecha ya pasó respecto a la anulación,
            // los puntos restantes vencen en el acto (sin revivir vencidos).
            let c1 = crear_cliente_prueba(&conn, "555-1007");
            aplicar_puntos_venta(
                &conn,
                1,
                Some(c1),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                2,
                Some(c1),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-10 09:00:00",
            )
            .unwrap()
            .unwrap();
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-18 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 2);
            assert_eq!(rev.saldo_final, 0);
            assert_eq!(rev.vencen_en, None);
            let cli = obtener_cliente(&conn, c1).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);

            let (_, v, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, c1, TIPO_VENCIMIENTO);
            assert_eq!(v, None);
            assert_eq!(puntos, -2);
            assert_eq!(saldo, 0);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-18 10:00:00");

            let (reversion_id, reversion_puntos, reversion_saldo): (i64, i64, i64) = conn
                .query_row(
                    "SELECT id, puntos, saldo_despues FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = 'reversion'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(reversion_puntos, -2);
            assert_eq!(reversion_saldo, 2, "saldo justo tras revertir");
            let vencimiento_id: i64 = conn
                .query_row(
                    "SELECT id FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![c1],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(vencimiento_id > reversion_id);

            // Caso 2: al anular, el plazo recalculado aún no ha vencido.
            let c2 = crear_cliente_prueba(&conn, "555-1008");
            aplicar_puntos_venta(
                &conn,
                3,
                Some(c2),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                4,
                Some(c2),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-10 09:00:00",
            )
            .unwrap()
            .unwrap();
            let rev = revertir_puntos_venta(&conn, 4, "cajero", "2026-01-12 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 2);
            assert_eq!(rev.saldo_final, 2);
            assert_eq!(rev.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            let cli = obtener_cliente(&conn, c2).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(contar_movimientos(&conn, c2, TIPO_VENCIMIENTO), 0);

            // Caso 3: anular una compra anterior manteniendo la posterior: el
            // plazo queda según la compra posterior.
            let c3 = crear_cliente_prueba(&conn, "555-1009");
            aplicar_puntos_venta(
                &conn,
                5,
                Some(c3),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                6,
                Some(c3),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-10 09:00:00",
            )
            .unwrap()
            .unwrap();
            let rev = revertir_puntos_venta(&conn, 5, "cajero", "2026-01-12 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 2);
            assert_eq!(rev.saldo_final, 2);
            assert_eq!(rev.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));
            let cli = obtener_cliente(&conn, c3).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 2);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-25 23:59:59"));
            assert_eq!(contar_movimientos(&conn, c3, TIPO_VENCIMIENTO), 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_tras_canje_crea_aviso_y_permite_saldo_negativo() {
        let (db, dir) = db_temporal("anulacion_canje");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-1010",
                "Ana Pérez",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            let r = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.puntos_sumados, 100);
            assert_eq!(r.saldo_final, 100);
            assert_eq!(r.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Canje simulado como dato de prueba: 100 puntos por «Premio 100».
            let canje_id = insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-05 10:00:00",
                0,
            );
            assert_eq!(obtener_cliente(&conn, cliente_id).unwrap().unwrap().saldo_puntos, 0);

            // La anulación procede (no se bloquea) y deja saldo negativo.
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-06 12:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.cliente_id, cliente_id);
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, -100);
            assert_eq!(rev.vencen_en, None);
            let aviso_id = rev.aviso_id.expect("debe crear aviso de revisión");

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -100);
            assert_eq!(cli.vencen_en, None);

            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, -100);
            assert_eq!(saldo, -100);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-06 12:00:00");

            // El movimiento canje de prueba sigue intacto.
            let canje_desc: String = conn
                .query_row(
                    "SELECT descripcion FROM vyg_movimientos WHERE id = ?1 AND tipo = 'canje'",
                    rusqlite::params![canje_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(canje_desc, "Premio 100");

            // Verificar el aviso pendiente.
            let aviso: FilaAviso = conn
                .query_row(
                    "SELECT id, cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                            premio_canjeado, saldo_actual, estado, usuario, created_at,
                            resuelto_por, resolucion, resuelto_en
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                            r.get(13)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(aviso.0, aviso_id);
            assert_eq!(aviso.1, cliente_id);
            assert_eq!(aviso.2, Some(1));
            assert_eq!(aviso.3, "revision");
            assert!(aviso.4.contains("Ana Pérez"));
            assert!(aviso.4.contains("555-1010"));
            assert!(aviso.4.contains("venta #1"));
            assert!(aviso.4.contains("100"));
            assert!(aviso.4.contains("Premio 100"));
            assert!(aviso.4.contains("-100"));
            assert!(aviso.4.contains("cajero"));
            assert!(aviso.4.contains("2026-01-06 12:00:00"));
            assert_eq!(aviso.5, 100);
            assert_eq!(aviso.6, "Premio 100");
            assert_eq!(aviso.7, -100);
            assert_eq!(aviso.8, "pendiente");
            assert_eq!(aviso.9, "cajero");
            assert_eq!(aviso.10, "2026-01-06 12:00:00");
            assert_eq!(aviso.11, "");
            assert_eq!(aviso.12, "");
            assert_eq!(aviso.13, None);

            // Nueva compra con saldo negativo: suma pero sigue sin vencimiento.
            let r2 = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-07 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.puntos_sumados, 2);
            assert_eq!(r2.saldo_final, -98);
            assert_eq!(r2.vencen_en, None);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -98);
            assert_eq!(cli.vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_tras_canje_con_vencimiento_posterior_revierte_y_avisa() {
        let (db, dir) = db_temporal("canje_vencimiento_posterior");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-1030",
                "Cliente Canje Vencido",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // Venta #1: +100 el 01/01; vence 16/01 23:59:59.
            let r1 = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.saldo_final, 100);
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Canje de los 100 el 02/01: saldo 0 y sin plazo.
            let canje_id = insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-02 10:00:00",
                0,
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);

            // Venta #2: +2 el 03/01; vence 18/01 23:59:59.
            let r2 = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-03 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.saldo_final, 2);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-01-18 23:59:59"));

            // Vencimiento de esos 2 puntos el 19/01 (posterior a la venta #1).
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-19 00:00:00",
                )
                .unwrap(),
                2
            );
            let vencimiento_antes: (i64, i64, Option<i64>) = conn
                .query_row(
                    "SELECT id, puntos, venta_id FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = ?2
                     ORDER BY id LIMIT 1",
                    rusqlite::params![cliente_id, TIPO_VENCIMIENTO],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(vencimiento_antes.1, -2);
            assert_eq!(vencimiento_antes.2, None);
            let suma2_antes: (i64, i64, i64) = conn
                .query_row(
                    "SELECT id, puntos, saldo_despues FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = ?1",
                    rusqlite::params![TIPO_SUMA],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();

            // Anular la venta #1 el 20/01: el canje consumió sus 100 puntos
            // (aunque después vencieran los 2 de la venta #2), así que se
            // revierten los 100 y se crea aviso.
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-20 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.cliente_id, cliente_id);
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, -100);
            assert_eq!(rev.vencen_en, None);
            let aviso_id = rev.aviso_id.expect("debe crear aviso de revisión");

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -100);
            assert_eq!(cli.vencen_en, None);

            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, -100);
            assert_eq!(saldo, -100);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-20 10:00:00");

            // El canje y los movimientos de la venta #2/vencimiento siguen intactos.
            let canje: (String, i64) = conn
                .query_row(
                    "SELECT descripcion, puntos FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![canje_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(canje, ("Premio 100".to_string(), -100));
            let vencimiento_despues: (i64, i64, Option<i64>) = conn
                .query_row(
                    "SELECT id, puntos, venta_id FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![vencimiento_antes.0],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(vencimiento_despues, vencimiento_antes);
            let suma2_despues: (i64, i64, i64) = conn
                .query_row(
                    "SELECT id, puntos, saldo_despues FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = ?1",
                    rusqlite::params![TIPO_SUMA],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(suma2_despues, suma2_antes);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 1);

            // Aviso pendiente con todos los campos esperados.
            let aviso: FilaAviso = conn
                .query_row(
                    "SELECT id, cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                            premio_canjeado, saldo_actual, estado, usuario, created_at,
                            resuelto_por, resolucion, resuelto_en
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                            r.get(13)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(aviso.0, aviso_id);
            assert_eq!(aviso.1, cliente_id);
            assert_eq!(aviso.2, Some(1));
            assert_eq!(aviso.3, "revision");
            assert!(aviso.4.contains("Cliente Canje Vencido"));
            assert!(aviso.4.contains("555-1030"));
            assert!(aviso.4.contains("venta #1"));
            assert!(aviso.4.contains("revirtieron 100 puntos"));
            assert!(aviso.4.contains("Premio 100"));
            assert!(aviso.4.contains("saldo actual: -100"));
            assert!(aviso.4.contains("cajero"));
            assert!(aviso.4.contains("2026-01-20 10:00:00"));
            assert_eq!(aviso.5, 100);
            assert_eq!(aviso.6, "Premio 100");
            assert_eq!(aviso.7, -100);
            assert_eq!(aviso.8, "pendiente");
            assert_eq!(aviso.9, "cajero");
            assert_eq!(aviso.10, "2026-01-20 10:00:00");
            assert_eq!(aviso.11, "");
            assert_eq!(aviso.12, "");
            assert_eq!(aviso.13, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_con_canje_parcial_y_vencimiento_posterior_revierte_solo_lo_canjeado() {
        let (db, dir) = db_temporal("canje_parcial_vencimiento");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-1031",
                "Cliente Parcial",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // Venta #1: +100 el 01/01; vence 16/01 23:59:59.
            let r1 = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.saldo_final, 100);
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Canje parcial: -30 el 02/01; quedan 70 con el mismo plazo.
            let canje_id = insertar_canje(
                &conn,
                cliente_id,
                30,
                "Premio parcial",
                "dueno",
                "2026-01-02 10:00:00",
                70,
            );
            conn.execute(
                "UPDATE vyg_clientes SET vencen_en = '2026-01-16 23:59:59' WHERE id = ?1",
                rusqlite::params![cliente_id],
            )
            .unwrap();

            // Vencimiento de los 70 restantes el 17/01.
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-17 00:00:00",
                )
                .unwrap(),
                70
            );
            let vencimiento_antes: (i64, i64, i64) = conn
                .query_row(
                    "SELECT id, puntos, saldo_despues FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = ?2",
                    rusqlite::params![cliente_id, TIPO_VENCIMIENTO],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(vencimiento_antes.1, -70);
            assert_eq!(vencimiento_antes.2, 0);

            // Anular la venta #1 el 20/01: solo se revierte lo consumido por
            // el canje (30); los 70 ya vencidos no se descuentan de nuevo.
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-20 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.cliente_id, cliente_id);
            assert_eq!(rev.puntos_revertidos, 30);
            assert_eq!(rev.saldo_final, -30);
            assert_eq!(rev.vencen_en, None);
            let aviso_id = rev.aviso_id.expect("debe crear aviso de revisión");

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -30);
            assert_eq!(cli.vencen_en, None);

            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(1));
            assert_eq!(puntos, -30);
            assert_eq!(saldo, -30);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-20 10:00:00");

            // El vencimiento de los 70 y el canje siguen intactos.
            let vencimiento_despues: (i64, i64, i64) = conn
                .query_row(
                    "SELECT id, puntos, saldo_despues FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![vencimiento_antes.0],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(vencimiento_despues, vencimiento_antes);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_VENCIMIENTO), 1);
            let canje: (String, i64) = conn
                .query_row(
                    "SELECT descripcion, puntos FROM vyg_movimientos WHERE id = ?1",
                    rusqlite::params![canje_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(canje, ("Premio parcial".to_string(), -30));

            // Aviso pendiente con todos los campos esperados.
            let aviso: FilaAviso = conn
                .query_row(
                    "SELECT id, cliente_id, venta_id, tipo, descripcion, puntos_revertidos,
                            premio_canjeado, saldo_actual, estado, usuario, created_at,
                            resuelto_por, resolucion, resuelto_en
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                            r.get(13)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(aviso.0, aviso_id);
            assert_eq!(aviso.1, cliente_id);
            assert_eq!(aviso.2, Some(1));
            assert_eq!(aviso.3, "revision");
            assert!(aviso.4.contains("Cliente Parcial"));
            assert!(aviso.4.contains("revirtieron 30 puntos"));
            assert!(aviso.4.contains("Premio parcial"));
            assert!(aviso.4.contains("saldo actual: -30"));
            assert_eq!(aviso.5, 30);
            assert_eq!(aviso.6, "Premio parcial");
            assert_eq!(aviso.7, -30);
            assert_eq!(aviso.8, "pendiente");
            assert_eq!(aviso.9, "cajero");
            assert_eq!(aviso.10, "2026-01-20 10:00:00");
            assert_eq!(aviso.11, "");
            assert_eq!(aviso.12, "");
            assert_eq!(aviso.13, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_anterior_al_ultimo_vencimiento_no_crea_aviso() {
        let (db, dir) = db_temporal("canje_antes_vencimiento");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1011");

            // Compra 1: +100 el 01/01 (vence 16/01 23:59:59).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Canje parcial de prueba: -50 el 02/01 (saldo 50, mismo plazo).
            insertar_canje(
                &conn,
                cliente_id,
                50,
                "Premio 50",
                "dueno",
                "2026-01-02 10:00:00",
                50,
            );
            conn.execute(
                "UPDATE vyg_clientes SET vencen_en = '2026-01-16 23:59:59' WHERE id = ?1",
                rusqlite::params![cliente_id],
            )
            .unwrap();
            // Al 17/01 vence el saldo restante (50): hay un `vencimiento`
            // posterior al canje.
            assert_eq!(
                procesar_vencimiento_cliente(&conn, cliente_id, "sistema", "2026-01-17 00:00:00")
                    .unwrap(),
                50
            );
            let ultimo_vencimiento: i64 = conn
                .query_row(
                    "SELECT MAX(id) FROM vyg_movimientos WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();

            // Compra 2: +2 el 20/01 (saldo 2, vence 04/02 23:59:59).
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-20 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Anular la compra 2: el único canje es anterior al último
            // vencimiento, por lo que no cuenta como canje vigente.
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-21 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 2);
            assert_eq!(rev.saldo_final, 0);
            assert_eq!(rev.aviso_id, None);
            let avisos: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_avisos", [], |r| r.get(0))
                .unwrap();
            assert_eq!(avisos, 0);
            assert!(ultimo_vencimiento > 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn deshacer_venta_en_restaura_stock_borra_venta_y_revierte_puntos() {
        let (db, dir) = db_temporal("deshacer_real");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1012");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Arroz", 50.0, 100.0, 5.0, &now);
            let sale_id =
                crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero Real", &now);
            assert_eq!(stock_de(&conn, product_id), 3.0);

            let r = aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero Real",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.saldo_final, 4);

            let msg = crate::commands::sales::deshacer_venta_en(&conn, sale_id).unwrap();
            assert!(
                msg.starts_with(&format!(
                    "Venta #{} deshecha: stock restaurado y $200.00 retirados de la caja",
                    sale_id
                )),
                "mensaje base alterado: {msg}"
            );
            assert!(msg.contains("Puntos revertidos: 4"));
            assert!(!msg.contains("aviso"));

            // Stock restaurado y venta/ítems/movimientos `sale` borrados.
            assert_eq!(stock_de(&conn, product_id), 5.0);
            let ventas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sales WHERE id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ventas, 0);
            let items: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sale_items WHERE sale_id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(items, 0);
            let sale_movs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'sale' AND referencia_id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(sale_movs, 0);
            let undo: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'undo'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(undo, 1);

            // Puntos revertidos.
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let (_, venta_id, puntos, saldo, _, usuario, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(sale_id));
            assert_eq!(puntos, -4);
            assert_eq!(saldo, 0);
            assert_eq!(usuario, "Cajero Real");

            // Tombstones propagados.
            let tomb_sales: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sync_tombstones WHERE tabla = 'sales' AND clave = ?1",
                    rusqlite::params![sale_id.to_string()],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tomb_sales, 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn deshacer_venta_en_con_modulo_desactivado_si_revierte_puntos() {
        let (db, dir) = db_temporal("deshacer_off");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1013");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Frijoles", 40.0, 100.0, 5.0, &now);
            let sale_id = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero", &now);
            aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();

            // Con el módulo desactivado, una venta que ya sumó puntos se
            // revierte igualmente al deshacerla.
            set_modulo_activo(&conn, false).unwrap();
            let msg = crate::commands::sales::deshacer_venta_en(&conn, sale_id).unwrap();
            assert!(msg.contains("Puntos revertidos: 4"), "mensaje: {msg}");

            assert_eq!(stock_de(&conn, product_id), 5.0);
            let ventas: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sales WHERE id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ventas, 0);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
            let (_, venta_id, puntos, saldo, _, _, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(sale_id));
            assert_eq!(puntos, -4);
            assert_eq!(saldo, 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn resetear_ventas_dia_en_revierte_puntos_y_conserva_comportamiento() {
        let (db, dir) = db_temporal("reset_dia");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1014");
            let hoy = chrono::Local::now().format("%Y-%m-%d").to_string();
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Azúcar", 50.0, 100.0, 10.0, &now);
            let sale1 = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero A", &now);
            let sale2 = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero B", &now);
            assert_eq!(stock_de(&conn, product_id), 6.0);

            for sale_id in [sale1, sale2] {
                let r = aplicar_puntos_venta(
                    &conn,
                    sale_id,
                    Some(cliente_id),
                    "efectivo",
                    &[(product_id, 200.0)],
                    "Cajero A",
                    &now,
                )
                .unwrap()
                .unwrap();
                assert_eq!(r.puntos_sumados, 4);
            }
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 8);
            conn.execute(
                "INSERT OR IGNORE INTO day_closures (fecha, created_at) VALUES (?1, ?2)",
                rusqlite::params![hoy, now],
            )
            .unwrap();

            let msg = crate::commands::dashboard::resetear_ventas_dia_en(&conn).unwrap();
            assert_eq!(
                msg,
                "Se resetearon 2 ventas y se restauró el inventario de tienda"
            );

            // Comportamiento previo conservado.
            assert_eq!(stock_de(&conn, product_id), 10.0);
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sales", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sale_items", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'sale'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                0
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'reset'",
                    [],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                1
            );
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM day_closures", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            let tombstones_sales: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sync_tombstones WHERE tabla = 'sales'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(tombstones_sales, 2);

            // Puntos revertidos como anulaciones.
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 2);
            let reversiones: Vec<(i64, i64, i64, String, String, String)> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT venta_id, puntos, saldo_despues, usuario, created_at, descripcion
                         FROM vyg_movimientos
                         WHERE cliente_id = ?1 AND tipo = 'reversion'
                         ORDER BY id",
                    )
                    .unwrap();
                let filas = stmt
                    .query_map(rusqlite::params![cliente_id], |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, i64>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                        ))
                    })
                    .unwrap();
                filas.map(|r| r.unwrap()).collect()
            };
            assert_eq!(reversiones.len(), 2);
            let mut ventas_revertidas: Vec<i64> = reversiones.iter().map(|r| r.0).collect();
            ventas_revertidas.sort();
            assert_eq!(ventas_revertidas, vec![sale1, sale2]);
            for (_, puntos, _, usuario, created_at, descripcion) in &reversiones {
                assert_eq!(*puntos, -4);
                assert!(usuario == "Cajero A" || usuario == "Cajero B");
                assert!(!created_at.is_empty());
                assert!(!descripcion.is_empty());
            }
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn resetear_ventas_dia_en_con_modulo_desactivado_si_revierte_puntos() {
        let (db, dir) = db_temporal("reset_dia_off");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1015");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Café", 50.0, 100.0, 10.0, &now);
            let sale_id = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero", &now);
            aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();

            // Con el módulo desactivado, el reset revierte los puntos que la
            // venta ya había sumado.
            set_modulo_activo(&conn, false).unwrap();
            let msg = crate::commands::dashboard::resetear_ventas_dia_en(&conn).unwrap();
            assert_eq!(
                msg,
                "Se resetearon 1 ventas y se restauró el inventario de tienda"
            );
            assert_eq!(stock_de(&conn, product_id), 10.0);
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sales", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
            let (_, venta_id, puntos, saldo, _, _, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(sale_id));
            assert_eq!(puntos, -4);
            assert_eq!(saldo, 0);
            assert_eq!(contar_avisos(&conn), 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn limpiar_historial_ventas_en_conserva_puntos_vyg() {
        let (db, dir) = db_temporal("limpiar_historial");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1016");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let hoy = chrono::Local::now().format("%Y-%m-%d").to_string();
            let product_id = crear_producto_con_stock(&conn, "Leche", 50.0, 100.0, 5.0, &now);
            let sale_id = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero", &now);
            let r = aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.saldo_final, 4);
            conn.execute(
                "INSERT OR IGNORE INTO day_closures (fecha, created_at) VALUES (?1, ?2)",
                rusqlite::params![hoy, now],
            )
            .unwrap();

            let msg = crate::commands::history::limpiar_historial_ventas_en(&conn).unwrap();
            assert_eq!(
                msg,
                "Historial de ventas limpiado (1 ventas y 1 líneas eliminadas)"
            );
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sales", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sale_items", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );

            // Los puntos y movimientos VYG se conservan intactos.
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 4);
            assert_eq!(cli.vencen_en, r.vencen_en);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn modulo_desactivado_no_aplica_puntos_nuevos_pero_si_revierte() {
        let (db, dir) = db_temporal("modulo_off");
        {
            let conn = db.conn.lock().unwrap();
            assert!(!modulo_activo(&conn).unwrap());
            let cliente_id = crear_cliente_prueba(&conn, "555-1017");

            // Desactivado: una venta nueva no suma puntos.
            let r = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 1000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r, None);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_todos_los_movimientos(&conn), 0);

            // Puntos aplicados con el módulo activo: al desactivarlo, anular
            // la venta sigue revirtiendo lo que ya había sumado.
            activar_modulo(&conn);
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            set_modulo_activo(&conn, false).unwrap();
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-02 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(
                rev,
                ResultadoReversion {
                    cliente_id,
                    puntos_revertidos: 2,
                    saldo_final: 0,
                    vencen_en: None,
                    aviso_id: None,
                }
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
            let (_, venta_id, puntos, saldo, _, _, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, -2);
            assert_eq!(saldo, 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn revertir_puntos_venta_con_modulo_desactivado_revierte_suma_previa() {
        let (db, dir) = db_temporal("revertir_modulo_off");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1027");
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            set_modulo_activo(&conn, false).unwrap();
            assert!(!modulo_activo(&conn).unwrap());

            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-02 10:00:00")
                .unwrap()
                .expect("con el módulo desactivado también debe revertir");
            assert_eq!(
                rev,
                ResultadoReversion {
                    cliente_id,
                    puntos_revertidos: 2,
                    saldo_final: 0,
                    vencen_en: None,
                    aviso_id: None,
                }
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);

            // Una venta nueva con el módulo desactivado sigue sin sumar.
            let nueva = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-03 10:00:00",
            )
            .unwrap();
            assert_eq!(nueva, None);
            assert_eq!(obtener_cliente(&conn, cliente_id).unwrap().unwrap().saldo_puntos, 0);
            assert_eq!(contar_todos_los_movimientos(&conn), 2);

            // Una venta que nunca sumó puntos sigue devolviendo None.
            assert_eq!(
                revertir_puntos_venta(&conn, 2, "cajero", "2026-01-03 10:00:00").unwrap(),
                None
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn credito_no_suma_puntos() {
        let (db, dir) = db_temporal("credito_no_suma");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1018");

            let r = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "credito",
                &[(1, 1000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r, None);
            let r = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                " CREDITO ",
                &[(1, 1000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r, None);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(contar_todos_los_movimientos(&conn), 0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn ventas_lan_y_cadena_no_crean_movimientos_vyg() {
        let (db, dir) = db_temporal("lan_cadena_sin_vyg");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1019");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Pan", 20.0, 50.0, 10.0, &now);

            // Venta insertada como lo hace `lan::importar_venta` (sin pasar
            // por `crear_venta` ni por el hook de VYG).
            let sale_id = crear_venta_con_item(&conn, product_id, 2.0, 50.0, "LAN", &now);
            conn.execute(
                "INSERT INTO movements (tipo, descripcion, created_at)
                 VALUES ('wifi_import', ?1, ?2)",
                rusqlite::params![format!("Importada venta WiFi #{}", sale_id), now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO wifi_imports (origen, folio, sale_id, created_at)
                 VALUES ('movil', 'F-1', ?1, ?2)",
                rusqlite::params![sale_id, now],
            )
            .unwrap();

            // Venta de Mi Cadena insertada directamente como hace
            // `cadena::registrar_venta_negocio`.
            conn.execute(
                "INSERT INTO negocios (nombre, descripcion, activo, bloqueado, created_at)
                 VALUES ('Bodega', '', 1, 0, ?1)",
                rusqlite::params![now],
            )
            .unwrap();
            let negocio_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO negocio_sales (negocio_id, total, dependiente, notas, modo_pago, monto_transferencia, monto_efectivo, created_at)
                 VALUES (?1, 100, 'Cadena', '', 'efectivo', 0, 100, ?2)",
                rusqlite::params![negocio_id, now],
            )
            .unwrap();
            let negocio_sale_id = conn.last_insert_rowid();
            conn.execute(
                "INSERT INTO negocio_sale_items (negocio_sale_id, product_id, cantidad, precio_unitario, subtotal, precio_costo, ganancia)
                 VALUES (?1, ?2, 2, 50, 100, 20, 30)",
                rusqlite::params![negocio_sale_id, product_id],
            )
            .unwrap();

            assert_eq!(contar_todos_los_movimientos(&conn), 0);
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn venta_sin_cliente_vyg_no_suma() {
        let (db, dir) = db_temporal("sin_cliente_vyg");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);

            let r = aplicar_puntos_venta(
                &conn,
                1,
                None,
                "efectivo",
                &[(1, 1000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            assert_eq!(r, None);
            assert_eq!(contar_todos_los_movimientos(&conn), 0);
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM vyg_clientes", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn recalculo_de_plazo_no_crea_aviso_por_canje_ajeno() {
        let (db, dir) = db_temporal("aviso_no_tapado_vencimiento");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-1020",
                "Ana Canje",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // Compra 1 (01/01): 200 puntos; vence 16/01 23:59:59.
            let r1 = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 10_000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.saldo_final, 200);
            assert_eq!(r1.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));

            // Canje parcial (05/01): 100 puntos por Premio 100; quedan 100.
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-05 10:00:00",
                100,
            );

            // Compra 2 (12/01): +2 puntos; reinicia plazo al 27/01 23:59:59.
            let r2 = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-12 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.saldo_final, 102);
            assert_eq!(r2.vencen_en.as_deref(), Some("2026-01-27 23:59:59"));

            // Anular la compra 2 el 20/01: al quitar sus 2 puntos quedan 100,
            // cuyo plazo (compra 1) ya venció -> se inserta vencimiento por
            // 100 (después de la reversión). El canje pertenece a la compra 1,
            // no a la compra 2, y el saldo final es 0 (no negativo), así que
            // la regla nueva NO debe crear aviso por ese canje ajeno.
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-20 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 2);
            assert_eq!(rev.saldo_final, 0);
            assert_eq!(rev.vencen_en, None);
            assert_eq!(rev.aviso_id, None);
            assert_eq!(contar_avisos(&conn), 0);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);

            // El vencimiento del remanente existe y es posterior a la reversión.
            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_VENCIMIENTO);
            assert_eq!(venta_id, None);
            assert_eq!(puntos, -100);
            assert_eq!(saldo, 0);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-20 10:00:00");
            let (reversion_id, reversion_puntos): (i64, i64) = conn
                .query_row(
                    "SELECT id, puntos FROM vyg_movimientos
                     WHERE venta_id = 2 AND tipo = 'reversion'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(reversion_puntos, -2);
            let vencimiento_id: i64 = conn
                .query_row(
                    "SELECT id FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'vencimiento'",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(vencimiento_id > reversion_id);

            // El canje de la compra 1 sigue intacto y no se atribuye a la 2.
            let canje_desc: String = conn
                .query_row(
                    "SELECT descripcion FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = 'canje'",
                    rusqlite::params![cliente_id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(canje_desc, "Premio 100");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn anulacion_de_venta_de_cero_puntos_con_canje_previo_no_crea_aviso() {
        let (db, dir) = db_temporal("cero_puntos_con_canje");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1021");
            marcar_producto_sin_puntos(&conn, 2, "dueno", "2026-01-01 09:00:00").unwrap();

            // Compra 1: 100 puntos (vence 16/01 23:59:59).
            let r1 = aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.saldo_final, 100);

            // Canje de los 100 puntos: saldo 0.
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-05 10:00:00",
                0,
            );

            // Compra 2 (10/01) solo con producto sin puntos: suma 0, saldo 0.
            let r2 = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(2, 500.0)],
                "cajero",
                "2026-01-10 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.puntos_sumados, 0);
            assert_eq!(r2.saldo_final, 0);
            assert_eq!(r2.vencen_en, None);

            // Anular la compra 2: puntos revertidos 0 -> sin aviso y saldo
            // intacto (el canje previo no se toca).
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-12 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(
                rev,
                ResultadoReversion {
                    cliente_id,
                    puntos_revertidos: 0,
                    saldo_final: 0,
                    vencen_en: None,
                    aviso_id: None,
                }
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
            let avisos: i64 = conn
                .query_row("SELECT COUNT(*) FROM vyg_avisos", [], |r| r.get(0))
                .unwrap();
            assert_eq!(avisos, 0);
            let (_, venta_id, puntos, saldo, _, _, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, 0);
            assert_eq!(saldo, 0);
            assert_eq!(created_at, "2026-01-12 10:00:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn deshacer_venta_en_cero_puntos_no_muestra_sufijo_de_puntos() {
        let (db, dir) = db_temporal("deshacer_cero_msg");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1022");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id = crear_producto_con_stock(&conn, "Chicle", 10.0, 100.0, 5.0, &now);
            marcar_producto_sin_puntos(&conn, product_id, "dueno", &now).unwrap();
            let sale_id = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero", &now);
            let r = aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.puntos_sumados, 0);
            assert_eq!(r.saldo_final, 0);

            let msg = crate::commands::sales::deshacer_venta_en(&conn, sale_id).unwrap();
            assert_eq!(
                msg,
                format!(
                    "Venta #{} deshecha: stock restaurado y $200.00 retirados de la caja",
                    sale_id
                )
            );
            assert!(!msg.contains("Puntos revertidos:"));
            assert!(!msg.contains("aviso"));

            assert_eq!(stock_de(&conn, product_id), 5.0);
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM sales WHERE id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                0
            );
            let (_, venta_id, puntos, saldo, _, _, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(sale_id));
            assert_eq!(puntos, 0);
            assert_eq!(saldo, 0);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn deshacer_venta_en_con_aviso_muestra_sufijo_de_aviso() {
        let (db, dir) = db_temporal("deshacer_aviso_msg");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1023");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let producto_a =
                crear_producto_con_stock(&conn, "Producto A", 1000.0, 5000.0, 10.0, &now);
            let producto_b =
                crear_producto_con_stock(&conn, "Producto B", 200.0, 1000.0, 10.0, &now);

            // Venta 1 de hoy: 100 puntos; se canjean por completo (consume la
            // venta 1) y el saldo queda en 0.
            let sale1 = crear_venta_con_item(&conn, producto_a, 1.0, 5000.0, "Cajero", &now);
            let r1 = aplicar_puntos_venta(
                &conn,
                sale1,
                Some(cliente_id),
                "efectivo",
                &[(producto_a, 5000.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r1.saldo_final, 100);
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                &now,
                0,
            );

            // Venta 2 de hoy: 20 puntos; un canje posterior consume esos 20
            // (así el aviso queda relacionado con la venta que se deshace).
            let sale2 = crear_venta_con_item(&conn, producto_b, 1.0, 1000.0, "Cajero", &now);
            let r2 = aplicar_puntos_venta(
                &conn,
                sale2,
                Some(cliente_id),
                "efectivo",
                &[(producto_b, 1000.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r2.saldo_final, 20);
            insertar_canje(
                &conn,
                cliente_id,
                20,
                "Premio 20",
                "dueno",
                &now,
                0,
            );

            let msg = crate::commands::sales::deshacer_venta_en(&conn, sale2).unwrap();
            let aviso_id: i64 = conn
                .query_row(
                    "SELECT id FROM vyg_avisos ORDER BY id DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                msg,
                format!(
                    "Venta #{} deshecha: stock restaurado y $1000.00 retirados de la caja. Puntos revertidos: 20 (aviso #{} pendiente de revisión)",
                    sale2, aviso_id
                )
            );
            let aviso: (i64, i64, i64, String) = conn
                .query_row(
                    "SELECT puntos_revertidos, saldo_actual, venta_id, premio_canjeado
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(
                aviso,
                (20, -20, sale2, "Premio 20".to_string())
            );
            assert_eq!(stock_de(&conn, producto_b), 10.0);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn deshacer_venta_en_hace_rollback_si_falla_revertir_puntos() {
        let (db, dir) = db_temporal("deshacer_rollback");
        let (cliente_id, product_id, sale_id);
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            cliente_id = crear_cliente_prueba(&conn, "555-1024");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            product_id = crear_producto_con_stock(&conn, "Pan", 20.0, 100.0, 5.0, &now);
            sale_id = crear_venta_con_item(&conn, product_id, 2.0, 100.0, "Cajero", &now);
            aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 200.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(stock_de(&conn, product_id), 3.0);

            // Reversión ya existente para la misma venta: el hook fallará por
            // el índice único y deshacer_venta_en debe revertir todo.
            conn.execute(
                "INSERT INTO vyg_movimientos
                    (cliente_id, venta_id, tipo, puntos, saldo_despues, descripcion, usuario, created_at)
                 VALUES (?1, ?2, 'reversion', 0, 4, 'Reversión previa de prueba', 'test', ?3)",
                rusqlite::params![cliente_id, sale_id, now],
            )
            .unwrap();
        }

        let resultado = db.with_transaction(|conn| {
            crate::commands::sales::deshacer_venta_en(conn, sale_id)
        });
        let error = resultado.unwrap_err();
        assert_eq!(
            error,
            format!("La venta #{} ya fue revertida en puntos", sale_id)
        );

        {
            let conn = db.conn.lock().unwrap();
            // Nada se revirtió: stock sigue descontado y venta/ítems siguen.
            assert_eq!(stock_de(&conn, product_id), 3.0);
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM sales WHERE id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                1
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM sale_items WHERE sale_id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                1
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'sale' AND referencia_id = ?1",
                    rusqlite::params![sale_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                1
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM movements WHERE tipo = 'undo'",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                0
            );
            assert_eq!(
                conn.query_row(
                    "SELECT COUNT(*) FROM sync_tombstones WHERE tabla = 'sales'",
                    [],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap(),
                0
            );

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 4);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_SUMA), 1);
            assert_eq!(contar_movimientos(&conn, cliente_id, TIPO_REVERSION), 1);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn resetear_ventas_dia_en_incluye_aviso_pendiente_en_mensaje() {
        let (db, dir) = db_temporal("reset_aviso");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente_prueba(&conn, "555-1025");
            let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
            let product_id =
                crear_producto_con_stock(&conn, "Televisor", 1000.0, 5000.0, 5.0, &now);
            let sale_id = crear_venta_con_item(&conn, product_id, 1.0, 5000.0, "Cajero", &now);
            let r = aplicar_puntos_venta(
                &conn,
                sale_id,
                Some(cliente_id),
                "efectivo",
                &[(product_id, 5000.0)],
                "Cajero",
                &now,
            )
            .unwrap()
            .unwrap();
            assert_eq!(r.saldo_final, 100);

            // Canje previo de los 100 puntos: saldo 0.
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                &now,
                0,
            );

            let msg = crate::commands::dashboard::resetear_ventas_dia_en(&conn).unwrap();
            let aviso_id: i64 = conn
                .query_row(
                    "SELECT id FROM vyg_avisos ORDER BY id LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                msg,
                format!(
                    "Se resetearon 1 ventas y se restauró el inventario de tienda (aviso #{} pendiente de revisión)",
                    aviso_id
                )
            );
            let aviso: (i64, i64, i64, String, String) = conn
                .query_row(
                    "SELECT puntos_revertidos, saldo_actual, venta_id, premio_canjeado, estado
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                        ))
                    },
                )
                .unwrap();
            assert_eq!(
                aviso,
                (100, -100, sale_id, "Premio 100".to_string(), "pendiente".to_string())
            );
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -100);
            assert_eq!(cli.vencen_en, None);
            assert_eq!(stock_de(&conn, product_id), 5.0);
            assert_eq!(
                conn.query_row("SELECT COUNT(*) FROM sales", [], |r| r.get::<_, i64>(0))
                    .unwrap(),
                0
            );
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn aviso_no_se_crea_por_canje_relacionado_con_otra_venta_si_saldo_positivo() {
        let (db, dir) = db_temporal("aviso_canje_ajeno_saldo_pos");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2001",
                "Cliente Ajeno",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100 (01/01) y B +100 (02/01).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Canje parcial de 50: consume solo puntos de A (FIFO); quedan 150.
            insertar_canje(
                &conn,
                cliente_id,
                50,
                "Premio 50",
                "dueno",
                "2026-01-03 10:00:00",
                150,
            );

            // Anular B: el canje no consumió B y el saldo final es positivo
            // (50), por lo que NO debe crearse aviso.
            let rev = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-04 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, 50);
            assert_eq!(rev.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            assert_eq!(rev.aviso_id, None);
            assert_eq!(contar_avisos(&conn), 0);

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 50);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-16 23:59:59"));
            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, -100);
            assert_eq!(saldo, 50);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-04 10:00:00");
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn aviso_se_crea_por_saldo_negativo_sin_canje_de_la_venta() {
        let (db, dir) = db_temporal("aviso_negativo_sin_canje_venta");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2002",
                "Cliente Negativo",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100; canje 100 consume A; anular A deja saldo -100.
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-02 10:00:00",
                0,
            );
            let rev_a = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-03 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_a.puntos_revertidos, 100);
            assert_eq!(rev_a.saldo_final, -100);
            assert!(rev_a.aviso_id.is_some());
            assert_eq!(contar_avisos(&conn), 1);

            // B +150 sin canje asociado: al anular B el saldo final queda
            // negativo (-100) aunque ningún canje consumió B.
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 7500.0)],
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap()
            .unwrap();
            let rev_b = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-05 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_b.puntos_revertidos, 150);
            assert_eq!(rev_b.saldo_final, -100);
            assert_eq!(rev_b.vencen_en, None);
            let aviso_id = rev_b
                .aviso_id
                .expect("debe crear aviso por saldo final negativo");
            assert_eq!(contar_avisos(&conn), 2);

            let aviso: (i64, String, i64, String) = conn
                .query_row(
                    "SELECT venta_id, premio_canjeado, saldo_actual, descripcion
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(aviso.0, 2);
            assert_eq!(aviso.1, "Ninguno (sin canje relacionado con la venta)");
            assert_eq!(aviso.2, -100);
            assert!(aviso.3.contains("sin canje asociado a la venta anulada"));
            assert!(aviso.3.contains("saldo actual: -100"));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn m1_anulacion_anterior_no_rompe_atribucion_del_canje_y_revierte_venta_posterior() {
        let (db, dir) = db_temporal("m1_reversion_anterior");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2003",
                "Cliente M1",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100 (01/01), B +100 (02/01).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap()
            .unwrap();

            // Se anula A: quedan 100 puntos de B.
            let rev_a = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-03 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_a.puntos_revertidos, 100);
            assert_eq!(rev_a.saldo_final, 100);
            assert_eq!(rev_a.aviso_id, None);

            // Canje de 100: consume los puntos de B (A ya fue anulada).
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-04 10:00:00",
                0,
            );

            // Compra C: +2 (05/01); vence el 20/01 23:59:59.
            aplicar_puntos_venta(
                &conn,
                3,
                Some(cliente_id),
                "efectivo",
                &[(1, 100.0)],
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Ocurre el vencimiento de los 2 puntos de C el 21/01.
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-21 00:00:00",
                )
                .unwrap(),
                2
            );

            // Anular B: el canje consumió 100 puntos de B -> se revierten 100.
            let rev_b = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-21 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_b.puntos_revertidos, 100);
            assert_eq!(rev_b.saldo_final, -100);
            assert_eq!(rev_b.vencen_en, None);
            let aviso_id = rev_b
                .aviso_id
                .expect("el canje consumió B: debe crear aviso");
            assert_eq!(contar_avisos(&conn), 1);

            let (_, venta_id, puntos, saldo, _, usuario, created_at) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, -100);
            assert_eq!(saldo, -100);
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-21 10:00:00");

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -100);
            assert_eq!(cli.vencen_en, None);

            let aviso: (i64, String) = conn
                .query_row(
                    "SELECT venta_id, premio_canjeado FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(aviso, (2, "Premio 100".to_string()));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn m1_variante_canje_parcial_y_vencimiento_revierte_lo_consumido_al_anular_la_venta() {
        let (db, dir) = db_temporal("m1_canje_parcial_vencimiento");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2004",
                "Cliente M1 Parcial",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // X +100 (01/01), S +100 (02/01).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Anular X: quedan 100 de S con plazo al 17/01 23:59:59.
            let rev_x = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-03 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_x.puntos_revertidos, 100);
            assert_eq!(rev_x.saldo_final, 100);

            // Canje parcial de 50: consume S; quedan 50 de S.
            insertar_canje(
                &conn,
                cliente_id,
                50,
                "Premio 50",
                "dueno",
                "2026-01-04 10:00:00",
                50,
            );
            conn.execute(
                "UPDATE vyg_clientes SET vencen_en = '2026-01-17 23:59:59' WHERE id = ?1",
                rusqlite::params![cliente_id],
            )
            .unwrap();
            // El 18/01 vencen los 50 restantes de S.
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-18 00:00:00",
                )
                .unwrap(),
                50
            );

            // Anular S: solo se revierten los 50 que consumió el canje.
            let rev_s = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-18 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_s.puntos_revertidos, 50);
            assert_eq!(rev_s.saldo_final, -50);
            assert_eq!(rev_s.vencen_en, None);
            let aviso_id = rev_s
                .aviso_id
                .expect("el canje consumió S: debe crear aviso");
            let aviso: (i64, String) = conn
                .query_row(
                    "SELECT venta_id, premio_canjeado FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(aviso, (2, "Premio 50".to_string()));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn m2_saldo_negativo_compra_que_cubre_deuda_y_vence_revierte_la_deuda_cubierta() {
        let (db, dir) = db_temporal("m2_deuda_cubierta");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2005",
                "Cliente M2",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100; canje 100 consume A; anular A deja saldo -100.
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-02 10:00:00",
                0,
            );
            let rev_a = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-03 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_a.puntos_revertidos, 100);
            assert_eq!(rev_a.saldo_final, -100);
            assert_eq!(contar_avisos(&conn), 1);

            // Con saldo -100, compra B de +150: 100 cubren la deuda y solo
            // quedan 50 disponibles (plazo al 19/01 23:59:59).
            let r_b = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 7500.0)],
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r_b.puntos_sumados, 150);
            assert_eq!(r_b.saldo_final, 50);
            assert_eq!(r_b.vencen_en.as_deref(), Some("2026-01-19 23:59:59"));

            // El vencimiento del 20/01 consume los 50 disponibles.
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-20 00:00:00",
                )
                .unwrap(),
                50
            );

            // Anular B: deben revertirse 100 (los 100 que cubrieron la deuda
            // previa + 0 disponibles), no 0; los 50 vencidos no se revierten.
            let rev_b = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-20 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_b.puntos_revertidos, 100);
            assert_eq!(rev_b.saldo_final, -100);
            assert_eq!(rev_b.vencen_en, None);
            let aviso_id = rev_b
                .aviso_id
                .expect("saldo final negativo sin canje de B: debe crear aviso");
            assert_eq!(contar_avisos(&conn), 2);

            let (_, venta_id, puntos, saldo, _, _, _) =
                movimiento_por_tipo(&conn, cliente_id, TIPO_REVERSION);
            assert_eq!(venta_id, Some(2));
            assert_eq!(puntos, -100);
            assert_eq!(saldo, -100);

            let aviso: (i64, String, i64, String) = conn
                .query_row(
                    "SELECT venta_id, premio_canjeado, saldo_actual, descripcion
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .unwrap();
            assert_eq!(aviso.0, 2);
            assert_eq!(aviso.1, "Ninguno (sin canje relacionado con la venta)");
            assert_eq!(aviso.2, -100);
            assert!(aviso.3.contains("sin canje asociado a la venta anulada"));

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -100);
            assert_eq!(cli.vencen_en, None);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn m2_saldo_negativo_compra_con_canje_y_vencimiento_revierte_deuda_y_consumo() {
        let (db, dir) = db_temporal("m2_deuda_y_canje");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2008",
                "Cliente M2 Canje",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100; canje 100 consume A; anular A deja saldo -100.
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio 100",
                "dueno",
                "2026-01-02 10:00:00",
                0,
            );
            let rev_a = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-03 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_a.saldo_final, -100);

            // Con saldo -100, compra B de +200: 100 cubren la deuda y quedan
            // 100 disponibles (plazo al 19/01 23:59:59).
            let r_b = aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 10_000.0)],
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap()
            .unwrap();
            assert_eq!(r_b.puntos_sumados, 200);
            assert_eq!(r_b.saldo_final, 100);
            assert_eq!(r_b.vencen_en.as_deref(), Some("2026-01-19 23:59:59"));

            // Canje de 50: consume B (quedan 50 disponibles de B).
            insertar_canje(
                &conn,
                cliente_id,
                50,
                "Premio 50 B",
                "dueno",
                "2026-01-05 10:00:00",
                50,
            );
            conn.execute(
                "UPDATE vyg_clientes SET vencen_en = '2026-01-19 23:59:59' WHERE id = ?1",
                rusqlite::params![cliente_id],
            )
            .unwrap();
            // El 20/01 vencen los 50 disponibles restantes de B.
            assert_eq!(
                procesar_vencimiento_cliente(
                    &conn,
                    cliente_id,
                    "sistema",
                    "2026-01-20 00:00:00",
                )
                .unwrap(),
                50
            );

            // Anular B: se revierten los 150 no vencidos (100 que cubrieron la
            // deuda previa + 50 consumidos por el canje); los 50 vencidos no.
            let rev_b = revertir_puntos_venta(&conn, 2, "cajero", "2026-01-20 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev_b.puntos_revertidos, 150);
            assert_eq!(rev_b.saldo_final, -150);
            assert_eq!(rev_b.vencen_en, None);
            let aviso_id = rev_b
                .aviso_id
                .expect("el canje consumió B: debe crear aviso");
            let aviso: (i64, String, i64) = conn
                .query_row(
                    "SELECT venta_id, premio_canjeado, saldo_actual
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(aviso, (2, "Premio 50 B".to_string(), -150));

            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, -150);
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn b2_premio_canjeado_es_el_canje_que_consumio_la_venta_no_el_mas_reciente() {
        let (db, dir) = db_temporal("b2_canje_correcto");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2006",
                "Cliente B2",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100 (01/01), B +100 (02/01).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-02 10:00:00",
            )
            .unwrap()
            .unwrap();

            // Canje 1 (03/01): 100 por Premio A, consume A.
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio A",
                "dueno",
                "2026-01-03 10:00:00",
                100,
            );
            // C +100 (04/01); el saldo queda en 200 (B + C).
            aplicar_puntos_venta(
                &conn,
                3,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-04 10:00:00",
            )
            .unwrap()
            .unwrap();
            // Canje 2 (05/01): 100 por Premio B, más reciente, consume B.
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio B",
                "dueno",
                "2026-01-05 10:00:00",
                100,
            );

            // Anular A: el premio debe ser Premio A (consumió A), no el más
            // reciente (Premio B).
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-06 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, 0);
            let aviso_id = rev.aviso_id.expect("debe crear aviso");
            let aviso: (String, String) = conn
                .query_row(
                    "SELECT premio_canjeado, descripcion
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(aviso.0, "Premio A");
            assert!(aviso.1.contains("premio canjeado: Premio A"));
            assert!(!aviso.1.contains("Premio B"));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn b2_premio_canjeado_une_canjes_de_la_venta_en_orden_cronologico_y_sin_duplicados() {
        let (db, dir) = db_temporal("b2_union_canjes");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let cliente_id = crear_cliente(
                &conn,
                "555-2007",
                "Cliente B2 Union",
                "2026-01-01 09:00:00",
            )
            .unwrap();

            // A +100 (01/01).
            aplicar_puntos_venta(
                &conn,
                1,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap()
            .unwrap();

            // Tres canjes consumen A (30 + 20 + 50 = 100); Premio A se repite.
            insertar_canje(
                &conn,
                cliente_id,
                30,
                "Premio A",
                "dueno",
                "2026-01-02 10:00:00",
                70,
            );
            insertar_canje(
                &conn,
                cliente_id,
                20,
                "Premio B",
                "dueno",
                "2026-01-03 10:00:00",
                50,
            );
            insertar_canje(
                &conn,
                cliente_id,
                50,
                "Premio A",
                "dueno",
                "2026-01-04 10:00:00",
                0,
            );

            // B +100 (05/01) y un canje posterior (06/01) que consume B: es el
            // más reciente pero no consumió A.
            aplicar_puntos_venta(
                &conn,
                2,
                Some(cliente_id),
                "efectivo",
                &[(1, 5000.0)],
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap()
            .unwrap();
            insertar_canje(
                &conn,
                cliente_id,
                100,
                "Premio C",
                "dueno",
                "2026-01-06 10:00:00",
                0,
            );

            // Anular A: premio = descripciones únicas en orden cronológico de
            // los canjes que consumieron A ("Premio A, Premio B").
            let rev = revertir_puntos_venta(&conn, 1, "cajero", "2026-01-07 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, -100);
            let aviso_id = rev.aviso_id.expect("debe crear aviso");
            let aviso: (String, String) = conn
                .query_row(
                    "SELECT premio_canjeado, descripcion
                     FROM vyg_avisos WHERE id = ?1",
                    rusqlite::params![aviso_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(aviso.0, "Premio A, Premio B");
            assert!(aviso.1.contains("premio canjeado: Premio A, Premio B"));
            assert!(!aviso.1.contains("Premio C"));
        }
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn b4_recalculo_de_plazo_usa_correccion_positiva_si_no_quedan_compras_validas() {
        use crate::vuelve_y_gana::operaciones_dueno::corregir_puntos;
        use crate::vuelve_y_gana::puntos::sumar_puntos;
        use crate::vuelve_y_gana::sesion::pruebas::crear_gerente_con_sesion;

        let (db, dir) = db_temporal("b4_recalculo_correccion");
        {
            let conn = db.conn.lock().unwrap();
            activar_modulo(&conn);
            let dueno = crear_gerente_con_sesion(&conn, "Dueña B4");

            // Caso A: la única compra se anula y queda saldo de una corrección
            // positiva vigente -> vencimiento a 15 días de la corrección.
            let c1 = crear_cliente_prueba(&conn, "555-4401");
            sumar_puntos(
                &conn,
                c1,
                Some(901),
                100,
                "Compra #901",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            corregir_puntos(
                &conn,
                Some(&dueno),
                c1,
                50,
                "Ajuste",
                "2026-01-05 09:00:00",
            )
            .unwrap();
            let rev = revertir_puntos_venta(&conn, 901, "cajero", "2026-01-10 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev.puntos_revertidos, 100);
            assert_eq!(rev.saldo_final, 50);
            assert_eq!(rev.vencen_en.as_deref(), Some("2026-01-20 23:59:59"));
            let cli = obtener_cliente(&conn, c1).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 50);
            assert_eq!(cli.vencen_en.as_deref(), Some("2026-01-20 23:59:59"));
            assert_eq!(contar_movimientos(&conn, c1, TIPO_VENCIMIENTO), 0);

            // Caso B: sin compras válidas, la corrección positiva ya venció a
            // la fecha de anulación -> el saldo restante vence en el acto.
            let c2 = crear_cliente_prueba(&conn, "555-4402");
            corregir_puntos(
                &conn,
                Some(&dueno),
                c2,
                50,
                "Ajuste",
                "2026-01-01 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                c2,
                Some(902),
                100,
                "Compra #902",
                "cajero",
                "2026-01-05 10:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                c2,
                Some(903),
                100,
                "Compra #903",
                "cajero",
                "2026-01-10 10:00:00",
            )
            .unwrap();
            // Anular 903: queda 902 como compra válida (vence 20/01).
            let rev903 = revertir_puntos_venta(&conn, 903, "cajero", "2026-01-12 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev903.saldo_final, 150);
            assert_eq!(rev903.vencen_en.as_deref(), Some("2026-01-20 23:59:59"));
            // Anular 902: no quedan compras válidas; la corrección (01/01) ya
            // venció el 16/01 a las 23:59:59 respecto al 18/01.
            let rev902 = revertir_puntos_venta(&conn, 902, "cajero", "2026-01-18 10:00:00")
                .unwrap()
                .unwrap();
            assert_eq!(rev902.puntos_revertidos, 100);
            assert_eq!(rev902.saldo_final, 0);
            assert_eq!(rev902.vencen_en, None);
            let cli2 = obtener_cliente(&conn, c2).unwrap().unwrap();
            assert_eq!(cli2.saldo_puntos, 0);
            assert_eq!(cli2.vencen_en, None);
            let (_id, venta_id, puntos, saldo, descripcion, usuario, created_at) =
                movimiento_por_tipo(&conn, c2, TIPO_VENCIMIENTO);
            assert_eq!(venta_id, None);
            assert_eq!(puntos, -50);
            assert_eq!(saldo, 0);
            assert_eq!(descripcion, "Vencimiento de puntos");
            assert_eq!(usuario, "cajero");
            assert_eq!(created_at, "2026-01-18 10:00:00");
            assert_eq!(contar_movimientos(&conn, c2, TIPO_VENCIMIENTO), 1);
        }
        drop(db);
        limpiar(&dir);
    }
}
