use serde::Serialize;
use tauri::State;
use crate::database::Database;

#[derive(Debug, Serialize, Clone)]
pub struct Movement {
    pub id: i64,
    pub tipo: String,
    pub descripcion: String,
    pub product_id: Option<i64>,
    pub cantidad: Option<f64>,
    pub unidad_medida: Option<String>,
    pub referencia_id: Option<i64>,
    pub created_at: String,
}

#[tauri::command]
pub fn listar_movimientos(db: State<Database>) -> Result<Vec<Movement>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn.prepare(
        "SELECT id, tipo, descripcion, product_id, cantidad, unidad_medida, referencia_id, created_at
         FROM movements ORDER BY created_at DESC LIMIT 500"
    ).map_err(|e| e.to_string())?;
    let movs = stmt.query_map([], |row| {
        Ok(Movement {
            id: row.get(0)?,
            tipo: row.get(1)?,
            descripcion: row.get(2)?,
            product_id: row.get(3)?,
            cantidad: row.get(4)?,
            unidad_medida: row.get(5)?,
            referencia_id: row.get(6)?,
            created_at: row.get(7)?,
        })
    }).map_err(|e| e.to_string())?
    .filter_map(|r| r.ok())
    .collect();
    Ok(movs)
}

#[tauri::command]
pub fn limpiar_movimientos(db: State<Database>) -> Result<String, String> {
    db.licencia.validar()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let deleted = conn.execute("DELETE FROM movements", []).map_err(|e| e.to_string())?;
    Ok(format!("Historial de movimientos limpiado ({} registros eliminados)", deleted))
}
