//! Módulo opcional «Vuelve y gana» (puntos por compras).
//!
//! Fase 2: datos, migraciones propias (`vyg_migraciones`), configuración,
//! clientes por teléfono único, productos «sin puntos», cálculo de puntos,
//! vencimiento a 15 días (fin del día 15 local) y reinicio del plazo.
//! Fase 3: enganche a ventas, anulaciones y reset del día (reversión de
//! puntos, recálculo de plazo y aviso de revisión tras canje). Las tablas
//! nuevas usan el prefijo `vyg_` y no llevan claves foráneas hacia tablas
//! existentes.
//!
//! Funciones de datos (`canjes`, `clientes`, `config`, `operaciones_dueno`,
//! `panel`, `permisos`, `puntos`, `ventas`): NO abren transacciones propias; reciben
//! `&rusqlite::Connection` y operan directamente sobre ella para poder usarse
//! dentro de `Database::with_transaction` (que no es reentrante).
//!
//! `migrar` es la excepción: gestiona su propia transacción atómica
//! (`unchecked_transaction`) y NO debe invocarse dentro de una transacción
//! activa. `Database::migrate` la llama con la conexión bloqueada, fuera de
//! cualquier otra transacción.
//!
//! Los comandos Tauri del módulo viven en `comandos` y se registran en
//! `src-tauri/src/lib.rs`.
#![cfg_attr(not(test), allow(dead_code))]

mod migraciones;
pub(crate) mod canjes;
pub(crate) mod clientes;
pub(crate) mod comandos;
pub(crate) mod config;
pub(crate) mod operaciones_dueno;
pub(crate) mod panel;
pub(crate) mod permisos;
pub(crate) mod puntos;
pub(crate) mod sesion;
pub(crate) mod ventas;

pub(crate) use migraciones::migrar;
