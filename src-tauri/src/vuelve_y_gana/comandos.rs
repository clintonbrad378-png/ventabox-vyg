//! Comandos Tauri del módulo «Vuelve y gana».
//!
//! Los comandos que pueden persistir cambios (incluidos los de lectura que
//! normalizan vencimientos) validan la licencia (`db.licencia.validar()?`)
//! antes de abrir la transacción y ejecutan las escrituras dentro de
//! `Database::with_transaction`; la sesión de Vuelve y gana se lee del estado
//! Tauri `SesionDuenoVyg` ANTES de abrir la transacción y se pasa como
//! `Option<&DuenoSesion>` a las funciones de datos. Los comandos que no usa
//! Ventas validan la sesión contra la base con `requerir_miniseccion` (usuario
//! activo, permiso de página `vuelve-y-gana` o gerente, y minisección
//! requerida); nunca confían en un nombre de usuario enviado por el frontend.
//! Los comandos públicos que usa Ventas siguen sin exigir sesión ni
//! minisección.

use rusqlite::Connection;
use tauri::State;

use crate::database::Database;

use super::canjes::{self, Premio, ResultadoCanje};
use super::clientes::{self, ClienteVyg};
use super::config::{self, ConfigModulo};
use super::operaciones_dueno::{self, AvisoRevision, ResultadoCorreccion};
use super::panel::{self, ClientePorVencer, PanelVyg};
use super::permisos::{self, requerir_acceso_vuelve_y_gana, requerir_miniseccion};
use super::puntos;
use super::sesion::{autenticar_dueno, DuenoSesion, SesionDuenoVyg};

fn ahora() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn verificar_producto_existente(conn: &Connection, producto_id: i64) -> Result<(), String> {
    let existe: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM products WHERE id = ?1",
            rusqlite::params![producto_id],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())?;
    if existe == 0 {
        return Err(format!("El producto #{} no existe", producto_id));
    }
    Ok(())
}

/// Inicia la sesión de Vuelve y gana validando en Rust que el usuario existe,
/// está activo y es gerente o tiene permiso de página `vuelve-y-gana`, y la
/// guarda en el estado Tauri. No pide PIN ni valida licencia (es el acceso a
/// la sección).
#[tauri::command]
pub fn vyg_iniciar_sesion_dueno(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    usuario_id: i64,
) -> Result<DuenoSesion, String> {
    let dueno = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        autenticar_dueno(&conn, usuario_id)?
    };
    sesion.guardar(dueno.clone())?;
    Ok(dueno)
}

/// Cierra la sesión de Vuelve y gana.
#[tauri::command]
pub fn vyg_cerrar_sesion_dueno(sesion: State<SesionDuenoVyg>) -> Result<(), String> {
    sesion.cerrar()
}

/// Revalida contra la base la sesión guardada en `SesionDuenoVyg`; si ya no
/// es válida (usuario desactivado, eliminado o sin permiso de página
/// `vuelve-y-gana`) limpia la sesión y devuelve `None`. Extraído del comando
/// para poder probarlo sin construir un `AppHandle` de Tauri.
fn estado_sesion_dueno(
    db: &Database,
    sesion: &SesionDuenoVyg,
) -> Result<Option<DuenoSesion>, String> {
    let Some(actual) = sesion.leer()? else {
        return Ok(None);
    };
    let revalidada = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        requerir_acceso_vuelve_y_gana(&conn, Some(&actual))
    };
    match revalidada {
        Ok(dueno) => Ok(Some(dueno)),
        Err(_) => {
            sesion.cerrar()?;
            Ok(None)
        }
    }
}

/// Devuelve la sesión activa revalidada contra la base; si ya no es válida
/// (usuario desactivado o sin permiso de página) limpia la sesión y devuelve
/// `None`.
#[tauri::command]
pub fn vyg_estado_sesion_dueno(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
) -> Result<Option<DuenoSesion>, String> {
    estado_sesion_dueno(&db, &sesion)
}

/// Devuelve las minisecciones efectivas de un usuario para Ajustes → Usuarios.
/// No requiere sesión de Vuelve y gana ni valida licencia (es lectura).
fn obtener_minisecciones_usuario(db: &Database, usuario_id: i64) -> Result<Vec<String>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    permisos::obtener_minisecciones_efectivas(&conn, usuario_id)
}

#[tauri::command]
pub fn vyg_obtener_minisecciones_usuario(
    db: State<Database>,
    usuario_id: i64,
) -> Result<Vec<String>, String> {
    obtener_minisecciones_usuario(&db, usuario_id)
}

/// Guarda las minisecciones de un usuario desde Ajustes → Usuarios. Valida
/// licencia y usa una transacción; no requiere sesión de Vuelve y gana.
fn guardar_minisecciones_usuario(
    db: &Database,
    usuario_id: i64,
    minisecciones: &[String],
) -> Result<Vec<String>, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| permisos::guardar_minisecciones(conn, usuario_id, minisecciones))
}

#[tauri::command]
pub fn vyg_guardar_minisecciones_usuario(
    db: State<Database>,
    usuario_id: i64,
    minisecciones: Vec<String>,
) -> Result<Vec<String>, String> {
    guardar_minisecciones_usuario(&db, usuario_id, &minisecciones)
}

#[tauri::command]
pub fn vyg_obtener_config_modulo(db: State<Database>) -> Result<ConfigModulo, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    config::obtener_config_modulo(&conn)
}

#[tauri::command]
pub fn vyg_configurar_modulo(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    activo: Option<bool>,
    nombre: Option<String>,
    porcentaje_perdida: Option<f64>,
) -> Result<ConfigModulo, String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        config::configurar_modulo(
            conn,
            dueno.as_ref(),
            activo,
            nombre.as_deref(),
            porcentaje_perdida,
            &fecha,
        )
    })
}

/// Busca un cliente por teléfono y normaliza su vencimiento en una
/// transacción, para no devolver saldos vencidos como vigentes. Si el cliente
/// no existe devuelve `None` sin escribir. Valida la licencia antes de abrir
/// la transacción porque la normalización puede persistir cambios.
fn buscar_cliente_actualizado(
    db: &Database,
    telefono: &str,
    fecha: &str,
) -> Result<Option<ClienteVyg>, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let Some(cliente) = clientes::buscar_cliente_por_telefono(conn, telefono)? else {
            return Ok(None);
        };
        puntos::procesar_vencimiento_cliente(conn, cliente.id, "sistema", fecha)?;
        clientes::obtener_cliente(conn, cliente.id)
    })
}

#[tauri::command]
pub fn vyg_buscar_cliente(db: State<Database>, telefono: String) -> Result<Option<ClienteVyg>, String> {
    let fecha = ahora();
    buscar_cliente_actualizado(&db, &telefono, &fecha)
}

#[tauri::command]
pub fn vyg_registrar_cliente(
    db: State<Database>,
    telefono: String,
    nombre: String,
) -> Result<ClienteVyg, String> {
    db.licencia.validar()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        let id = clientes::crear_cliente(conn, &telefono, &nombre, &fecha)?;
        clientes::obtener_cliente(conn, id)?
            .ok_or_else(|| "No se pudo leer el cliente recién creado".to_string())
    })
}

/// Lista clientes exigiendo sesión de Vuelve y gana con minisección
/// `clientes`, normalizando sus vencimientos antes de leer. Valida la licencia
/// antes de abrir la transacción porque el barrido puede escribir.
fn listar_clientes_actualizados(
    db: &Database,
    sesion: Option<&DuenoSesion>,
    fecha: &str,
) -> Result<Vec<ClienteVyg>, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let _usuario = requerir_miniseccion(conn, sesion, "clientes")?;
        puntos::procesar_vencimientos(conn, "sistema", fecha)?;
        clientes::listar_clientes(conn)
    })
}

#[tauri::command]
pub fn vyg_listar_clientes(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
) -> Result<Vec<ClienteVyg>, String> {
    let sesion_actual = sesion.leer()?;
    let fecha = ahora();
    listar_clientes_actualizados(&db, sesion_actual.as_ref(), &fecha)
}

#[tauri::command]
pub fn vyg_listar_premios(db: State<Database>) -> Result<Vec<Premio>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    canjes::listar_premios(&conn)
}

#[tauri::command]
pub fn vyg_activar_premio(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    premio_id: i64,
    activo: bool,
) -> Result<Premio, String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    db.with_transaction(|conn| canjes::activar_premio(conn, dueno.as_ref(), premio_id, activo))
}

/// Ejecuta el canje en dos transacciones: primero normaliza el vencimiento del
/// cliente (para que quede persistido aunque el canje sea rechazado, ya que
/// `with_transaction` revierte todo al devolver error) y luego intenta el
/// canje. Si se eliminaron puntos vencidos y el canje falla por saldo
/// insuficiente, se conserva el error `Los puntos del cliente están vencidos`.
fn ejecutar_canje(
    db: &Database,
    cliente_id: i64,
    premio_id: i64,
    solicitud_id: &str,
    usuario: &str,
    fecha: &str,
    merma: Option<&canjes::MermaCanje>,
) -> Result<ResultadoCanje, String> {
    let usuario_vencimiento = usuario.trim();
    let usuario_vencimiento = if usuario_vencimiento.is_empty() {
        "sistema"
    } else {
        usuario_vencimiento
    };
    let fecha_normalizada = puntos::normalizar_fecha(fecha)?;
    let puntos_vencidos = db.with_transaction(|conn| {
        // No se escribe nada si la llamada es inválida de entrada.
        if !config::modulo_activo(conn)? {
            return Err("El módulo «Vuelve y gana» está desactivado".to_string());
        }
        let solicitud = solicitud_id.trim();
        if solicitud.is_empty() {
            return Err("La solicitud de canje es obligatoria".to_string());
        }
        let previas: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vyg_canje_solicitudes WHERE solicitud_id = ?1",
                rusqlite::params![solicitud],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if previas > 0 {
            return Err("Esta solicitud de canje ya fue procesada".to_string());
        }
        if clientes::obtener_cliente(conn, cliente_id)?.is_none() {
            return Err("Cliente no encontrado".to_string());
        }
        puntos::procesar_vencimiento_cliente(
            conn,
            cliente_id,
            usuario_vencimiento,
            &fecha_normalizada,
        )
    })?;

    let resultado = db.with_transaction(|conn| {
        if let Some(m) = merma {
            canjes::canjear_premio_con_merma(
                conn,
                cliente_id,
                premio_id,
                solicitud_id,
                usuario,
                &fecha_normalizada,
                m,
            )
        } else {
            canjes::canjear_premio(
                conn,
                cliente_id,
                premio_id,
                solicitud_id,
                usuario,
                &fecha_normalizada,
            )
        }
    });
    match resultado {
        Err(error)
            if puntos_vencidos > 0 && error.starts_with("Se requieren al menos") =>
        {
            Err("Los puntos del cliente están vencidos".to_string())
        }
        otro => otro,
    }
}

/// Construye la merma opcional del canje. Los cuatro datos deben venir
/// completos o todos ausentes: la UI exige la merma completa, pero el
/// contrato Tauri conserva los parámetros opcionales según el plan aprobado.
/// Una combinación parcial se rechaza en lugar de ignorarse en silencio.
fn construir_merma(
    producto_id: Option<i64>,
    cantidad: Option<f64>,
    tipo_origen: Option<String>,
    justificacion: Option<String>,
) -> Result<Option<canjes::MermaCanje>, String> {
    match (producto_id, cantidad, tipo_origen, justificacion) {
        (None, None, None, None) => Ok(None),
        (Some(producto_id), Some(cantidad), Some(tipo_origen), Some(justificacion)) => {
            Ok(Some(canjes::MermaCanje {
                producto_id,
                cantidad,
                tipo_origen,
                justificacion,
            }))
        }
        _ => Err(
            "Datos de merma incompletos: envía producto, cantidad, origen y justificación, o ninguno"
                .to_string(),
        ),
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn vyg_canjear(
    db: State<Database>,
    cliente_id: i64,
    premio_id: i64,
    solicitud_id: String,
    usuario: String,
    merma_producto_id: Option<i64>,
    merma_cantidad: Option<f64>,
    merma_tipo_origen: Option<String>,
    merma_justificacion: Option<String>,
) -> Result<ResultadoCanje, String> {
    db.licencia.validar()?;
    let fecha = ahora();
    let merma = construir_merma(
        merma_producto_id,
        merma_cantidad,
        merma_tipo_origen,
        merma_justificacion,
    )?;
    ejecutar_canje(&db, cliente_id, premio_id, &solicitud_id, &usuario, &fecha, merma.as_ref())
}

#[tauri::command]
pub fn vyg_buscar_clientes_por_nombre(
    db: State<Database>,
    texto: String,
) -> Result<Vec<clientes::ClienteVyg>, String> {
    db.licencia.validar()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        puntos::procesar_vencimientos(conn, "sistema", &fecha)?;
        clientes::buscar_clientes_por_nombre(conn, &texto)
    })
}

/// Edita un cliente VYG. Reservado a la minisección `panel` (solo lo usa
/// Vuelve y gana; Ventas no edita clientes VYG).
fn editar_cliente_autorizado(
    db: &Database,
    sesion: Option<&DuenoSesion>,
    id: i64,
    telefono: &str,
    nombre: &str,
    fecha: &str,
) -> Result<clientes::ClienteVyg, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let _usuario = requerir_miniseccion(conn, sesion, "panel")?;
        clientes::editar_cliente(conn, id, telefono, nombre, fecha)?;
        clientes::obtener_cliente(conn, id)?
            .ok_or_else(|| "Cliente no encontrado".to_string())
    })
}

#[tauri::command]
pub fn vyg_editar_cliente(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    id: i64,
    telefono: String,
    nombre: String,
) -> Result<clientes::ClienteVyg, String> {
    let sesion_actual = sesion.leer()?;
    let fecha = ahora();
    editar_cliente_autorizado(
        &db,
        sesion_actual.as_ref(),
        id,
        &telefono,
        &nombre,
        &fecha,
    )
}

#[tauri::command]
pub fn vyg_corregir_puntos(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    cliente_id: i64,
    puntos: i64,
    motivo: String,
) -> Result<ResultadoCorreccion, String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        operaciones_dueno::corregir_puntos(
            conn,
            dueno.as_ref(),
            cliente_id,
            puntos,
            &motivo,
            &fecha,
        )
    })
}

#[tauri::command]
pub fn vyg_listar_avisos_pendientes(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
) -> Result<Vec<AvisoRevision>, String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    let _dueno = requerir_miniseccion(&conn, dueno.as_ref(), "panel")?;
    operaciones_dueno::listar_avisos_pendientes(&conn)
}

#[tauri::command]
pub fn vyg_resolver_aviso(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    aviso_id: i64,
    resolucion: String,
) -> Result<AvisoRevision, String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        operaciones_dueno::resolver_aviso(conn, dueno.as_ref(), aviso_id, &resolucion, &fecha)
    })
}

#[tauri::command]
pub fn vyg_marcar_producto_sin_puntos(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    producto_id: i64,
) -> Result<(), String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    let fecha = ahora();
    db.with_transaction(|conn| {
        let dueno = requerir_miniseccion(conn, dueno.as_ref(), "panel")?;
        verificar_producto_existente(conn, producto_id)?;
        puntos::marcar_producto_sin_puntos(conn, producto_id, &dueno.nombre, &fecha)
    })
}

#[tauri::command]
pub fn vyg_quitar_producto_sin_puntos(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
    producto_id: i64,
) -> Result<(), String> {
    db.licencia.validar()?;
    let dueno = sesion.leer()?;
    db.with_transaction(|conn| {
        let _dueno = requerir_miniseccion(conn, dueno.as_ref(), "panel")?;
        verificar_producto_existente(conn, producto_id)?;
        puntos::quitar_producto_sin_puntos(conn, producto_id)
    })
}

#[tauri::command]
pub fn vyg_listar_productos_sin_puntos(db: State<Database>) -> Result<Vec<i64>, String> {
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    puntos::listar_productos_sin_puntos(&conn)
}

/// Lista clientes por vencer exigiendo sesión de Vuelve y gana con
/// minisección `por_vencer`, normalizando antes los vencimientos. Valida la
/// licencia antes de abrir la transacción porque el barrido puede escribir.
fn listar_clientes_por_vencer_actualizados(
    db: &Database,
    sesion: Option<&DuenoSesion>,
    fecha: &str,
) -> Result<Vec<ClientePorVencer>, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let _usuario = requerir_miniseccion(conn, sesion, "por_vencer")?;
        puntos::procesar_vencimientos(conn, "sistema", fecha)?;
        panel::clientes_por_vencer(conn, fecha)
    })
}

#[tauri::command]
pub fn vyg_listar_clientes_por_vencer(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
) -> Result<Vec<ClientePorVencer>, String> {
    let sesion_actual = sesion.leer()?;
    let fecha = ahora();
    listar_clientes_por_vencer_actualizados(&db, sesion_actual.as_ref(), &fecha)
}

/// Carga el panel del dueño: valida la licencia antes de abrir la transacción,
/// revalida la sesión y la minisección `panel`, procesa los vencimientos en la
/// misma transacción (dejando la base normalizada) y construye el panel.
fn cargar_panel_dueno(
    db: &Database,
    sesion: Option<&DuenoSesion>,
    fecha: &str,
) -> Result<PanelVyg, String> {
    db.licencia.validar()?;
    db.with_transaction(|conn| {
        let _dueno = requerir_miniseccion(conn, sesion, "panel")?;
        puntos::procesar_vencimientos(conn, "sistema", fecha)?;
        panel::construir_panel(conn, fecha)
    })
}

#[tauri::command]
pub fn vyg_obtener_panel(
    db: State<Database>,
    sesion: State<SesionDuenoVyg>,
) -> Result<PanelVyg, String> {
    let dueno = sesion.leer()?;
    let fecha = ahora();
    cargar_panel_dueno(&db, dueno.as_ref(), &fecha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::generar_demo;
    use crate::vuelve_y_gana::clientes::obtener_cliente;
    use crate::vuelve_y_gana::config::{set_fecha_activacion, set_modulo_activo};
    use crate::vuelve_y_gana::permisos::guardar_minisecciones;
    use crate::vuelve_y_gana::puntos::{sumar_puntos, TIPO_VENCIMIENTO};
    use crate::vuelve_y_gana::sesion::pruebas::{
        crear_gerente_con_sesion, db_temporal, insertar_usuario, limpiar, otorgar_seccion,
    };

    const FECHA_NORMALIZACION: &str = "2026-01-17 00:00:00";
    const VENCEN_VENCIDO: &str = "2026-01-16 23:59:59";
    const ERROR_SIN_LICENCIA: &str = "No se encontró archivo de licencia";
    const ERROR_LICENCIA_INVALIDA: &str = "El archivo de licencia tiene un formato inválido";

    fn crear_cliente_vencido(conn: &Connection, telefono: &str, venta: i64) -> i64 {
        let id = clientes::crear_cliente(
            conn,
            telefono,
            "Vencido",
            "2026-01-01 09:00:00",
        )
        .unwrap();
        sumar_puntos(
            conn,
            id,
            Some(venta),
            100,
            &format!("Compra #{}", venta),
            "cajero",
            "2026-01-01 10:00:00",
        )
        .unwrap();
        id
    }

    fn estado_cliente(conn: &Connection, id: i64) -> (i64, Option<String>, String) {
        conn.query_row(
            "SELECT saldo_puntos, vencen_en, updated_at FROM vyg_clientes WHERE id = ?1",
            rusqlite::params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap()
    }

    fn contar_movimientos(conn: &Connection, tipo: &str) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_movimientos WHERE tipo = ?1",
            rusqlite::params![tipo],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn contar_solicitudes_canje(conn: &Connection) -> i64 {
        conn.query_row(
            "SELECT COUNT(*) FROM vyg_canje_solicitudes",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn panel_con_cliente_vencido_normaliza_y_excluye() {
        let (db, dir) = db_temporal("comandos_panel_vencido");
        generar_demo(&dir).expect("demo de prueba");
        let (dueno, vencido, vigente) = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            set_fecha_activacion(&conn, "2026-01-01 00:00:00").unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueña Panel");

            let vencido = clientes::crear_cliente(
                &conn,
                "555-9001",
                "Vencido",
                "2026-01-01 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                vencido,
                Some(1),
                100,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();

            let vigente = clientes::crear_cliente(
                &conn,
                "555-9002",
                "Vigente",
                "2026-01-15 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                vigente,
                Some(2),
                30,
                "Compra #2",
                "cajero",
                "2026-01-16 10:00:00",
            )
            .unwrap();
            (dueno, vencido, vigente)
        };
        let fecha = "2026-01-17 00:00:00";

        // Sin sesión de dueño no se modifica nada: la revalidación va primero.
        assert!(cargar_panel_dueno(&db, None, fecha).is_err());
        {
            let conn = db.conn.lock().unwrap();
            assert_eq!(
                obtener_cliente(&conn, vencido)
                    .unwrap()
                    .unwrap()
                    .saldo_puntos,
                100
            );
        }

        let panel = cargar_panel_dueno(&db, Some(&dueno), fecha).unwrap();
        assert_eq!(panel.puntos_sin_canjear, 30);
        assert_eq!(panel.maximo_a_deber, 30.0);
        assert!(panel.clientes_por_vencer.is_empty());

        let conn = db.conn.lock().unwrap();
        let cli_vencido = obtener_cliente(&conn, vencido).unwrap().unwrap();
        assert_eq!(cli_vencido.saldo_puntos, 0);
        assert_eq!(cli_vencido.vencen_en, None);
        let cli_vigente = obtener_cliente(&conn, vigente).unwrap().unwrap();
        assert_eq!(cli_vigente.saldo_puntos, 30);
        assert_eq!(cli_vigente.vencen_en.as_deref(), Some("2026-01-31 23:59:59"));

        let (puntos, saldo_despues, usuario, created_at): (i64, i64, String, String) = conn
            .query_row(
                "SELECT puntos, saldo_despues, usuario, created_at
                 FROM vyg_movimientos
                 WHERE cliente_id = ?1 AND tipo = ?2",
                rusqlite::params![vencido, TIPO_VENCIMIENTO],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(puntos, -100);
        assert_eq!(saldo_despues, 0);
        assert_eq!(usuario, "sistema");
        assert_eq!(created_at, fecha);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn canje_de_cliente_vencido_persiste_vencimiento_aunque_falle() {
        let (db, dir) = db_temporal("comandos_canje_vencido");
        let (cliente_id, premio_id) = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            let cliente_id = clientes::crear_cliente(
                &conn,
                "555-9101",
                "Vencido",
                "2026-01-01 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                cliente_id,
                Some(1),
                100,
                "Compra #1",
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            let premio_id: i64 = conn
                .query_row(
                    "SELECT id FROM vyg_premios WHERE puntos = 100",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            (cliente_id, premio_id)
        };

        // El canje corre en transacción; al fallar no debe revertir el
        // vencimiento normalizado en la transacción previa.
        let error = ejecutar_canje(
            &db,
            cliente_id,
            premio_id,
            "sol-vencido",
            "cajero",
            "2026-01-17 00:00:00",
            None,
        )
        .unwrap_err();
        assert_eq!(error, "Los puntos del cliente están vencidos");

        let conn = db.conn.lock().unwrap();
        let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
        assert_eq!(cli.saldo_puntos, 0);
        assert_eq!(cli.vencen_en, None);

        let vencimientos: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vyg_movimientos
                 WHERE cliente_id = ?1 AND tipo = ?2",
                rusqlite::params![cliente_id, TIPO_VENCIMIENTO],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(vencimientos, 1);
        let (puntos, saldo_despues, usuario, created_at): (i64, i64, String, String) = conn
            .query_row(
                "SELECT puntos, saldo_despues, usuario, created_at
                 FROM vyg_movimientos
                 WHERE cliente_id = ?1 AND tipo = ?2",
                rusqlite::params![cliente_id, TIPO_VENCIMIENTO],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(puntos, -100);
        assert_eq!(saldo_despues, 0);
        assert_eq!(usuario, "cajero");
        assert_eq!(created_at, "2026-01-17 00:00:00");

        let canjes: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM vyg_movimientos
                 WHERE cliente_id = ?1 AND tipo = 'canje'",
                rusqlite::params![cliente_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(canjes, 0);
        let solicitudes: i64 = conn
            .query_row("SELECT COUNT(*) FROM vyg_canje_solicitudes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(solicitudes, 0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn estado_sesion_dueno_limpia_sesion_si_usuario_deja_de_ser_valido() {
        let (db, dir) = db_temporal("comandos_estado_sesion");
        let sesion = SesionDuenoVyg::default();
        assert_eq!(estado_sesion_dueno(&db, &sesion).unwrap(), None);

        let dueno = {
            let conn = db.conn.lock().unwrap();
            crear_gerente_con_sesion(&conn, "Dueña Sesion")
        };
        sesion.guardar(dueno.clone()).unwrap();
        assert_eq!(
            estado_sesion_dueno(&db, &sesion).unwrap(),
            Some(dueno.clone())
        );
        assert_eq!(sesion.leer().unwrap(), Some(dueno.clone()));

        // Desactivado: limpia la sesión y devuelve None.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE usuarios SET activo = 0 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
        }
        assert_eq!(estado_sesion_dueno(&db, &sesion).unwrap(), None);
        assert_eq!(sesion.leer().unwrap(), None);

        // Deja de ser gerente estando activo y sin permiso de página: limpia.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE usuarios SET activo = 1, es_gerente = 0 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
        }
        sesion.guardar(dueno.clone()).unwrap();
        assert_eq!(estado_sesion_dueno(&db, &sesion).unwrap(), None);
        assert_eq!(sesion.leer().unwrap(), None);

        // No gerente activo con permiso de página: la sesión sigue válida
        // aunque no sea gerente.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO usuario_permisos (usuario_id, seccion)
                 VALUES (?1, 'vuelve-y-gana')",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
        }
        sesion.guardar(dueno.clone()).unwrap();
        assert_eq!(
            estado_sesion_dueno(&db, &sesion).unwrap(),
            Some(dueno.clone())
        );
        assert_eq!(sesion.leer().unwrap(), Some(dueno.clone()));

        // Se le revoca el permiso de página: limpia.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "DELETE FROM usuario_permisos WHERE usuario_id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
        }
        assert_eq!(estado_sesion_dueno(&db, &sesion).unwrap(), None);
        assert_eq!(sesion.leer().unwrap(), None);

        // Eliminado: también limpia.
        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "UPDATE usuarios SET es_gerente = 1 WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            conn.execute(
                "DELETE FROM usuario_permisos WHERE usuario_id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
            conn.execute(
                "DELETE FROM usuarios WHERE id = ?1",
                rusqlite::params![dueno.usuario_id],
            )
            .unwrap();
        }
        sesion.guardar(dueno.clone()).unwrap();
        assert_eq!(estado_sesion_dueno(&db, &sesion).unwrap(), None);
        assert_eq!(sesion.leer().unwrap(), None);

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn lecturas_y_edicion_exigen_miniseccion_correspondiente() {
        let (db, dir) = db_temporal("comandos_minisecciones");
        generar_demo(&dir).expect("demo de prueba");
        let dep = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            dep
        };
        let sesion_dep = DuenoSesion {
            usuario_id: dep,
            nombre: "Dependiente".to_string(),
        };
        let cliente_id = {
            let conn = db.conn.lock().unwrap();
            clientes::crear_cliente(
                &conn,
                "555-9501",
                "Cliente Original",
                "2026-01-01 09:00:00",
            )
            .unwrap()
        };
        let fecha = "2026-01-17 00:00:00";

        // Sin sesión no se modifica nada (ni el barrido de vencimientos).
        let error = listar_clientes_actualizados(&db, None, fecha).unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
        let error = listar_clientes_por_vencer_actualizados(&db, None, fecha).unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
        let error = editar_cliente_autorizado(
            &db,
            None,
            cliente_id,
            "555-9502",
            "Sin Sesión",
            fecha,
        )
        .unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");

        // No gerente con página y sin filas: solo `clientes`.
        assert!(listar_clientes_actualizados(&db, Some(&sesion_dep), fecha).is_ok());
        let error =
            listar_clientes_por_vencer_actualizados(&db, Some(&sesion_dep), fecha).unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
        let error = editar_cliente_autorizado(
            &db,
            Some(&sesion_dep),
            cliente_id,
            "555-9502",
            "Sin Permiso",
            fecha,
        )
        .unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
        {
            let conn = db.conn.lock().unwrap();
            let cli = obtener_cliente(&conn, cliente_id).unwrap().unwrap();
            assert_eq!(cli.nombre, "Cliente Original");
            assert_eq!(cli.telefono, "555-9501");
        }

        // Con `por_vencer` y `panel` concedidas, listar y editar funcionan;
        // `clientes` ya no está permitida.
        {
            let conn = db.conn.lock().unwrap();
            guardar_minisecciones(
                &conn,
                dep,
                &["por_vencer".to_string(), "panel".to_string()],
            )
            .unwrap();
        }
        assert!(listar_clientes_por_vencer_actualizados(&db, Some(&sesion_dep), fecha).is_ok());
        let error = listar_clientes_actualizados(&db, Some(&sesion_dep), fecha).unwrap_err();
        assert!(error.contains("sesión de Vuelve y gana"), "error: {error}");
        let editado = editar_cliente_autorizado(
            &db,
            Some(&sesion_dep),
            cliente_id,
            "555-9502",
            "Cliente Editado",
            fecha,
        )
        .unwrap();
        assert_eq!(editado.nombre, "Cliente Editado");
        assert_eq!(editado.telefono, "555-9502");

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn minisecciones_usuario_valida_licencia_y_guarda_en_transaccion() {
        let (db, dir) = db_temporal("comandos_minisecciones_cmd");
        let (dep, gerente) = {
            let conn = db.conn.lock().unwrap();
            let dep = insertar_usuario(&conn, "Dependiente", Some("1234"), false, true);
            otorgar_seccion(&conn, dep, "vuelve-y-gana");
            let gerente = insertar_usuario(&conn, "Gerente Comandos", None, true, true);
            (dep, gerente)
        };

        // Sin licencia no se escribe, pero la lectura sigue funcionando.
        assert_eq!(
            guardar_minisecciones_usuario(&db, dep, &["panel".to_string()]).unwrap_err(),
            ERROR_SIN_LICENCIA
        );
        assert_eq!(
            obtener_minisecciones_usuario(&db, dep).unwrap(),
            vec!["clientes".to_string()]
        );

        generar_demo(&dir).expect("demo de prueba");
        let guardadas = guardar_minisecciones_usuario(
            &db,
            dep,
            &["panel".to_string(), "por_vencer".to_string(), "panel".to_string()],
        )
        .unwrap();
        assert_eq!(
            guardadas,
            vec!["por_vencer".to_string(), "panel".to_string()]
        );
        assert_eq!(obtener_minisecciones_usuario(&db, dep).unwrap(), guardadas);

        // Lista vacía con página: error y conserva lo guardado.
        let error = guardar_minisecciones_usuario(&db, dep, &[]).unwrap_err();
        assert!(error.contains("al menos una minisección"), "error: {error}");
        assert_eq!(
            obtener_minisecciones_usuario(&db, dep).unwrap(),
            vec!["por_vencer".to_string(), "panel".to_string()]
        );

        // Gerente: siempre las tres sin tocar filas.
        assert_eq!(
            guardar_minisecciones_usuario(&db, gerente, &[]).unwrap(),
            vec![
                "clientes".to_string(),
                "por_vencer".to_string(),
                "panel".to_string()
            ]
        );

        let error = guardar_minisecciones_usuario(
            &db,
            99999,
            &["clientes".to_string()],
        )
        .unwrap_err();
        assert_eq!(error, "El usuario no existe");

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn lecturas_publicas_normalizan_vencidos() {
        let (db, dir) = db_temporal("comandos_lecturas_vencidas");
        generar_demo(&dir).expect("demo de prueba");
        {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
        }
        let dueno = {
            let conn = db.conn.lock().unwrap();
            crear_gerente_con_sesion(&conn, "Dueña Lecturas")
        };
        let fecha = "2026-01-17 00:00:00";
        let crear_vencido = |telefono: &str, venta: i64| -> i64 {
            let conn = db.conn.lock().unwrap();
            let id = clientes::crear_cliente(
                &conn,
                telefono,
                "Vencido",
                "2026-01-01 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                id,
                Some(venta),
                100,
                &format!("Compra #{}", venta),
                "cajero",
                "2026-01-01 10:00:00",
            )
            .unwrap();
            id
        };

        // Buscar por teléfono normaliza solo a ese cliente.
        let c1 = crear_vencido("555-9201", 1);
        let encontrado = buscar_cliente_actualizado(&db, "555-9201", fecha)
            .unwrap()
            .unwrap();
        assert_eq!(encontrado.saldo_puntos, 0);
        assert_eq!(encontrado.vencen_en, None);
        {
            let conn = db.conn.lock().unwrap();
            let movs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM vyg_movimientos
                     WHERE cliente_id = ?1 AND tipo = ?2",
                    rusqlite::params![c1, TIPO_VENCIMIENTO],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(movs, 1);
        }
        assert_eq!(
            buscar_cliente_actualizado(&db, "555-9999", fecha).unwrap(),
            None
        );

        // Listar todos normaliza.
        let c2 = crear_vencido("555-9202", 2);
        let lista = listar_clientes_actualizados(&db, Some(&dueno), fecha).unwrap();
        let cli2 = lista.iter().find(|c| c.id == c2).unwrap();
        assert_eq!(cli2.saldo_puntos, 0);
        assert_eq!(cli2.vencen_en, None);

        // Listar por vencer normaliza y no incluye al vencido.
        let c3 = crear_vencido("555-9203", 3);
        let por_vencer =
            listar_clientes_por_vencer_actualizados(&db, Some(&dueno), fecha).unwrap();
        assert!(por_vencer.is_empty());
        {
            let conn = db.conn.lock().unwrap();
            let cli3 = obtener_cliente(&conn, c3).unwrap().unwrap();
            assert_eq!(cli3.saldo_puntos, 0);
            assert_eq!(cli3.vencen_en, None);
        }

        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn comandos_que_normalizan_rechazan_licencia_ausente_sin_escribir() {
        let (db, dir) = db_temporal("comandos_sin_licencia");
        let (dueno, cliente_id) = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueña Sin Licencia");
            let cliente_id = crear_cliente_vencido(&conn, "555-9301", 1);
            (dueno, cliente_id)
        };
        let fecha = FECHA_NORMALIZACION;
        let estado_antes = {
            let conn = db.conn.lock().unwrap();
            estado_cliente(&conn, cliente_id)
        };
        assert_eq!(estado_antes.0, 100);
        assert_eq!(estado_antes.1.as_deref(), Some(VENCEN_VENCIDO));

        // La sesión de Vuelve y gana existe y no debe tocarse al fallar la licencia.
        let sesion = SesionDuenoVyg::default();
        sesion.guardar(dueno.clone()).unwrap();

        assert_eq!(
            buscar_cliente_actualizado(&db, "555-9301", fecha).unwrap_err(),
            ERROR_SIN_LICENCIA
        );
        assert_eq!(
            listar_clientes_actualizados(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_SIN_LICENCIA
        );
        assert_eq!(
            listar_clientes_por_vencer_actualizados(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_SIN_LICENCIA
        );
        assert_eq!(
            cargar_panel_dueno(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_SIN_LICENCIA
        );

        assert_eq!(sesion.leer().unwrap(), Some(dueno));

        let conn = db.conn.lock().unwrap();
        assert_eq!(estado_cliente(&conn, cliente_id), estado_antes);
        assert_eq!(contar_movimientos(&conn, TIPO_VENCIMIENTO), 0);
        let total_movs: i64 = conn
            .query_row("SELECT COUNT(*) FROM vyg_movimientos", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total_movs, 1);
        assert_eq!(contar_solicitudes_canje(&conn), 0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn comandos_que_normalizan_rechazan_licencia_invalida_sin_escribir() {
        let (db, dir) = db_temporal("comandos_licencia_invalida");
        let (dueno, cliente_id) = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            let dueno = crear_gerente_con_sesion(&conn, "Dueña Licencia Inválida");
            let cliente_id = crear_cliente_vencido(&conn, "555-9302", 2);
            (dueno, cliente_id)
        };
        // Un archivo presente pero inválido no cae a la demo.
        std::fs::write(dir.join("licencia.lic"), b"contenido invalido").unwrap();
        let fecha = FECHA_NORMALIZACION;
        let estado_antes = {
            let conn = db.conn.lock().unwrap();
            estado_cliente(&conn, cliente_id)
        };

        assert_eq!(
            buscar_cliente_actualizado(&db, "555-9302", fecha).unwrap_err(),
            ERROR_LICENCIA_INVALIDA
        );
        assert_eq!(
            listar_clientes_actualizados(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_LICENCIA_INVALIDA
        );
        assert_eq!(
            listar_clientes_por_vencer_actualizados(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_LICENCIA_INVALIDA
        );
        assert_eq!(
            cargar_panel_dueno(&db, Some(&dueno), fecha).unwrap_err(),
            ERROR_LICENCIA_INVALIDA
        );

        let conn = db.conn.lock().unwrap();
        assert_eq!(estado_cliente(&conn, cliente_id), estado_antes);
        assert_eq!(contar_movimientos(&conn, TIPO_VENCIMIENTO), 0);
        assert_eq!(contar_solicitudes_canje(&conn), 0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn comandos_que_normalizan_con_licencia_valida_funcionan() {
        let (db, dir) = db_temporal("comandos_con_licencia");
        generar_demo(&dir).expect("demo de prueba");
        let dueno = {
            let conn = db.conn.lock().unwrap();
            set_modulo_activo(&conn, true).unwrap();
            crear_gerente_con_sesion(&conn, "Dueña Con Licencia")
        };
        let fecha = FECHA_NORMALIZACION;

        // Buscar normaliza al cliente encontrado.
        let c_buscar = {
            let conn = db.conn.lock().unwrap();
            crear_cliente_vencido(&conn, "555-9401", 1)
        };
        let encontrado = buscar_cliente_actualizado(&db, "555-9401", fecha)
            .unwrap()
            .unwrap();
        assert_eq!(encontrado.id, c_buscar);
        assert_eq!(encontrado.saldo_puntos, 0);
        assert_eq!(encontrado.vencen_en, None);

        // Listar normaliza a los clientes vencidos.
        let c_listar = {
            let conn = db.conn.lock().unwrap();
            crear_cliente_vencido(&conn, "555-9402", 2)
        };
        let lista = listar_clientes_actualizados(&db, Some(&dueno), fecha).unwrap();
        let cli_listar = lista.iter().find(|c| c.id == c_listar).unwrap();
        assert_eq!(cli_listar.saldo_puntos, 0);
        assert_eq!(cli_listar.vencen_en, None);

        // Listar por vencer normaliza antes de excluir al vencido.
        let c_por_vencer = {
            let conn = db.conn.lock().unwrap();
            crear_cliente_vencido(&conn, "555-9403", 3)
        };
        let por_vencer = listar_clientes_por_vencer_actualizados(&db, Some(&dueno), fecha).unwrap();
        assert!(por_vencer.is_empty());
        {
            let conn = db.conn.lock().unwrap();
            let cli = obtener_cliente(&conn, c_por_vencer).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
        }

        // El panel normaliza los vencidos y suma solo los saldos vigentes.
        let (c_panel, c_vigente) = {
            let conn = db.conn.lock().unwrap();
            let c_panel = crear_cliente_vencido(&conn, "555-9404", 4);
            let c_vigente = clientes::crear_cliente(
                &conn,
                "555-9405",
                "Vigente",
                "2026-01-15 09:00:00",
            )
            .unwrap();
            sumar_puntos(
                &conn,
                c_vigente,
                Some(5),
                30,
                "Compra #5",
                "cajero",
                "2026-01-16 10:00:00",
            )
            .unwrap();
            (c_panel, c_vigente)
        };
        let panel = cargar_panel_dueno(&db, Some(&dueno), fecha).unwrap();
        assert_eq!(panel.puntos_sin_canjear, 30);
        assert_eq!(panel.maximo_a_deber, 30.0);
        assert!(panel.clientes_por_vencer.is_empty());

        let conn = db.conn.lock().unwrap();
        for id in [c_buscar, c_listar, c_por_vencer, c_panel] {
            let cli = obtener_cliente(&conn, id).unwrap().unwrap();
            assert_eq!(cli.saldo_puntos, 0);
            assert_eq!(cli.vencen_en, None);
        }
        let cli_vigente = obtener_cliente(&conn, c_vigente).unwrap().unwrap();
        assert_eq!(cli_vigente.saldo_puntos, 30);
        assert_eq!(
            cli_vigente.vencen_en.as_deref(),
            Some("2026-01-31 23:59:59")
        );
        assert_eq!(contar_movimientos(&conn, TIPO_VENCIMIENTO), 4);
        assert_eq!(contar_solicitudes_canje(&conn), 0);

        drop(conn);
        drop(db);
        limpiar(&dir);
    }

    #[test]
    fn construir_merma_sin_datos_devuelve_none() {
        assert_eq!(construir_merma(None, None, None, None).unwrap(), None);
    }

    #[test]
    fn construir_merma_completa_devuelve_alguno_con_campos_correctos() {
        let merma = construir_merma(
            Some(7),
            Some(2.5),
            Some("tienda".to_string()),
            Some("  Derrame  ".to_string()),
        )
        .unwrap()
        .expect("debe construir la merma");
        assert_eq!(merma.producto_id, 7);
        assert_eq!(merma.cantidad, 2.5);
        assert_eq!(merma.tipo_origen, "tienda");
        assert_eq!(merma.justificacion, "  Derrame  ");
    }

    #[test]
    fn construir_merma_parcial_devuelve_error() {
        let esperado = "Datos de merma incompletos: envía producto, cantidad, origen y justificación, o ninguno";
        let casos = [
            construir_merma(Some(1), None, None, None),
            construir_merma(None, Some(1.0), None, None),
            construir_merma(None, None, Some("general".to_string()), None),
            construir_merma(None, None, None, Some("Motivo".to_string())),
            construir_merma(
                Some(1),
                Some(1.0),
                Some("general".to_string()),
                None,
            ),
            construir_merma(None, Some(1.0), Some("tienda".to_string()), Some("Motivo".to_string())),
        ];
        for caso in casos {
            assert_eq!(caso.unwrap_err(), esperado);
        }
    }
}
