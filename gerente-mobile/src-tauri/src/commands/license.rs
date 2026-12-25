use std::fs;
use std::path::{Path, PathBuf};

use crate::applog;
use crate::archivos;
use crate::database::Database;
use crate::fingerprint::{get_fingerprint, get_fingerprint_candidatas};
use crate::license::{
    LicenseData, LicenseError, default_demo_path, default_licencia_path, demo_disponible,
    dias_restantes, error_to_string, generar_demo, validar_licencia_bytes,
};
use crate::plan::EstadoCajas;
use tauri::AppHandle;
use tauri::Manager;
use tauri::State;

#[derive(serde::Serialize)]
pub struct LicenseState {
    pub activa: bool,
    pub cliente: Option<String>,
    pub emitida: Option<String>,
    pub expira: Option<String>,
    pub dias_restantes: Option<i64>,
    pub es_demo: bool,
    /// Plan Pro activado por la licencia firmada (feature "pro").
    pub es_pro: bool,
    pub demo_disponible: bool,
    pub error: Option<String>,
}

fn estado_ok(data: &LicenseData, app_dir: &Path) -> LicenseState {
    LicenseState {
        activa: true,
        cliente: Some(data.cliente.clone()),
        emitida: Some(data.emitida.clone()),
        expira: Some(data.expira.clone()),
        dias_restantes: dias_restantes(&data.expira),
        es_demo: data.fingerprint_method.as_deref() == Some("demo"),
        es_pro: data.es_pro(),
        demo_disponible: demo_disponible(app_dir),
        error: None,
    }
}

fn estado_error(app_dir: &Path, error: String) -> LicenseState {
    LicenseState {
        activa: false,
        cliente: None,
        emitida: None,
        expira: None,
        dias_restantes: None,
        es_demo: false,
        es_pro: false,
        demo_disponible: demo_disponible(app_dir),
        error: Some(error),
    }
}

fn dir_datos(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir()
        .map_err(|e| format!("No se pudo obtener el directorio de datos: {}", e))
}

#[tauri::command]
pub fn obtener_fingerprint(app: AppHandle) -> Result<String, String> {
    match get_fingerprint() {
        Ok(fp) => Ok(fp),
        Err(e) => {
            let app_dir = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
            applog::registrar_error(
                &app_dir,
                "LICENCIA",
                &format!("obtener_fingerprint falló: {}", e),
            );
            Err(e)
        }
    }
}

#[tauri::command]
pub fn obtener_estado_licencia(app: AppHandle, db: State<Database>) -> LicenseState {
    let app_dir = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
    match db.licencia.validar() {
        Ok(data) => {
            // Mantiene los bloqueos de plan y el cupo de cajas sincronizados
            // con la licencia vigente (p. ej. al bajar de Pro a Básico o
            // renovar con menos cajas extra).
            let es_pro = data.es_pro();
            let cajas_extra = data.cajas_extra;
            if let Err(e) = db
                .with_transaction(|conn| crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra))
            {
                applog::registrar_error(
                    &app_dir,
                    "LICENCIA",
                    &format!("no se pudieron sincronizar los bloqueos del plan: {}", e),
                );
            }
            estado_ok(&data, &app_dir)
        }
        Err(e) => estado_error(&app_dir, e),
    }
}

#[tauri::command]
pub fn activar_licencia(app: AppHandle, db: State<Database>, ruta: String) -> Result<LicenseState, String> {
    let app_dir_log = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
    // Todo intento de activación rechazado queda grabado con contexto
    // (huellas candidatas actuales frente a la del archivo), para poder
    // diagnosticar después por qué una licencia válida "no entraba".
    let registrar_rechazo = |origen: &str, detalle: String| {
        let candidatas = get_fingerprint_candidatas()
            .map(|c| c.join(", "))
            .unwrap_or_else(|e| format!("(error: {})", e));
        applog::registrar_error(
            &app_dir_log,
            "LICENCIA",
            &format!(
                "activar_licencia {}: {} | archivo={} | huella_licencia_candidatas={} hoy={}",
                origen,
                detalle,
                ruta,
                candidatas,
                chrono::Local::now().date_naive()
            ),
        );
    };

    // En Android el diálogo devuelve un URI content://; en escritorio una
    // ruta normal. `archivos::leer_bytes` soporta ambos.
    let contenido = match archivos::leer_bytes(&app, &ruta) {
        Ok(bytes) => bytes,
        Err(e) => {
            registrar_rechazo("leer_archivo", e);
            return Ok(estado_error(
                &app_dir_log,
                error_to_string(LicenseError::ArchivoNoEncontrado),
            ));
        }
    };

    match validar_licencia_bytes(&contenido) {
        Ok(data) => {
            // La vigencia se decide con la fecha efectiva del anti-rollback
            // (max(hoy, max_anterior)): un archivo expirado, incluso por
            // retroceso, no se instala.
            if let Err(mensaje) = db.licencia.validar_vigencia_efectiva(&data) {
                registrar_rechazo("vigencia", mensaje.clone());
                return Ok(estado_error(&app_dir_log, mensaje));
            }
            let destino = get_licencia_path(&app).map_err(|e| {
                registrar_rechazo("ruta_destino", e.clone());
                format!("No se pudo determinar la ruta de licencia: {}", e)
            })?;
            if let Some(parent) = destino.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    registrar_rechazo("crear_directorio", e.to_string());
                    format!("No se pudo crear directorio: {}", e)
                })?;
            }

            // Si el usuario elige la licencia que ya está instalada, copiarla
            // sobre sí misma podría truncarla. En ese caso se omite la copia.
            let misma_ruta = match (fs::canonicalize(&ruta), fs::canonicalize(&destino)) {
                (Ok(origen), Ok(destino)) => origen == destino,
                _ => false,
            };
            if !misma_ruta {
                // Se escribe el contenido ya leído en un temporal para no destruir
                // la licencia vigente si la copia falla a mitad de camino.
                let temporal = destino.with_extension("lic.tmp");
                fs::write(&temporal, &contenido).map_err(|e| {
                    registrar_rechazo("escribir_temporal", e.to_string());
                    format!("No se pudo escribir la licencia: {}", e)
                })?;
                if fs::rename(&temporal, &destino).is_err() {
                    // Windows no reemplaza un archivo existente con rename.
                    let _ = fs::remove_file(&destino);
                    fs::rename(&temporal, &destino).map_err(|e| {
                        let _ = fs::remove_file(&temporal);
                        registrar_rechazo("instalar_destino", e.to_string());
                        format!("No se pudo instalar la licencia: {}", e)
                    })?;
                }
            }

            // La licencia real reemplaza a la demo (si existía).
            // La marca de demo usada se conserva: la prueba sigue siendo una sola vez.
            let _ = fs::remove_file(default_demo_path(destino.parent().unwrap_or(Path::new("."))));

            // La licencia recién activada es el ancla de confianza: se
            // reinicia el anti-rollback (y la caché) para que una fecha
            // máxima antigua no vuelva a bloquear a los pocos minutos.
            db.licencia.reiniciar_reloj();
            if let Err(e) = db.with_transaction(|conn| {
                crate::plan::sincronizar_bloqueos(conn, data.es_pro(), data.cajas_extra)
            }) {
                applog::registrar_error(
                    &app_dir_log,
                    "LICENCIA",
                    &format!("no se pudieron sincronizar los bloqueos del plan: {}", e),
                );
            }
            applog::registrar_info(
                &app_dir_log,
                "LICENCIA",
                &format!(
                    "licencia activada: cliente={} emitida={} expira={} archivo={}",
                    data.cliente, data.emitida, data.expira, ruta
                ),
            );

            let estado = estado_ok(&data, destino.parent().unwrap_or(Path::new(".")));
            Ok(estado)
        }
        Err(e) => {
            let app_dir = dir_datos(&app).unwrap_or_else(|_| PathBuf::from("."));
            registrar_rechazo("validacion", format!("{} ({:?})", error_to_string(e.clone()), e));
            Ok(estado_error(&app_dir, error_to_string(e)))
        }
    }
}

/// Genera la licencia demo de 7 días atada a este equipo (una sola vez).
/// No requiere archivo externo: es para pruebas sin pedirte una licencia.
#[tauri::command]
pub fn generar_licencia_demo(app: AppHandle, db: State<Database>) -> Result<LicenseState, String> {
    let app_dir = dir_datos(&app)?;
    match generar_demo(&app_dir) {
        Ok(data) => {
            // La demo recién generada también reinicia el anti-rollback:
            // si no, la fecha máxima de un reloj antes adelantado la
            // bloquearía en la siguiente comprobación.
            db.licencia.reiniciar_reloj();
            if let Err(e) = db.with_transaction(|conn| {
                crate::plan::sincronizar_bloqueos(conn, data.es_pro(), data.cajas_extra)
            }) {
                applog::registrar_error(
                    &app_dir,
                    "LICENCIA",
                    &format!("no se pudieron sincronizar los bloqueos del plan: {}", e),
                );
            }
            applog::registrar_info(
                &app_dir,
                "LICENCIA",
                &format!("demo generada: expira={}", data.expira),
            );
            Ok(estado_ok(&data, &app_dir))
        }
        Err(e) => {
            applog::registrar_error(
                &app_dir,
                "LICENCIA",
                &format!("generar demo rechazada: {} ({:?})", error_to_string(e.clone()), e),
            );
            Ok(estado_error(&app_dir, error_to_string(e)))
        }
    }
}

/// Estado del cupo de cajas de la licencia. Valida primero la licencia (si
/// está vencida o es inválida devuelve error sin tocar bloqueos) y, dentro de
/// una transacción, sincroniza bloqueos y calcula el estado para la UI.
#[tauri::command]
pub fn estado_cajas(db: State<Database>) -> Result<EstadoCajas, String> {
    let data = db.licencia.validar()?;
    let es_pro = data.es_pro();
    let cajas_extra = data.cajas_extra;
    db.with_transaction(|conn| {
        crate::plan::sincronizar_bloqueos(conn, es_pro, cajas_extra)?;
        crate::plan::estado_cajas(conn, cajas_extra)
    })
}

fn get_licencia_path(app: &AppHandle) -> Result<PathBuf, String> {
    let app_dir = dir_datos(app)?;
    Ok(default_licencia_path(&app_dir))
}
