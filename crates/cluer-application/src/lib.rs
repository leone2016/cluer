//! # cluer-application
//!
//! Casos de uso. Orquestan los puertos de `cluer-domain` sin conocer
//! qué implementación concreta hay detrás (inyección por `Arc<dyn Port>`).

pub mod prompt;
pub mod question;
pub mod use_cases;

pub use use_cases::{
    ask::AskAssistant,
    session::SessionController,
    stt_catalog::{SttCatalog, SttSetupError},
    transcription::start_transcription,
};
