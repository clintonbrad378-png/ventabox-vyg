pub mod license;
pub mod error_log;

// Fase 1: núcleo de negocio copiado verbatim de la app grande.
pub mod products;
pub mod inventory;
pub mod sales;
pub mod history;
pub mod settings;
pub mod access;
pub mod clientes;
pub mod caja;
pub mod pricing;
pub mod distribuidores;

// Cliente WiFi (extracto del lan.rs de la app grande; el servidor no va aquí).
pub mod lan;
