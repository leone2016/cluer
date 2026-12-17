//! Puertos de salida: lo que el núcleo necesita del mundo exterior.
//! Cada puerto se implementa en su propio crate adaptador y puede desarrollarse
//! y probarse de forma independiente.

pub mod audio;
pub mod cloak;
pub mod llm;
pub mod screen;
pub mod storage;
pub mod stt;

pub use audio::{AudioSource, AudioStream};
pub use cloak::{CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef};
pub use llm::{LlmClient, LlmRequest, TokenStream};
pub use screen::ScreenCapturer;
pub use storage::{ModeRepository, SessionRepository};
pub use stt::{SpeechToText, SttStream};
