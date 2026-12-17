//! # cluer-domain
//!
//! Capa interna de la arquitectura limpia. Contiene:
//! - `model`: entidades y value objects (sesión, transcripción, modos, audio, capturas).
//! - `ports`: traits que los adaptadores (audio, pantalla, ocultación, STT, LLM, storage)
//!   deben implementar.
//!
//! Regla: este crate **no** depende de GTK, tokio, ni de ninguna API de sistema operativo.

pub mod error;
pub mod model;
pub mod ports;

pub use error::AdapterError;
