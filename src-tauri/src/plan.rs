// =============================================
//  Módulo: plan.rs
//  Límites del Plan Básico/Demo, cupo de cajas de la licencia
//  y activación del Plan Pro
// =============================================
//
// El Plan Pro se activa únicamente cuando la licencia firmada incluye la
// característica "pro" (ver `LicenseData::es_pro`). Sin ella, el equipo usa
// el Plan Básico/Demo y puede mantener activo como máximo:
//   - 1 negocio extra (`negocios`)
//   - 1 almacén extra (`warehouses`)
//
// Los puntos WiFi ya no se limitan por plan: su cantidad la define la
// licencia con `cajas_extra` (None = legacy sin límite; Some(n) = 1 + n
// móviles además de la PC). Se distinguen dos bloqueos persistentes:
//   - `wifi_puntos.bloqueado`: plan/negocio (negocio asignado inexistente,
//     inactivo o bloqueado). Los puntos de tienda principal siempre quedan 0.
//   - `wifi_puntos.bloqueado_licencia`: cupo de cajas de la licencia.
//
// Los excedentes nunca se borran: se marcan para que el usuario elija cuál
// mantener activo y el resto quede protegido hasta una nueva activación.

use rusqlite::{params, Connection, OptionalExtension};

/// Cantidad de elementos extra permitidos en el Plan Básico/Demo.
pub const LIMITE_BASICO: i64 = 1;

pub const MSG_NEGOCIO_LIMITE: &str =
    "El Plan Básico solo permite 1 negocio extra. Activa el Plan Pro para crear más negocios.";
pub const MSG_NEGOCIO_BLOQUEADO: &str =
    "Este negocio está bloqueado por el límite del Plan Básico (1 negocio extra). Activa el Plan Pro para gestionar más negocios.";
pub const MSG_ALMACEN_LIMITE: &str =
    "El Plan Básico solo permite 1 almacén extra. Activa el Plan Pro para crear más almacenes.";
pub const MSG_ALMACEN_BLOQUEADO: &str =
    "Este almacén está bloqueado por el límite del Plan Básico (1 almacén extra). Activa el Plan Pro para gestionar más almacenes.";
pub const MSG_WIFI_BLOQUEADO: &str =
    "Este punto de venta WiFi está bloqueado por el límite del Plan Básico (1 punto extra). Activa el Plan Pro para gestionar más puntos WiFi.";
/// Plantilla del mensaje de cupo de cajas agotado; `{n}` se reemplaza con la
/// cantidad de móviles permitidos (ver `msg_cajas_limite`).
pub const MSG_CAJAS_LIMITE: &str = "No hay cupo disponible para una caja nueva. La licencia actual permite {n} caja(s) móvil(es) además de la PC. Solicita una licencia con más cajas extra o usa «Mantener activa» para elegir otra caja.";
pub const MSG_CAJA_BLOQUEADA_LICENCIA: &str = "Esta caja está bloqueada por el límite de cajas de la licencia. Usa «Mantener activa» para elegirla o solicita una licencia con más cajas extra.";
pub const CODIGO_CAJAS_LIMITE: &str = "CAJAS_LIMITE";
pub const CODIGO_CAJA_BLOQUEADA_LICENCIA: &str = "CAJA_BLOQUEADA_LICENCIA";
pub const CODIGO_WIFI_BLOQUEADO: &str = "WIFI_BLOQUEADO";

/// Mensaje de cupo agotado con la cantidad de móviles permitidos.
pub fn msg_cajas_limite(moviles_permitidos: u32) -> String {
    MSG_CAJAS_LIMITE.replace("{n}", &moviles_permitidos.to_string())
}

/// Aplica los límites del plan y el cupo de cajas de la licencia sobre los
/// bloqueos persistentes.
///
/// - Negocios/almacenes: con Plan Pro se desbloquea todo; sin Pro se deja
///   como máximo un elemento activo por categoría (conservando el primero y
///   sin borrar filas).
/// - Puntos WiFi: `bloqueado` depende solo del negocio asignado y
///   `bloqueado_licencia` solo del cupo firmado (`cajas_extra`).
pub fn sincronizar_bloqueos(
    conn: &Connection,
    es_pro: bool,
    cajas_extra: Option<u32>,
) -> Result<(), String> {
    if es_pro {
        conn.execute(
            "UPDATE negocios SET bloqueado=0 WHERE COALESCE(bloqueado,0)!=0",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE warehouses SET bloqueado=0 WHERE COALESCE(bloqueado,0)!=0",
            [],
        )
        .map_err(|e| e.to_string())?;
    } else {
        sincronizar_negocios(conn)?;
        sincronizar_almacenes(conn)?;
    }
    sincronizar_wifi_plan(conn)?;
    sincronizar_wifi_licencia(conn, cajas_extra)?;
    Ok(())
}

fn sincronizar_negocios(conn: &Connection) -> Result<(), String> {
    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM negocios WHERE activo=1",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if total == 0 {
        return Ok(());
    }
    let desbloqueados: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM negocios WHERE activo=1 AND COALESCE(bloqueado,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if desbloqueados == 0 {
        conn.execute(
            "UPDATE negocios SET bloqueado=0
             WHERE id = (SELECT MIN(id) FROM negocios WHERE activo=1)",
            [],
        )
        .map_err(|e| e.to_string())?;
    } else if desbloqueados > LIMITE_BASICO {
        conn.execute(
            "UPDATE negocios SET bloqueado=1
             WHERE activo=1 AND COALESCE(bloqueado,0)=0
               AND id NOT IN (
                   SELECT id FROM negocios
                   WHERE activo=1 AND COALESCE(bloqueado,0)=0
                   ORDER BY id ASC LIMIT ?1
               )",
            params![LIMITE_BASICO],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn sincronizar_almacenes(conn: &Connection) -> Result<(), String> {
    let total: i64 = conn
        .query_row("SELECT COUNT(*) FROM warehouses", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if total == 0 {
        return Ok(());
    }
    let desbloqueados: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM warehouses WHERE COALESCE(bloqueado,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if desbloqueados == 0 {
        conn.execute(
            "UPDATE warehouses SET bloqueado=0
             WHERE id = (SELECT MIN(id) FROM warehouses)",
            [],
        )
        .map_err(|e| e.to_string())?;
    } else if desbloqueados > LIMITE_BASICO {
        conn.execute(
            "UPDATE warehouses SET bloqueado=1
             WHERE COALESCE(bloqueado,0)=0
               AND id NOT IN (
                   SELECT id FROM warehouses
                   WHERE COALESCE(bloqueado,0)=0
                   ORDER BY id ASC LIMIT ?1
               )",
            params![LIMITE_BASICO],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Sincroniza `wifi_puntos.bloqueado` (bloqueo por plan/negocio).
///
/// No depende de `es_pro` ni del cupo de cajas: un punto asignado a un
/// negocio inexistente, inactivo o bloqueado queda bloqueado; los puntos de
/// la tienda principal/sin asignar y los de negocios operables quedan
/// habilitados. No toca `bloqueado_licencia`.
fn sincronizar_wifi_plan(conn: &Connection) -> Result<(), String> {
    // 1. Puntos de negocios bloqueados/inactivos/inexistentes: bloqueados.
    conn.execute(
        "UPDATE wifi_puntos SET bloqueado=1
         WHERE negocio_id IS NOT NULL AND negocio_id > 0
           AND COALESCE(bloqueado,0)!=1
           AND NOT EXISTS (
               SELECT 1 FROM negocios n
               WHERE n.id = wifi_puntos.negocio_id
                 AND n.activo=1 AND COALESCE(n.bloqueado,0)=0
           )",
        [],
    )
    .map_err(|e| e.to_string())?;

    // 2. Tienda principal/sin asignar y puntos de negocios operables: habilitados.
    conn.execute(
        "UPDATE wifi_puntos SET bloqueado=0
         WHERE COALESCE(bloqueado,0)!=0
           AND (
               negocio_id IS NULL OR negocio_id <= 0
               OR EXISTS (
                   SELECT 1 FROM negocios n
                   WHERE n.id = wifi_puntos.negocio_id
                     AND n.activo=1 AND COALESCE(n.bloqueado,0)=0
               )
           )",
        [],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Sincroniza `wifi_puntos.bloqueado_licencia` según el cupo firmado.
///
/// - `None` (legacy): sin límite, todos desbloqueados por licencia.
/// - `Some(n)`: máximo `1 + n` puntos activos por licencia (la PC no es fila,
///   así que el cupo de filas es el de móviles). Cuenta todos los puntos,
///   incluidos tienda principal y bloqueados por plan. Si hay exceso conserva
///   los más antiguos (`created_at ASC, rowid ASC`); si sobra cupo desbloquea
///   los bloqueados más antiguos; si está exacto no cambia nada (respeta la
///   elección manual). No toca `bloqueado`.
fn sincronizar_wifi_licencia(
    conn: &Connection,
    cajas_extra: Option<u32>,
) -> Result<(), String> {
    let Some(n) = cajas_extra else {
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=0
             WHERE COALESCE(bloqueado_licencia,0)!=0",
            [],
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    };
    let max_moviles = i64::from(n).saturating_add(1);
    let activos: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if activos > max_moviles {
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=1
             WHERE COALESCE(bloqueado_licencia,0)=0
               AND rowid NOT IN (
                   SELECT rowid FROM wifi_puntos
                   WHERE COALESCE(bloqueado_licencia,0)=0
                   ORDER BY created_at ASC, rowid ASC
                   LIMIT ?1
               )",
            params![max_moviles],
        )
        .map_err(|e| e.to_string())?;
    } else if activos < max_moviles {
        let faltan = max_moviles - activos;
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=0
             WHERE COALESCE(bloqueado_licencia,0)!=0
               AND rowid IN (
                   SELECT rowid FROM wifi_puntos
                   WHERE COALESCE(bloqueado_licencia,0)!=0
                   ORDER BY created_at ASC, rowid ASC
                   LIMIT ?1
               )",
            params![faltan],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Valida que aún se pueda crear un negocio extra según el plan.
pub fn validar_limite_negocios(conn: &Connection, es_pro: bool) -> Result<(), String> {
    if es_pro {
        return Ok(());
    }
    let activos: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM negocios
             WHERE activo=1 AND COALESCE(bloqueado,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if activos >= LIMITE_BASICO {
        return Err(MSG_NEGOCIO_LIMITE.to_string());
    }
    Ok(())
}

/// Valida que aún se pueda crear un almacén extra según el plan.
pub fn validar_limite_almacenes(conn: &Connection, es_pro: bool) -> Result<(), String> {
    if es_pro {
        return Ok(());
    }
    let activos: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM warehouses WHERE COALESCE(bloqueado,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if activos >= LIMITE_BASICO {
        return Err(MSG_ALMACEN_LIMITE.to_string());
    }
    Ok(())
}

/// Verifica que el negocio exista, esté activo y no esté bloqueado por plan.
pub fn validar_negocio_operable(conn: &Connection, negocio_id: i64) -> Result<(), String> {
    let estado: Option<i64> = conn
        .query_row(
            "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
            params![negocio_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match estado {
        Some(0) => Ok(()),
        Some(_) => Err(MSG_NEGOCIO_BLOQUEADO.to_string()),
        None => Err("Negocio no encontrado".to_string()),
    }
}

/// Verifica que el almacén exista y no esté bloqueado por plan.
pub fn validar_almacen_operable(conn: &Connection, warehouse_id: i64) -> Result<(), String> {
    let estado: Option<i64> = conn
        .query_row(
            "SELECT COALESCE(bloqueado,0) FROM warehouses WHERE id=?1",
            params![warehouse_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    match estado {
        Some(0) => Ok(()),
        Some(_) => Err(MSG_ALMACEN_BLOQUEADO.to_string()),
        None => Err("Almacén no encontrado".to_string()),
    }
}

/// Marca como único activo al negocio indicado (en Plan Básico). En Plan Pro
/// simplemente desbloquea todos los negocios.
pub fn activar_negocio(conn: &Connection, es_pro: bool, negocio_id: i64) -> Result<(), String> {
    let existe: Option<i64> = conn
        .query_row(
            "SELECT id FROM negocios WHERE id=?1 AND activo=1",
            params![negocio_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if existe.is_none() {
        return Err("Negocio no encontrado".to_string());
    }
    if es_pro {
        conn.execute("UPDATE negocios SET bloqueado=0 WHERE activo=1", [])
            .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE negocios SET bloqueado = CASE WHEN id=?1 THEN 0 ELSE 1 END
             WHERE activo=1",
            params![negocio_id],
        )
        .map_err(|e| e.to_string())?;
    }
    // El bloqueo WiFi por negocio ya no depende de `es_pro`: se recalcula
    // siempre que cambie cuál negocio está activo (el cupo de cajas no se toca).
    sincronizar_wifi_plan(conn)?;
    Ok(())
}

/// Marca como único activo al almacén indicado (en Plan Básico). En Plan Pro
/// simplemente desbloquea todos los almacenes.
pub fn activar_almacen(conn: &Connection, es_pro: bool, warehouse_id: i64) -> Result<(), String> {
    let existe: Option<i64> = conn
        .query_row(
            "SELECT id FROM warehouses WHERE id=?1",
            params![warehouse_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if existe.is_none() {
        return Err("Almacén no encontrado".to_string());
    }
    if es_pro {
        conn.execute("UPDATE warehouses SET bloqueado=0", [])
            .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE warehouses SET bloqueado = CASE WHEN id=?1 THEN 0 ELSE 1 END",
            params![warehouse_id],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Valida que un dispositivo pueda registrarse como punto WiFi nuevo según el
/// cupo de cajas de la licencia. Un dispositivo ya registrado siempre se
/// permite (aunque esté bloqueado). No inserta ni modifica filas.
pub fn validar_registro_punto(
    conn: &Connection,
    dispositivo_id: &str,
    cajas_extra: Option<u32>,
) -> Result<(), String> {
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE dispositivo_id=?1",
            params![dispositivo_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe > 0 {
        return Ok(());
    }
    let Some(n) = cajas_extra else {
        return Ok(());
    };
    let max_moviles = i64::from(n).saturating_add(1);
    let registrados: i64 = conn
        .query_row("SELECT COUNT(*) FROM wifi_puntos", [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    if registrados >= max_moviles {
        return Err(msg_cajas_limite(n.saturating_add(1)));
    }
    Ok(())
}

/// Estado del cupo de cajas para la UI.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EstadoCajas {
    /// Cupo firmado; `None` = licencia legacy sin límite.
    pub cajas_extra: Option<u32>,
    pub legacy: bool,
    /// Móviles permitidos además de la PC (`1 + cajas_extra`).
    pub moviles_permitidos: Option<u32>,
    /// Total permitido incluyendo la PC (`2 + cajas_extra`).
    pub total_permitido: Option<u32>,
    /// Cajas en uso: la PC más los puntos activos por licencia.
    pub usadas: u32,
    /// Cupo restante (saturando en 0); `None` si es legacy.
    pub disponibles: Option<u32>,
    /// Puntos bloqueados por cupo de licencia.
    pub bloqueadas_licencia: u32,
    /// Puntos bloqueados por plan/negocio.
    pub bloqueadas_plan: u32,
    /// Filas de `wifi_puntos` bloqueadas por plan o por licencia (únicas).
    pub bloqueadas: u32,
    /// Total de cajas registradas incluyendo la PC.
    pub registradas: u32,
}

fn contar(conn: &Connection, sql: &str) -> Result<u32, String> {
    let n: i64 = conn
        .query_row(sql, [], |row| row.get(0))
        .map_err(|e| e.to_string())?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Calcula el estado del cupo de cajas sin modificar la base de datos.
pub fn estado_cajas(
    conn: &Connection,
    cajas_extra: Option<u32>,
) -> Result<EstadoCajas, String> {
    let registradas = contar(conn, "SELECT COUNT(*) FROM wifi_puntos")?.saturating_add(1);
    let activas_licencia = contar(
        conn,
        "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)=0",
    )?;
    let usadas = activas_licencia.saturating_add(1);
    let bloqueadas_licencia = contar(
        conn,
        "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)!=0",
    )?;
    let bloqueadas_plan = contar(
        conn,
        "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado,0)!=0",
    )?;
    let bloqueadas = contar(
        conn,
        "SELECT COUNT(*) FROM wifi_puntos
         WHERE COALESCE(bloqueado,0)!=0 OR COALESCE(bloqueado_licencia,0)!=0",
    )?;
    let moviles_permitidos = cajas_extra.map(|n| n.saturating_add(1));
    let total_permitido = cajas_extra.map(|n| n.saturating_add(2));
    let disponibles = total_permitido.map(|total| total.saturating_sub(usadas));
    Ok(EstadoCajas {
        cajas_extra,
        legacy: cajas_extra.is_none(),
        moviles_permitidos,
        total_permitido,
        usadas,
        disponibles,
        bloqueadas_licencia,
        bloqueadas_plan,
        bloqueadas,
        registradas,
    })
}

/// Marca el punto WiFi indicado como activo por licencia («Mantener activa»).
///
/// No toca `bloqueado` (plan/negocio). Con licencia legacy (`None`) solo
/// desbloquea por licencia el punto. Con `Some(n)`:
/// - si ya está activo por licencia, no cambia nada;
/// - si hay cupo libre, lo desbloquea;
/// - si el cupo está lleno, intercambia: bloquea la caja activa por licencia
///   más antigua y desbloquea la elegida.
pub fn activar_punto_wifi(
    conn: &Connection,
    dispositivo_id: &str,
    cajas_extra: Option<u32>,
) -> Result<(), String> {
    let fila: Option<(Option<i64>,)> = conn
        .query_row(
            "SELECT negocio_id FROM wifi_puntos WHERE dispositivo_id=?1",
            params![dispositivo_id],
            |row| Ok((row.get(0)?,)),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let Some((negocio_id_opt,)) = fila else {
        return Err("Punto WiFi no encontrado".to_string());
    };
    let negocio_id = negocio_id_opt.unwrap_or(0);

    // Se conserva la validación del negocio asignado: un punto de un negocio
    // bloqueado no puede activarse (el bloqueo por plan manda).
    if negocio_id > 0 {
        let estado: Option<i64> = conn
            .query_row(
                "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
                params![negocio_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match estado {
            None => {
                return Err(
                    "El negocio asignado a este punto no existe o está inactivo".to_string(),
                )
            }
            Some(b) if b != 0 => {
                return Err(
                    "El negocio asignado a este punto está bloqueado. Activa primero ese negocio."
                        .to_string(),
                )
            }
            _ => {}
        }
    }

    // Cupo por licencia.
    let Some(n) = cajas_extra else {
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=0 WHERE dispositivo_id=?1",
            params![dispositivo_id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    };

    let activo_por_licencia: i64 = conn
        .query_row(
            "SELECT COALESCE(bloqueado_licencia,0) FROM wifi_puntos WHERE dispositivo_id=?1",
            params![dispositivo_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if activo_por_licencia == 0 {
        return Ok(());
    }

    let max_moviles = i64::from(n).saturating_add(1);
    let activos: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)=0",
            [],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if activos < max_moviles {
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=0 WHERE dispositivo_id=?1",
            params![dispositivo_id],
        )
        .map_err(|e| e.to_string())?;
        return Ok(());
    }

    // Cupo lleno: intercambiar con la caja activa por licencia más antigua.
    let mas_antigua: Option<String> = conn
        .query_row(
            "SELECT dispositivo_id FROM wifi_puntos
             WHERE COALESCE(bloqueado_licencia,0)=0 AND dispositivo_id<>?1
             ORDER BY created_at ASC, rowid ASC LIMIT 1",
            params![dispositivo_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if let Some(antigua) = mas_antigua {
        conn.execute(
            "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id=?1",
            params![antigua],
        )
        .map_err(|e| e.to_string())?;
    }
    conn.execute(
        "UPDATE wifi_puntos SET bloqueado_licencia=0 WHERE dispositivo_id=?1",
        params![dispositivo_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use crate::license::LicenseData;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("vb_plan_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Database::new(dir.clone()).unwrap();
        (db, dir)
    }

    fn insertar_negocio(conn: &Connection, nombre: &str) -> i64 {
        conn.execute(
            "INSERT INTO negocios (nombre, descripcion, activo, created_at)
             VALUES (?1, '', 1, '2026-01-01 10:00:00')",
            params![nombre],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn insertar_almacen(conn: &Connection, nombre: &str) -> i64 {
        conn.execute(
            "INSERT INTO warehouses (nombre, created_at)
             VALUES (?1, '2026-01-01 10:00:00')",
            params![nombre],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn insertar_punto(conn: &Connection, device: &str, negocio_id: Option<i64>) {
        insertar_punto_creado(conn, device, negocio_id, "2026-01-01 10:00:00");
    }

    fn insertar_punto_creado(
        conn: &Connection,
        device: &str,
        negocio_id: Option<i64>,
        created_at: &str,
    ) {
        conn.execute(
            "INSERT INTO wifi_puntos (dispositivo_id, negocio_id, nombre, created_at)
             VALUES (?1, ?2, '', ?3)",
            params![device, negocio_id, created_at],
        )
        .unwrap();
    }

    fn bloqueado_licencia_punto(conn: &Connection, device: &str) -> i64 {
        conn.query_row(
            "SELECT COALESCE(bloqueado_licencia,0) FROM wifi_puntos WHERE dispositivo_id=?1",
            params![device],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn activos_por_licencia(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM wifi_puntos WHERE COALESCE(bloqueado_licencia,0)=0",
            [],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn bloqueado_negocio(conn: &Connection, id: i64) -> i64 {
        conn.query_row(
            "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1",
            params![id],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn bloqueado_almacen(conn: &Connection, id: i64) -> i64 {
        conn.query_row(
            "SELECT COALESCE(bloqueado,0) FROM warehouses WHERE id=?1",
            params![id],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn bloqueado_punto(conn: &Connection, device: &str) -> i64 {
        conn.query_row(
            "SELECT COALESCE(bloqueado,0) FROM wifi_puntos WHERE dispositivo_id=?1",
            params![device],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn licencia_pro_se_detecta_solo_por_feature_pro() {
        let base = LicenseData {
            cliente: "Cliente".into(),
            fingerprint: "FP".into(),
            emitida: "2026-01-01".into(),
            expira: "2027-01-01".into(),
            features: vec!["inventario".into(), "reportes".into()],
            fingerprint_method: None,
            cajas_extra: None,
        };
        assert!(!base.es_pro());
        let demo = LicenseData {
            features: Vec::new(),
            fingerprint_method: Some("demo".into()),
            ..base.clone()
        };
        assert!(!demo.es_pro());
        let pro = LicenseData {
            features: vec!["inventario".into(), "reportes".into(), "pro".into()],
            ..base
        };
        assert!(pro.es_pro());
    }

    #[test]
    fn basico_limita_y_conserva_los_excedentes() {
        let (db, dir) = db_temp("basico");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            let n2 = insertar_negocio(&conn, "Negocio B");
            let a1 = insertar_almacen(&conn, "Almacén A");
            let a2 = insertar_almacen(&conn, "Almacén B");
            insertar_punto(&conn, "p-principal", None);
            insertar_punto(&conn, "p-a", Some(n1));
            insertar_punto(&conn, "p-b", Some(n2));

            sincronizar_bloqueos(&conn, false, None).unwrap();

            // Existen todos los registros (no se pierde información), pero
            // solo queda uno activo por categoría.
            assert_eq!(bloqueado_negocio(&conn, n1), 0);
            assert_eq!(bloqueado_negocio(&conn, n2), 1);
            assert_eq!(bloqueado_almacen(&conn, a1), 0);
            assert_eq!(bloqueado_almacen(&conn, a2), 1);
            // El punto de la tienda principal no consume cupo del plan
            // (sí consume cupo de cajas de la licencia).
            assert_eq!(bloqueado_punto(&conn, "p-principal"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-a"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-b"), 1);
            let total_negocios: i64 = conn
                .query_row("SELECT COUNT(*) FROM negocios", [], |r| r.get(0))
                .unwrap();
            assert_eq!(total_negocios, 2);

            // No se permite crear más en Básico; en Pro sí.
            assert_eq!(
                validar_limite_negocios(&conn, false),
                Err(MSG_NEGOCIO_LIMITE.to_string())
            );
            assert!(validar_limite_negocios(&conn, true).is_ok());
            assert_eq!(
                validar_limite_almacenes(&conn, false),
                Err(MSG_ALMACEN_LIMITE.to_string())
            );
            assert!(validar_limite_almacenes(&conn, true).is_ok());
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pro_desbloquea_todo_y_basico_respeta_eleccion() {
        let (db, dir) = db_temp("pro");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            let n2 = insertar_negocio(&conn, "Negocio B");
            let a1 = insertar_almacen(&conn, "Almacén A");
            let a2 = insertar_almacen(&conn, "Almacén B");
            insertar_punto(&conn, "p-a", Some(n1));
            insertar_punto(&conn, "p-b", Some(n2));

            sincronizar_bloqueos(&conn, true, None).unwrap();
            assert_eq!(bloqueado_negocio(&conn, n1), 0);
            assert_eq!(bloqueado_negocio(&conn, n2), 0);
            assert_eq!(bloqueado_almacen(&conn, a1), 0);
            assert_eq!(bloqueado_almacen(&conn, a2), 0);
            assert_eq!(bloqueado_punto(&conn, "p-a"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-b"), 0);

            // Al volver a Básico se conserva el primero y se bloquea el resto.
            sincronizar_bloqueos(&conn, false, None).unwrap();
            assert_eq!(bloqueado_negocio(&conn, n1), 0);
            assert_eq!(bloqueado_negocio(&conn, n2), 1);
            assert_eq!(bloqueado_almacen(&conn, a1), 0);
            assert_eq!(bloqueado_almacen(&conn, a2), 1);
            assert_eq!(bloqueado_punto(&conn, "p-a"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-b"), 1);

            // Si ya hay una elección (n2 activo), una nueva sincronización la respeta.
            activar_negocio(&conn, false, n2).unwrap();
            assert_eq!(bloqueado_negocio(&conn, n1), 1);
            assert_eq!(bloqueado_negocio(&conn, n2), 0);
            sincronizar_bloqueos(&conn, false, None).unwrap();
            assert_eq!(bloqueado_negocio(&conn, n1), 1);
            assert_eq!(bloqueado_negocio(&conn, n2), 0);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_intercambia_bloqueos_y_actualiza_puntos_wifi() {
        let (db, dir) = db_temp("activar");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            let n2 = insertar_negocio(&conn, "Negocio B");
            let a1 = insertar_almacen(&conn, "Almacén A");
            let a2 = insertar_almacen(&conn, "Almacén B");
            insertar_punto(&conn, "p-a", Some(n1));
            insertar_punto(&conn, "p-b", Some(n2));

            sincronizar_bloqueos(&conn, false, None).unwrap();
            assert_eq!(bloqueado_punto(&conn, "p-a"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-b"), 1);

            // Cambiar el negocio activo bloquea el punto del negocio bloqueado
            // y habilita el punto del negocio recién activado.
            activar_negocio(&conn, false, n2).unwrap();
            assert_eq!(bloqueado_negocio(&conn, n1), 1);
            assert_eq!(bloqueado_negocio(&conn, n2), 0);
            assert_eq!(bloqueado_punto(&conn, "p-a"), 1);
            assert_eq!(bloqueado_punto(&conn, "p-b"), 0);

            // No se puede activar un punto de un negocio bloqueado.
            insertar_punto(&conn, "p-a2", Some(n1));
            assert_eq!(
                activar_punto_wifi(&conn, "p-a2", None),
                Err("El negocio asignado a este punto está bloqueado. Activa primero ese negocio.".to_string())
            );

            // Intercambiar almacén.
            activar_almacen(&conn, false, a2).unwrap();
            assert_eq!(bloqueado_almacen(&conn, a1), 1);
            assert_eq!(bloqueado_almacen(&conn, a2), 0);

            // Activar negocio inexistente falla.
            assert_eq!(
                activar_negocio(&conn, false, 9999),
                Err("Negocio no encontrado".to_string())
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn operaciones_rechazan_negocios_y_almacenes_bloqueados() {
        let (db, dir) = db_temp("operable");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            let n2 = insertar_negocio(&conn, "Negocio B");
            let a1 = insertar_almacen(&conn, "Almacén A");
            let a2 = insertar_almacen(&conn, "Almacén B");
            sincronizar_bloqueos(&conn, false, None).unwrap();

            assert!(validar_negocio_operable(&conn, n1).is_ok());
            assert_eq!(
                validar_negocio_operable(&conn, n2),
                Err(MSG_NEGOCIO_BLOQUEADO.to_string())
            );
            assert_eq!(
                validar_negocio_operable(&conn, 9999),
                Err("Negocio no encontrado".to_string())
            );
            assert!(validar_almacen_operable(&conn, a1).is_ok());
            assert_eq!(
                validar_almacen_operable(&conn, a2),
                Err(MSG_ALMACEN_BLOQUEADO.to_string())
            );
            assert_eq!(
                validar_almacen_operable(&conn, 9999),
                Err("Almacén no encontrado".to_string())
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    // ---- Cupo de cajas por licencia ----

    #[test]
    fn cupo_some_0_conserva_el_mas_antiguo_y_bloquea_el_resto() {
        let (db, dir) = db_temp("cupo0");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-viejo", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-medio", None, "2026-01-02 10:00:00");
            insertar_punto_creado(&conn, "p-nuevo", None, "2026-01-03 10:00:00");

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-viejo"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-medio"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-nuevo"), 1);
            // Los excedentes se conservan: solo se marcan.
            let total: i64 = conn
                .query_row("SELECT COUNT(*) FROM wifi_puntos", [], |r| r.get(0))
                .unwrap();
            assert_eq!(total, 3);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn legacy_none_no_limita_y_desbloquea_por_licencia() {
        let (db, dir) = db_temp("legacy");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..5 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    None,
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1);

            sincronizar_bloqueos(&conn, false, None).unwrap();
            assert_eq!(activos_por_licencia(&conn), 5, "legacy no limita cajas");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn some_1_y_some_2_habilitan_dos_y_tres_moviles() {
        let (db, dir) = db_temp("cupos");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..4 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    None,
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }
            sincronizar_bloqueos(&conn, false, Some(1)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 2);
            sincronizar_bloqueos(&conn, false, Some(2)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 3);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-0"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-3"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn subir_cupo_desbloquea_los_bloqueados_mas_antiguos() {
        let (db, dir) = db_temp("subir");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..3 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    None,
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 1);

            sincronizar_bloqueos(&conn, false, Some(1)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 2);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-0"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_punto_wifi_intercambia_con_el_activo_mas_antiguo_sin_tocar_plan() {
        let (db, dir) = db_temp("activar_cupo");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            insertar_punto_creado(&conn, "p-vieja", Some(n1), "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-nueva", Some(n1), "2026-01-02 10:00:00");
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(bloqueado_licencia_punto(&conn, "p-vieja"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-nueva"), 1);
            let plan_antes = (
                bloqueado_punto(&conn, "p-vieja"),
                bloqueado_punto(&conn, "p-nueva"),
            );

            activar_punto_wifi(&conn, "p-nueva", Some(0)).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-vieja"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-nueva"), 0);
            assert_eq!(activos_por_licencia(&conn), 1);
            assert_eq!(
                (
                    bloqueado_punto(&conn, "p-vieja"),
                    bloqueado_punto(&conn, "p-nueva")
                ),
                plan_antes,
                "el cupo no debe tocar el bloqueo por plan/negocio"
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_punto_wifi_legacy_desbloquea_por_licencia() {
        let (db, dir) = db_temp("activar_legacy");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id='p-1'",
                [],
            )
            .unwrap();

            activar_punto_wifi(&conn, "p-1", None).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(
                activar_punto_wifi(&conn, "p-inexistente", None),
                Err("Punto WiFi no encontrado".to_string())
            );
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bajar_cupo_no_borra_puntos_ni_ventas() {
        let (db, dir) = db_temp("bajar");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..3 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    None,
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }
            conn.execute(
                "INSERT INTO sales (total, created_at) VALUES (10, '2026-01-01 10:00:00')",
                [],
            )
            .unwrap();

            sincronizar_bloqueos(&conn, false, Some(2)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 3);

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-0"), 0);
            let puntos: i64 = conn
                .query_row("SELECT COUNT(*) FROM wifi_puntos", [], |r| r.get(0))
                .unwrap();
            let ventas: i64 = conn
                .query_row("SELECT COUNT(*) FROM sales", [], |r| r.get(0))
                .unwrap();
            assert_eq!(puntos, 3);
            assert_eq!(ventas, 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tienda_principal_cuenta_para_el_cupo() {
        let (db, dir) = db_temp("principal_cupo");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            insertar_punto_creado(&conn, "pc-principal", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-negocio", Some(n1), "2026-01-02 10:00:00");

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();

            assert_eq!(bloqueado_punto(&conn, "pc-principal"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "pc-principal"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-negocio"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bloqueo_plan_y_licencia_son_independientes() {
        let (db, dir) = db_temp("plan_licencia");
        {
            let conn = db.conn.lock().unwrap();
            let n2 = insertar_negocio(&conn, "Negocio inactivo");
            conn.execute("UPDATE negocios SET activo=0 WHERE id=?1", params![n2])
                .unwrap();
            // El punto del negocio inactivo es el más antiguo: el plan lo
            // bloquea y la licencia lo conserva activa.
            insertar_punto_creado(&conn, "p-plan", Some(n2), "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-libre", None, "2026-01-02 10:00:00");

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();

            assert_eq!(bloqueado_punto(&conn, "p-plan"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-plan"), 0);
            assert_eq!(bloqueado_punto(&conn, "p-libre"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-libre"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn validar_registro_punto_respeta_cupo_y_legacy() {
        let (db, dir) = db_temp("registro");
        {
            let conn = db.conn.lock().unwrap();
            // Sin puntos registrados cabe una caja nueva.
            assert!(validar_registro_punto(&conn, "nueva", Some(0)).is_ok());
            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            // Cupo lleno (1 móvil): rechaza una caja nueva.
            assert_eq!(
                validar_registro_punto(&conn, "nueva", Some(0)),
                Err(msg_cajas_limite(1))
            );
            // Un dispositivo ya registrado se permite aunque esté bloqueado.
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id='p-1'",
                [],
            )
            .unwrap();
            assert!(validar_registro_punto(&conn, "p-1", Some(0)).is_ok());
            // Con más cupo o licencia legacy se permite.
            assert!(validar_registro_punto(&conn, "nueva", Some(1)).is_ok());
            assert!(validar_registro_punto(&conn, "nueva", None).is_ok());
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn estado_cajas_calcula_conteos_y_legacy() {
        let (db, dir) = db_temp("estado");
        {
            let conn = db.conn.lock().unwrap();
            let vacio = estado_cajas(&conn, Some(0)).unwrap();
            assert_eq!(vacio.cajas_extra, Some(0));
            assert!(!vacio.legacy);
            assert_eq!(vacio.moviles_permitidos, Some(1));
            assert_eq!(vacio.total_permitido, Some(2));
            assert_eq!(vacio.usadas, 1, "la PC siempre cuenta");
            assert_eq!(vacio.disponibles, Some(1));
            assert_eq!(vacio.registradas, 1);
            assert_eq!(vacio.bloqueadas, 0);
            assert_eq!(vacio.bloqueadas_licencia, 0);
            assert_eq!(vacio.bloqueadas_plan, 0);

            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-2", None, "2026-01-02 10:00:00");
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            let lleno = estado_cajas(&conn, Some(0)).unwrap();
            assert_eq!(lleno.registradas, 3);
            assert_eq!(lleno.usadas, 2);
            assert_eq!(lleno.disponibles, Some(0));
            assert_eq!(lleno.bloqueadas_licencia, 1);
            assert_eq!(lleno.bloqueadas, 1);

            let legacy = estado_cajas(&conn, None).unwrap();
            assert!(legacy.legacy);
            assert_eq!(legacy.cajas_extra, None);
            assert_eq!(legacy.moviles_permitidos, None);
            assert_eq!(legacy.total_permitido, None);
            assert_eq!(legacy.disponibles, None);
            assert_eq!(legacy.registradas, 3);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    // ---- Correcciones de revisión de la Tarea 02 ----

    #[test]
    fn orden_por_antiguedad_respeta_created_at_y_fila_vacia() {
        let (db, dir) = db_temp("antiguedad");
        {
            let conn = db.conn.lock().unwrap();
            // Insertados desordenados a propósito.
            insertar_punto_creado(&conn, "p-medio", None, "2026-02-01 10:00:00");
            insertar_punto_creado(&conn, "p-vacio", None, "");
            insertar_punto_creado(&conn, "p-nuevo", None, "2026-03-01 10:00:00");
            insertar_punto_creado(&conn, "p-viejo", None, "2026-01-01 10:00:00");

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();

            // `created_at` vacío se trata como el más antiguo y ordena estable.
            assert_eq!(bloqueado_licencia_punto(&conn, "p-vacio"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-viejo"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-medio"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-nuevo"), 1);

            // Con un cupo más, el siguiente en antigüedad es p-viejo.
            sincronizar_bloqueos(&conn, false, Some(1)).unwrap();
            assert_eq!(bloqueado_licencia_punto(&conn, "p-vacio"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-viejo"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-medio"), 1);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-nuevo"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_punto_wifi_con_cupo_libre_desbloquea_sin_bloquear_a_otros() {
        let (db, dir) = db_temp("activar_libre");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-2", None, "2026-01-02 10:00:00");
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 1);

            // Con cupo Some(1) hay lugar para 2 móviles: se desbloquea p-2
            // sin bloquear a p-1.
            activar_punto_wifi(&conn, "p-2", Some(1)).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 0);
            assert_eq!(activos_por_licencia(&conn), 2);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_punto_wifi_con_cupo_excedido_no_entra_en_panic() {
        let (db, dir) = db_temp("activar_excedido");
        {
            let conn = db.conn.lock().unwrap();
            for i in 0..3 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    None,
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            // Forzar un exceso (p. ej. base editada a mano): 2 activas con cupo 1.
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=0 WHERE dispositivo_id='p-1'",
                [],
            )
            .unwrap();
            assert_eq!(activos_por_licencia(&conn), 2);

            activar_punto_wifi(&conn, "p-2", Some(0)).unwrap();

            // Sin panic: el intercambio deja activa la caja elegida y bloquea
            // por licencia a la activa más antigua (p-0); el exceso previo se
            // mantiene (2 activas) hasta un sync posterior.
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 0);
            assert_eq!(
                bloqueado_licencia_punto(&conn, "p-0"),
                1,
                "el intercambio debe bloquear a la activa más antigua"
            );
            assert_eq!(activos_por_licencia(&conn), 2);

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1, "el sync corrige el exceso");
            assert_eq!(
                bloqueado_licencia_punto(&conn, "p-1"),
                0,
                "el sync conserva la activa más antigua"
            );
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 1);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn estado_cajas_bloqueadas_no_duplica_filas_con_doble_bloqueo() {
        let (db, dir) = db_temp("estado_doble");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-ambos", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-plan", None, "2026-01-02 10:00:00");
            insertar_punto_creado(&conn, "p-licencia", None, "2026-01-03 10:00:00");
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado=1, bloqueado_licencia=1
                 WHERE dispositivo_id='p-ambos'",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado=1 WHERE dispositivo_id='p-plan'",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado_licencia=1 WHERE dispositivo_id='p-licencia'",
                [],
            )
            .unwrap();

            let estado = estado_cajas(&conn, Some(0)).unwrap();

            // p-ambos cuenta una sola vez en `bloqueadas`, pero aparece en
            // ambos desgloses.
            assert_eq!(estado.bloqueadas, 3);
            assert_eq!(estado.bloqueadas_plan, 2);
            assert_eq!(estado.bloqueadas_licencia, 2);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn estado_cajas_legacy_mantiene_conteos_sin_disponibles() {
        let (db, dir) = db_temp("estado_legacy");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-2", None, "2026-01-02 10:00:00");
            conn.execute(
                "UPDATE wifi_puntos SET bloqueado=1 WHERE dispositivo_id='p-2'",
                [],
            )
            .unwrap();

            let estado = estado_cajas(&conn, None).unwrap();

            assert!(estado.legacy);
            assert_eq!(estado.cajas_extra, None);
            assert_eq!(estado.disponibles, None);
            assert_eq!(estado.moviles_permitidos, None);
            assert_eq!(estado.total_permitido, None);
            assert_eq!(estado.usadas, 3, "la PC más las 2 activas por licencia");
            assert_eq!(estado.bloqueadas_plan, 1);
            assert_eq!(estado.bloqueadas_licencia, 0);
            assert_eq!(estado.bloqueadas, 1);
            assert_eq!(estado.registradas, 3);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cupo_de_cajas_aplica_igual_en_pro_y_basico() {
        let (db, dir) = db_temp("cupo_pro");
        {
            let conn = db.conn.lock().unwrap();
            let n1 = insertar_negocio(&conn, "Negocio A");
            let n2 = insertar_negocio(&conn, "Negocio B");
            let a1 = insertar_almacen(&conn, "Almacén A");
            let a2 = insertar_almacen(&conn, "Almacén B");
            for i in 0..3 {
                insertar_punto_creado(
                    &conn,
                    &format!("p-{i}"),
                    Some(n1),
                    &format!("2026-01-0{} 10:00:00", i + 1),
                );
            }

            // Plan Pro: no limita negocios/almacenes, pero el cupo de cajas de
            // la licencia sigue siendo el mismo que en Básico.
            sincronizar_bloqueos(&conn, true, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1, "Pro no amplía el cupo de cajas");
            assert_eq!(bloqueado_negocio(&conn, n1), 0);
            assert_eq!(bloqueado_negocio(&conn, n2), 0);
            assert_eq!(bloqueado_almacen(&conn, a1), 0);
            assert_eq!(bloqueado_almacen(&conn, a2), 0);

            // Básico: los mismos puntos activos por licencia; solo cambia el plan.
            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 1);
            assert_eq!(bloqueado_negocio(&conn, n1), 0);
            assert_eq!(bloqueado_negocio(&conn, n2), 1);
            assert_eq!(bloqueado_almacen(&conn, a1), 0);
            assert_eq!(bloqueado_almacen(&conn, a2), 1);

            // `estado_cajas` expone el cupo firmado para cualquier n.
            let estado = estado_cajas(&conn, Some(2)).unwrap();
            assert_eq!(estado.moviles_permitidos, Some(3));
            assert_eq!(estado.total_permitido, Some(4));

            // Subir el cupo desbloquea a los más antiguos aunque sea Pro.
            sincronizar_bloqueos(&conn, true, Some(2)).unwrap();
            assert_eq!(activos_por_licencia(&conn), 3);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn tienda_principal_puede_quedar_bloqueada_por_licencia() {
        let (db, dir) = db_temp("principal_bloqueada");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-movil", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "pc-principal", None, "2026-01-02 10:00:00");

            sincronizar_bloqueos(&conn, false, Some(0)).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-movil"), 0);
            assert_eq!(
                bloqueado_licencia_punto(&conn, "pc-principal"),
                1,
                "la tienda principal también consume cupo y puede quedar bloqueada por licencia"
            );
            assert_eq!(
                bloqueado_punto(&conn, "pc-principal"),
                0,
                "la tienda principal nunca se bloquea por plan"
            );

            // Al ampliar el cupo se desbloquea la más antigua pendiente.
            sincronizar_bloqueos(&conn, false, Some(1)).unwrap();
            assert_eq!(bloqueado_licencia_punto(&conn, "pc-principal"), 0);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn activar_punto_wifi_ya_activo_es_noop() {
        let (db, dir) = db_temp("activar_noop");
        {
            let conn = db.conn.lock().unwrap();
            insertar_punto_creado(&conn, "p-1", None, "2026-01-01 10:00:00");
            insertar_punto_creado(&conn, "p-2", None, "2026-01-02 10:00:00");
            insertar_punto_creado(&conn, "p-3", None, "2026-01-03 10:00:00");
            // Con Some(1) quedan activas p-1 y p-2; p-3 queda bloqueada.
            sincronizar_bloqueos(&conn, false, Some(1)).unwrap();
            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-2"), 0);
            assert_eq!(bloqueado_licencia_punto(&conn, "p-3"), 1);

            // El cupo está lleno: sin la guarda de no-op, el intercambio
            // bloquearía a p-2 (la activa más antigua distinta de la elegida).
            activar_punto_wifi(&conn, "p-1", Some(1)).unwrap();

            assert_eq!(bloqueado_licencia_punto(&conn, "p-1"), 0);
            assert_eq!(
                bloqueado_licencia_punto(&conn, "p-2"),
                0,
                "elegir la ya activa no debe bloquear a otra"
            );
            assert_eq!(bloqueado_licencia_punto(&conn, "p-3"), 1);
            assert_eq!(activos_por_licencia(&conn), 2);
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
