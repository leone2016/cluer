//! # cluer-application
//!
//! Casos de uso. Orquestan los puertos de `cluer-domain` sin conocer
//! qué implementación concreta hay detrás (inyección por `Arc<dyn Port>`).

pub mod prompt;
pub mod question;
pub mod use_cases;

pub use use_cases::{
    ask::AskAssistant,
    catalog::{LlmCatalog, ProviderCatalog, SetupError, SttCatalog},
    live_transcript::{LiveTranscript, TranscriptLine},
    quick::{AutoSuggest, QuickAction},
    session::SessionController,
    transcription::{metered, start_transcription},
};
