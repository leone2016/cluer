//! Puertos de salida: lo que el núcleo necesita del mundo exterior.
//! Cada puerto se implementa en su propio crate adaptador y puede desarrollarse
//! y probarse de forma independiente.

pub mod audio;
pub mod cloak;
pub mod config;
pub mod hotkeys;
pub mod llm;
pub mod local_models;
pub mod permissions;
pub mod provider;
pub mod screen;
pub mod secrets;
pub mod storage;
pub mod stt;
pub mod updates;

pub use audio::{AudioSource, AudioStream};
pub use cloak::{Area, CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef};
pub use config::{AppConfig, ConfigStore, SavedModel};
pub use hotkeys::{Direction, GlobalHotkeys, HotkeyAction, HotkeyBinding, HotkeyHandler};
pub use llm::{ChatMessage, ChatRole, LlmClient, LlmProvider, LlmRequest, LlmSettings, TokenStream};
pub use local_models::{DownloadProgress, LocalModelInfo, LocalModelStore};
pub use permissions::{Permission, PermissionChecker, PermissionStatus};
pub use provider::{AccountInfo, ModelInfo, Provider, ProviderInfo, ProviderKind};
pub use screen::ScreenCapturer;
pub use secrets::SecretStore;
pub use storage::{CaptureStore, ModeRepository, SessionRepository};
pub use stt::{AudioSink, SpeechToText, SttProvider, SttSession, SttSettings, TranscriptStream};
pub use updates::{Release, ReleaseAsset, UpdateSource};
