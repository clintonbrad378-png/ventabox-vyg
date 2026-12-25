//! Módulo opcional «Vuelve y gana» (puntos por compras).
//!
//! Fase 2: datos, migraciones propias (`vyg_migraciones`), configuración,
//! clientes por teléfono único, productos «sin puntos», cálculo de puntos,
//! vencimiento a 15 días y reinicio del plazo. Las tablas nuevas usan el
//! prefijo `vyg_` y no llevan claves foráneas hacia tablas existentes.
//!
//! Funciones de datos (`clientes`, `config`, `puntos`): NO abren transacciones
//! propias; reciben `&rusqlite::Connection` y operan directamente sobre ella
//! para poder usarse dentro de `Database::with_transaction` (que no es
//! reentrante).
//!
//! `migrar` es la excepción: gestiona su propia transacción atómica
//! (`unchecked_transaction`) y NO debe invocarse dentro de una transacción
//! activa. `Database::migrate` la llama con la conexión bloqueada, fuera de
//! cualquier otra transacción.
//!
//! La API interna se consumirá en las fases 3-5 (ventas, anulaciones, canje,
//! permisos, pantallas); por ahora solo la usan los tests.
#![cfg_attr(not(test), allow(dead_code))]

mod migraciones;
pub(crate) mod clientes;
pub(crate) mod config;
pub(crate) mod puntos;

pub(crate) use migraciones::migrar;
