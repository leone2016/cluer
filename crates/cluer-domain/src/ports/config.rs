//! Configuración de la persona usuaria (sin secretos: las API keys van al llavero).

use std::fmt::Debug;

use crate::{
    AdapterError,
    ports::{LlmSettings, SttSettings},
};

/// Un modelo que la persona añadió a su lista (proveedor + modelo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedModel {
    pub provider: String,
    pub model: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AppConfig {
    /// Asistente predeterminado (el que responde).
    pub llm: LlmSettings,
    /// Modelos del asistente guardados por la persona.
    pub llm_models: Vec<SavedModel>,
    /// Transcripción predeterminada.
    pub stt: SttSettings,
    pub stt_models: Vec<SavedModel>,
    /// Id del último modo elegido.
    pub mode: Option<String>,
}

pub trait ConfigStore: Debug + Send + Sync {
    /// Sin archivo todavía = configuración por defecto.
    fn load(&self) -> Result<AppConfig, AdapterError>;
    fn save(&self, config: &AppConfig) -> Result<(), AdapterError>;
    /// Dónde se guarda, para mostrarlo.
    fn location(&self) -> String;
}
