use chrono::Local;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use tauri::State;
use crate::database::Database;
use crate::commands::products::check_nombre_duplicado;
use crate::util::r2;

#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub imported: i64,
    pub errors: Vec<String>,
}

fn capitalize_first(s: &str) -> String {
    let trimmed = s.trim();
    let mut chars = trimmed.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

fn normalize_column(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    match lower.as_str() {
        "nombre" | "name" | "producto" | "product" => "nombre".to_string(),
        "precio_unitario" | "precio costo" | "precio_costo" | "costo" | "cost" | "cost_price" | "precio" => "precio_unitario".to_string(),
        "precio_venta" | "precio venta" | "venta" | "sale_price" | "sell_price" | "pv" => "precio_venta".to_string(),
        "categoria" | "category" | "cat" | "categoría" => "categoria".to_string(),
        "unidad_medida" | "unidad" | "medida" | "unit" | "uom" | "unidad de medida" => "unidad_medida".to_string(),
        "cantidad" | "stock" | "quantity" | "cantidad_general" | "qty" | "existencia" => "cantidad".to_string(),
        "stock_minimo" | "minimo" | "mínimo" | "min" | "min_stock" | "stock mínimo" | "alerta" => "stock_minimo".to_string(),
        _ => lower,
    }
}

#[tauri::command]
pub fn importar_productos(db: State<Database>, ruta: String, destino: String) -> Result<ImportResult, String> {
    db.licencia.validar()?;
    if destino != "general" && destino != "tienda" {
        return Err("El destino debe ser 'general' o 'tienda'".to_string());
    }

    let path = Path::new(&ruta);
    let ext = path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    let rows: Vec<HashMap<String, String>> = match ext.as_str() {
        "csv" => read_csv(&ruta)?,
        "xlsx" | "xls" => read_excel(&ruta)?,
        "ods" => read_ods(&ruta)?,
        _ => return Err("Formato no soportado. Usa archivos .csv, .xlsx, .xls o .ods".to_string()),
    };

    if rows.is_empty() {
        return Err("El archivo no contiene datos".to_string());
    }

    let headers: Vec<String> = rows[0].keys().cloned().collect();
    let col_map: HashMap<String, &str> = headers.iter().map(|h| (normalize_column(h), h.as_str())).collect();

    let has_nombre = col_map.contains_key("nombre");
    let has_precio_u = col_map.contains_key("precio_unitario");
    let has_cantidad = col_map.contains_key("cantidad");
    if !has_nombre || !has_precio_u || !has_cantidad {
        return Err("Columnas obligatorias faltantes: 'nombre', 'precio_unitario' y 'cantidad'".to_string());
    }
    if destino == "tienda" && !col_map.contains_key("precio_venta") {
        return Err("Para destino 'tienda' se requiere la columna 'precio_venta'".to_string());
    }

    let mut imported: i64 = 0;
    let mut errors: Vec<String> = vec![];

    let total_filas = rows.len() as i64;

    db.with_transaction(|conn| {
        crate::commands::history::capturar_inicio_dia(conn)?;
        for (i, row) in rows.iter().enumerate() {
            let fila = i + 1;
            let nombre_header = col_map.get("nombre").unwrap();
            let precio_header = col_map.get("precio_unitario").unwrap();
            let nombre_raw = row.get(*nombre_header).map(|s| s.trim()).unwrap_or("");
            let precio_raw = row.get(*precio_header).map(|s| s.trim()).unwrap_or("");

            if nombre_raw.is_empty() {
                errors.push(format!("Fila {}: nombre vacío", fila));
                continue;
            }

            let precio: f64 = match precio_raw.trim().replace(',', ".").parse() {
                Ok(v) if v > 0.0 => r2(v),
                _ => { errors.push(format!("Fila {}: precio_unitario inválido '{}'", fila, precio_raw)); continue; }
            };

            let nombre = capitalize_first(nombre_raw);

            if let Err(e) = check_nombre_duplicado(conn, &nombre, None) {
                errors.push(format!("Fila {}: {} - '{}'", fila, e, nombre_raw));
                continue;
            }

            let categoria = col_map.get("categoria")
                .and_then(|k| row.get(*k))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_default();

            let unidad_medida = col_map.get("unidad_medida")
                .and_then(|k| row.get(*k))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Unidades".to_string());

            let cantidad_raw = col_map.get("cantidad")
                .and_then(|k| row.get(*k))
                .map(|s| s.trim())
                .unwrap_or("");
            let cantidad: f64 = match cantidad_raw.replace(',', ".").parse::<f64>() {
                Ok(v) if v >= 0.0 => r2(v),
                _ => {
                    errors.push(format!("Fila {}: cantidad inválida '{}'", fila, cantidad_raw));
                    continue;
                }
            };

            let stock_minimo_raw = col_map.get("stock_minimo")
                .and_then(|k| row.get(*k))
                .map(|s| s.trim())
                .unwrap_or("");
            let stock_minimo: f64 = if stock_minimo_raw.is_empty() {
                0.0
            } else {
                match stock_minimo_raw.replace(',', ".").parse::<f64>() {
                    Ok(v) if v >= 0.0 => r2(v),
                    _ => {
                        errors.push(format!("Fila {}: stock_minimo inválido '{}'", fila, stock_minimo_raw));
                        continue;
                    }
                }
            };

            // Validar precio_venta ANTES de insertar el producto para no dejar
            // productos huérfanos de filas que luego fallan.
            let mut precio_venta: Option<f64> = None;
            if destino == "tienda" {
                let precio_venta_header = col_map.get("precio_venta").unwrap();
                let pv_raw = row.get(*precio_venta_header).map(|s| s.trim()).unwrap_or("");
                match pv_raw.trim().replace(',', ".").parse() {
                    Ok(v) if v > 0.0 => precio_venta = Some(r2(v)),
                    _ => { errors.push(format!("Fila {}: precio_venta inválido '{}'", fila, pv_raw)); continue; }
                }
            }

            let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

            // Savepoint por fila: si falla la inserción en tienda o el
            // movimiento, se revierte también el producto de esa fila.
            conn.execute_batch("SAVEPOINT import_fila").map_err(|e| e.to_string())?;

            // En destino "tienda" el stock vive en store_inventory. Ponerlo
            // también en products.cantidad_general duplicaba el inventario.
            let cantidad_general = if destino == "tienda" { 0.0 } else { cantidad };
            let result = conn.execute(
                "INSERT INTO products (nombre, descripcion, categoria, precio_unitario, cantidad_general, unidad_medida, stock_minimo, activo, created_at, updated_at)
                 VALUES (?1, '', ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)",
                rusqlite::params![nombre, categoria, precio, cantidad_general, unidad_medida, stock_minimo, now, now],
            );

            if let Err(e) = result {
                let _ = conn.execute_batch("ROLLBACK TO import_fila; RELEASE import_fila");
                errors.push(format!("Fila {}: error al insertar '{}': {}", fila, nombre_raw, e));
                continue;
            }

            let product_id = conn.last_insert_rowid();

            let mut row_error: Option<String> = None;
            if destino == "tienda" {
                if let Some(pv) = precio_venta {
                    if cantidad > 0.0 {
                        if let Err(e) = conn.execute(
                            "INSERT INTO store_inventory (product_id, cantidad, stock_minimo, precio_venta, unidad_medida, updated_at, origen_almacen)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '')",
                            rusqlite::params![product_id, cantidad, stock_minimo, pv, unidad_medida, now],
                        ) {
                            row_error = Some(format!("Fila {}: error al insertar en tienda '{}': {}", fila, nombre_raw, e));
                        }
                    }
                }
            }

            if row_error.is_none() {
                if let Err(e) = conn.execute(
                    "INSERT INTO movements (tipo, descripcion, product_id, cantidad, unidad_medida, created_at)
                     VALUES ('create', ?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![format!("Importado: '{}' desde archivo", nombre), product_id, cantidad, unidad_medida, now],
                ) {
                    row_error = Some(format!("Fila {}: error al registrar movimiento: {}", fila, e));
                }
            }

            match row_error {
                Some(err) => {
                    let _ = conn.execute_batch("ROLLBACK TO import_fila; RELEASE import_fila");
                    errors.push(err);
                }
                None => {
                    conn.execute_batch("RELEASE import_fila").map_err(|e| e.to_string())?;
                    imported += 1;
                }
            }
        }

        // Si TODAS las filas fallaron, la importación no tiene sentido:
        // rollback completo para no dejar datos parciales.
        if imported == 0 {
            return Err(format!(
                "La importación falló en todas las {} filas. No se importó nada. Primer error: {}",
                total_filas,
                errors.first().cloned().unwrap_or_default()
            ));
        }

        Ok(ImportResult { imported, errors })
    })
}

fn read_csv(ruta: &str) -> Result<Vec<HashMap<String, String>>, String> {
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_path(ruta)
        .map_err(|e| format!("Error al leer CSV: {}", e))?;

    let headers: Vec<String> = reader.headers()
        .map_err(|e| format!("Error al leer encabezados CSV: {}", e))?
        .iter()
        .map(|h| h.to_string())
        .collect();

    if headers.is_empty() {
        return Err("El archivo CSV no tiene encabezados".to_string());
    }

    let mut rows = vec![];
    for result in reader.records() {
        let record = result.map_err(|e| format!("Error al leer fila CSV: {}", e))?;
        let mut map = HashMap::new();
        for (i, field) in record.iter().enumerate() {
            if i < headers.len() {
                map.insert(headers[i].clone(), field.to_string());
            }
        }
        if !map.is_empty() {
            rows.push(map);
        }
    }
    Ok(rows)
}

fn read_excel(ruta: &str) -> Result<Vec<HashMap<String, String>>, String> {
    use calamine::{open_workbook, Reader, Xlsx};

    let mut workbook: Xlsx<_> = open_workbook(ruta)
        .map_err(|e| format!("Error al abrir Excel: {}", e))?;

    let sheet_name = workbook.sheet_names().first()
        .ok_or("El archivo Excel no tiene hojas".to_string())?
        .clone();

    let range = workbook.worksheet_range(&sheet_name)
        .map_err(|e| format!("Error al leer hoja '{}': {}", sheet_name, e))?;

    let mut iter = range.rows();
    let header_row = iter.next().ok_or("El archivo Excel está vacío".to_string())?;

    let headers: Vec<String> = header_row.iter()
        .map(|cell| match cell {
            calamine::Data::String(s) => s.to_string(),
            other => other.to_string(),
        })
        .collect();

    if headers.is_empty() {
        return Err("El archivo Excel no tiene encabezados".to_string());
    }

    let mut rows = vec![];
    for row in iter {
        let mut map = HashMap::new();
        for (i, cell) in row.iter().enumerate() {
            if i < headers.len() {
                let val = match cell {
                    calamine::Data::String(s) => s.to_string(),
                    calamine::Data::Float(f) => f.to_string(),
                    calamine::Data::Int(i) => i.to_string(),
                    calamine::Data::DateTime(_) => cell.to_string(),
                    calamine::Data::Bool(b) => b.to_string(),
                    calamine::Data::Error(e) => format!("ERROR:{}", e),
                    _ => String::new(),
                };
                map.insert(headers[i].clone(), val);
            }
        }
        if !map.is_empty() {
            rows.push(map);
        }
    }
    Ok(rows)
}

fn read_ods(ruta: &str) -> Result<Vec<HashMap<String, String>>, String> {
    use calamine::{open_workbook, Reader, Ods};

    let mut workbook: Ods<_> = open_workbook(ruta)
        .map_err(|e| format!("Error al abrir ODS: {}", e))?;

    let sheet_name = workbook.sheet_names().first()
        .ok_or("El archivo ODS no tiene hojas".to_string())?
        .clone();

    let range = workbook.worksheet_range(&sheet_name)
        .map_err(|e| format!("Error al leer hoja '{}': {}", sheet_name, e))?;

    let mut iter = range.rows();
    let header_row = iter.next().ok_or("El archivo ODS está vacío".to_string())?;

    let headers: Vec<String> = header_row.iter()
        .map(|cell| match cell {
            calamine::Data::String(s) => s.to_string(),
            other => other.to_string(),
        })
        .collect();

    if headers.is_empty() {
        return Err("El archivo ODS no tiene encabezados".to_string());
    }

    let mut rows = vec![];
    for row in iter {
        let mut map = HashMap::new();
        for (i, cell) in row.iter().enumerate() {
            if i < headers.len() {
                let val = match cell {
                    calamine::Data::String(s) => s.to_string(),
                    calamine::Data::Float(f) => f.to_string(),
                    calamine::Data::Int(i) => i.to_string(),
                    calamine::Data::DateTime(_) => cell.to_string(),
                    calamine::Data::Bool(b) => b.to_string(),
                    calamine::Data::Error(e) => format!("ERROR:{}", e),
                    _ => String::new(),
                };
                map.insert(headers[i].clone(), val);
            }
        }
        if !map.is_empty() {
            rows.push(map);
        }
    }
    Ok(rows)
}
