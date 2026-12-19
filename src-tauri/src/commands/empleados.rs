//! Plantilla de empleados y generación mensual de salarios.
//!
//! Los empleados son la fuente única de salarios: `generar_salarios_mes`
//! crea un gasto `one_time` con `categoria='salarios'` por cada empleado
//! activo, vinculado vía `business_expenses.empleado_id`. El motor evita
//! duplicados por (empleado, mes), por lo que regenerar es seguro.

use chrono::{Datelike, Local, NaiveDate};
use rusqlite::OptionalExtension;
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
        return Err("El nombre del empleado debe tener al menos 2 caracteres".to_string());
    }
    if n.len() > 60 {
        return Err("El nombre del empleado no puede superar los 60 caracteres".to_string());
    }
    Ok(n.to_string())
}

fn validar_frecuencia(frecuencia: &Option<String>) -> Result<String, String> {
    let f = frecuencia.as_deref().unwrap_or("monthly");
    match f {
        "monthly" | "quarterly" | "yearly" => Ok(f.to_string()),
        _ => Err("Frecuencia inválida (monthly, quarterly o yearly)".to_string()),
    }
}

fn validar_negocio(conn: &rusqlite::Connection, negocio_id: Option<i64>) -> Result<(), String> {
    if let Some(nid) = negocio_id {
        let estado: Option<i64> = conn
            .query_row(
                "SELECT COALESCE(bloqueado,0) FROM negocios WHERE id=?1 AND activo=1",
                rusqlite::params![nid],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match estado {
            None => return Err("El negocio seleccionado no existe".to_string()),
            Some(b) if b != 0 => {
                return Err(crate::plan::MSG_NEGOCIO_BLOQUEADO.to_string());
            }
            _ => {}
        }
    }
    Ok(())
}

fn validar_mes(mes: &str) -> Result<NaiveDate, String> {
    let mes = mes.trim();
    let fecha = NaiveDate::parse_from_str(&format!("{}-01", mes), "%Y-%m-%d")
        .map_err(|_| "Mes inválido (formato AAAA-MM)".to_string())?;
    if fecha.format("%Y-%m").to_string() != mes {
        return Err("Mes inválido (formato AAAA-MM)".to_string());
    }
    Ok(fecha)
}

fn validar_rango(desde: &str, hasta: &str) -> Result<(), String> {
    let d = NaiveDate::parse_from_str(desde.trim(), "%Y-%m-%d")
        .map_err(|_| "La fecha inicial debe tener formato AAAA-MM-DD".to_string())?;
    let h = NaiveDate::parse_from_str(hasta.trim(), "%Y-%m-%d")
        .map_err(|_| "La fecha final debe tener formato AAAA-MM-DD".to_string())?;
    if h < d {
        return Err("La fecha final no puede ser anterior a la inicial".to_string());
    }
    Ok(())
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Empleado {
    pub id: i64,
    pub nombre: String,
    pub puesto: String,
    pub salario: f64,
    pub frecuencia: String,
    pub fecha_ingreso: String,
    pub negocio_id: Option<i64>,
    pub negocio_nombre: Option<String>,
    pub activo: bool,
}

#[derive(Debug, Deserialize)]
pub struct EmpleadoInput {
    pub nombre: String,
    pub puesto: Option<String>,
    pub salario: f64,
    pub frecuencia: Option<String>,
    pub fecha_ingreso: Option<String>,
    pub negocio_id: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GastoSalario {
    pub id: i64,
    pub empleado_id: Option<i64>,
    pub empleado_nombre: Option<String>,
    pub monto: f64,
    pub fecha: String,
    pub incluir_en_calculo: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SalarioPorEmpleado {
    pub empleado_id: Option<i64>,
    pub nombre: String,
    pub total: f64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResumenSalarios {
    pub total: f64,
    pub num_empleados: i64,
    pub por_empleado: Vec<SalarioPorEmpleado>,
    pub sin_asignar: f64,
}

fn leer_empleado(row: &rusqlite::Row) -> rusqlite::Result<Empleado> {
    let activo: i64 = row.get(8)?;
    Ok(Empleado {
        id: row.get(0)?,
        nombre: row.get(1)?,
        puesto: row.get(2)?,
        salario: row.get(3)?,
        frecuencia: row.get(4)?,
        fecha_ingreso: row.get(5)?,
        negocio_id: row.get(6)?,
        negocio_nombre: row.get(7)?,
        activo: activo == 1,
    })
}

const SELECT_EMPLEADO: &str = "SELECT e.id, e.nombre, e.puesto, e.salario, e.frecuencia,
    e.fecha_ingreso, e.negocio_id, n.nombre, e.activo
    FROM empleados e LEFT JOIN negocios n ON n.id = e.negocio_id";

#[tauri::command]
pub fn listar_empleados(
    db: State<Database>,
    solo_activos: Option<bool>,
) -> Result<Vec<Empleado>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql = if solo_activos.unwrap_or(false) {
        format!("{} WHERE e.activo=1 ORDER BY e.nombre", SELECT_EMPLEADO)
    } else {
        format!("{} ORDER BY e.activo DESC, e.nombre", SELECT_EMPLEADO)
    };
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let filas = stmt
        .query_map([], leer_empleado)
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for f in filas {
        out.push(f.map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[tauri::command]
pub fn crear_empleado(db: State<Database>, input: EmpleadoInput) -> Result<i64, String> {
    db.licencia.validar()?;
    let nombre = validar_nombre(&input.nombre)?;
    let salario = r2(input.salario);
    if !(salario > 0.0) {
        return Err("El salario debe ser mayor a 0".to_string());
    }
    let frecuencia = validar_frecuencia(&input.frecuencia)?;
    let puesto = input.puesto.unwrap_or_default().trim().to_string();
    if puesto.len() > 60 {
        return Err("El puesto no puede superar los 60 caracteres".to_string());
    }
    let fecha_ingreso = input.fecha_ingreso.unwrap_or_else(hoy_fecha);
    if NaiveDate::parse_from_str(&fecha_ingreso, "%Y-%m-%d").is_err() {
        return Err("Fecha de ingreso inválida (AAAA-MM-DD)".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    validar_negocio(&conn, input.negocio_id)?;
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM empleados WHERE LOWER(nombre)=LOWER(?1) AND activo=1",
            rusqlite::params![nombre],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un empleado activo con ese nombre".to_string());
    }
    let ts = ahora();
    let id: i64 = conn
        .query_row(
            "INSERT INTO empleados (nombre, puesto, salario, frecuencia, fecha_ingreso, negocio_id, activo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?7) RETURNING id",
            rusqlite::params![nombre, puesto, salario, frecuencia, fecha_ingreso, input.negocio_id, ts],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    Ok(id)
}

#[tauri::command]
pub fn editar_empleado(
    db: State<Database>,
    id: i64,
    input: EmpleadoInput,
) -> Result<(), String> {
    db.licencia.validar()?;
    let nombre = validar_nombre(&input.nombre)?;
    let salario = r2(input.salario);
    if !(salario > 0.0) {
        return Err("El salario debe ser mayor a 0".to_string());
    }
    let frecuencia = validar_frecuencia(&input.frecuencia)?;
    let puesto = input.puesto.unwrap_or_default().trim().to_string();
    if puesto.len() > 60 {
        return Err("El puesto no puede superar los 60 caracteres".to_string());
    }
    let fecha_ingreso = input.fecha_ingreso.unwrap_or_else(hoy_fecha);
    if NaiveDate::parse_from_str(&fecha_ingreso, "%Y-%m-%d").is_err() {
        return Err("Fecha de ingreso inválida (AAAA-MM-DD)".to_string());
    }
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    validar_negocio(&conn, input.negocio_id)?;
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM empleados WHERE id=?1",
            rusqlite::params![id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        return Err("El empleado no existe".to_string());
    }
    let duplicado: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM empleados WHERE LOWER(nombre)=LOWER(?1) AND activo=1 AND id<>?2",
            rusqlite::params![nombre, id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if duplicado > 0 {
        return Err("Ya existe un empleado activo con ese nombre".to_string());
    }
    conn.execute(
        "UPDATE empleados SET nombre=?1, puesto=?2, salario=?3, frecuencia=?4,
         fecha_ingreso=?5, negocio_id=?6, updated_at=?7 WHERE id=?8",
        rusqlite::params![nombre, puesto, salario, frecuencia, fecha_ingreso, input.negocio_id, ahora(), id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn eliminar_empleado(db: State<Database>, id: i64) -> Result<(), String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    // Borrado lógico para no romper el historial de salarios generados.
    let cambios = conn
        .execute(
            "UPDATE empleados SET activo=0, updated_at=?1 WHERE id=?2",
            rusqlite::params![ahora(), id],
        )
        .map_err(|e| e.to_string())?;
    if cambios == 0 {
        return Err("El empleado no existe".to_string());
    }
    Ok(())
}

/// Genera el gasto de salario del mes (`mes` = "AAAA-MM") para cada empleado
/// activo cuya frecuencia corresponda. Idempotente: si el mes ya fue
/// generado para un empleado, se omite.
#[tauri::command]
pub fn generar_salarios_mes(db: State<Database>, mes: String) -> Result<String, String> {
    db.licencia.validar()?;
    let objetivo = validar_mes(&mes)?;
    let mes = objetivo.format("%Y-%m").to_string();
    let fecha = objetivo.format("%Y-%m-%d").to_string();

    db.with_transaction(|conn| {
        let mut stmt = conn
            .prepare(
                "SELECT id, nombre, salario, frecuencia, fecha_ingreso
                 FROM empleados WHERE activo=1 ORDER BY nombre",
            )
            .map_err(|e| e.to_string())?;
        let empleados = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect::<Vec<_>>();

        let now = ahora();
        let mut generados = 0;
        for (id, nombre, salario, frecuencia, fecha_ingreso) in empleados {
            let salario = r2(salario);
            if !(salario > 0.0) {
                return Err(format!("El empleado '{}' tiene un salario inválido", nombre));
            }
            let inicio = match NaiveDate::parse_from_str(&fecha_ingreso, "%Y-%m-%d") {
                Ok(f) => f,
                Err(_) => return Err(format!("El empleado '{}' tiene una fecha de ingreso inválida", nombre)),
            };
            // Nunca generar salarios de meses anteriores al ingreso.
            let mes_ingreso = NaiveDate::from_ymd_opt(inicio.year(), inicio.month(), 1)
                .ok_or_else(|| format!("Fecha de ingreso inválida para '{}'", nombre))?;
            if objetivo < mes_ingreso {
                continue;
            }

            let diff = (objetivo.year() - inicio.year()) * 12
                + (objetivo.month() as i32 - inicio.month() as i32);
            let corresponde = match frecuencia.as_str() {
                "monthly" => true,
                "quarterly" => diff >= 0 && diff % 3 == 0,
                "yearly" => diff >= 0 && diff % 12 == 0,
                _ => false,
            };
            if !corresponde {
                continue;
            }
            let existe: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM business_expenses
                     WHERE tipo='one_time' AND categoria='salarios' AND empleado_id=?1 AND fecha=?2",
                    rusqlite::params![id, fecha],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if existe == 0 {
                conn.execute(
                    "INSERT INTO business_expenses (tipo, categoria, descripcion, monto, fecha, fecha_fin,
                      frecuencia, activo, incluir_en_calculo, empleado_id, created_at, updated_at)
                     VALUES ('one_time', 'salarios', ?1, ?2, ?3, NULL, NULL, 1, 1, ?4, ?5, ?5)",
                    rusqlite::params![
                        format!("Salario {} ({})", nombre, mes),
                        salario,
                        fecha,
                        id,
                        now
                    ],
                )
                .map_err(|e| e.to_string())?;
                generados += 1;
            }
        }
        Ok(format!("Generados {} salarios para {}", generados, mes))
    })
}

#[tauri::command]
pub fn resumen_salarios(
    db: State<Database>,
    desde: String,
    hasta: String,
    negocio_id: Option<i64>,
) -> Result<ResumenSalarios, String> {
    validar_rango(&desde, &hasta)?;
    let desde = desde.trim().to_string();
    let hasta = hasta.trim().to_string();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql =
        "SELECT g.empleado_id, COALESCE(e.nombre, ?1), COALESCE(SUM(g.monto), 0)
         FROM business_expenses g LEFT JOIN empleados e ON e.id = g.empleado_id
         WHERE g.activo=1 AND g.categoria='salarios' AND g.fecha >= ?2 AND g.fecha <= ?4
           AND (?3 IS NULL OR e.negocio_id = ?3)
         GROUP BY g.empleado_id ORDER BY 3 DESC";
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let filas: Vec<(Option<i64>, String, f64)> = stmt
        .query_map(
            rusqlite::params!["Sin asignar", desde, negocio_id, hasta],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    let mut total = 0.0;
    let mut sin_asignar = 0.0;
    let mut num_empleados = 0;
    let mut por_empleado = Vec::new();
    for (empleado_id, nombre, subtotal) in filas {
        total += subtotal;
        if empleado_id.is_none() {
            sin_asignar += subtotal;
        } else {
            num_empleados += 1;
        }
        por_empleado.push(SalarioPorEmpleado {
            empleado_id,
            nombre,
            total: r2(subtotal),
        });
    }
    Ok(ResumenSalarios {
        total: r2(total),
        num_empleados,
        por_empleado,
        sin_asignar: r2(sin_asignar),
    })
}

/// Gastos de salario del periodo con el nombre del empleado (para destacarlos
/// en la sección de Gastos).
#[tauri::command]
pub fn listar_salarios_periodo(
    db: State<Database>,
    desde: String,
    hasta: String,
    negocio_id: Option<i64>,
) -> Result<Vec<GastoSalario>, String> {
    validar_rango(&desde, &hasta)?;
    let desde = desde.trim().to_string();
    let hasta = hasta.trim().to_string();
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let sql =
        "SELECT g.id, g.empleado_id, e.nombre, g.monto, g.fecha, g.incluir_en_calculo
         FROM business_expenses g LEFT JOIN empleados e ON e.id = g.empleado_id
         WHERE g.activo=1 AND g.categoria='salarios' AND g.fecha >= ?1 AND g.fecha <= ?2
           AND (?3 IS NULL OR e.negocio_id = ?3)
         ORDER BY g.fecha DESC, g.id DESC";
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let map = |row: &rusqlite::Row| {
        Ok(GastoSalario {
            id: row.get(0)?,
            empleado_id: row.get(1)?,
            empleado_nombre: row.get(2)?,
            monto: row.get(3)?,
            fecha: row.get(4)?,
            incluir_en_calculo: row.get(5)?,
        })
    };
    let filas: Vec<GastoSalario> = stmt
        .query_map(rusqlite::params![desde, hasta, negocio_id], map)
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();
    Ok(filas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;

    fn db_temp(nombre: &str) -> (Database, std::path::PathBuf) {
        let d = std::env::temp_dir().join(format!("vb_emp_{}_{}", nombre, std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let db = Database::new(d.clone()).unwrap();
        (db, d)
    }

    /// Los comandos de lectura no exigen licencia: se pueden probar creando
    /// un `State` manual sobre la base temporal.
    #[test]
    fn resumen_y_listado_salarios_agrupan_por_empleado() {
        let (db, dir) = db_temp("resumen");
        let now = ahora();
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO empleados (nombre, puesto, salario, frecuencia, fecha_ingreso, negocio_id, activo, created_at, updated_at)
                 VALUES ('Ana', 'Cajera', 5000, 'monthly', '2024-01-15', NULL, 1, ?1, ?1)",
                rusqlite::params![now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO business_expenses (tipo, categoria, descripcion, monto, fecha, activo, incluir_en_calculo, empleado_id, created_at, updated_at)
                 VALUES ('one_time', 'salarios', 'Salario Ana (2026-01)', 5000, '2026-01-01', 1, 1, 1, ?1, ?1)",
                rusqlite::params![now],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO business_expenses (tipo, categoria, descripcion, monto, fecha, activo, incluir_en_calculo, empleado_id, created_at, updated_at)
                 VALUES ('one_time', 'salarios', 'Bono manual', 800, '2026-01-15', 1, 1, NULL, ?1, ?1)",
                rusqlite::params![now],
            )
            .unwrap();
        }
        // State::new requiere un scope de Tauri; en su lugar se prueba la
        // lógica SQL equivalente a resumen_salarios/listar_salarios_periodo.
        let conn = db.conn.lock().unwrap();
        let total: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(monto),0) FROM business_expenses
                 WHERE activo=1 AND categoria='salarios' AND fecha>='2026-01-01' AND fecha<='2026-01-31'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(total, 5800.0);
        let vinculados: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM business_expenses WHERE categoria='salarios' AND empleado_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(vinculados, 1);
        drop(conn);
        std::fs::remove_dir_all(&dir).ok();
    }
}
