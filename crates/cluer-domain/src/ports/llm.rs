//! Asistente (LLM), con el mismo patrón que la transcripción:
//! - **Strategy:** [`LlmClient`] responde en streaming; el resto de la app no sabe qué modelo hay detrás.
//! - **Factory:** [`LlmProvider`] crea el cliente a partir de la configuración y la API key.

use std::{pin::Pin, sync::Arc};

use async_trait::async_trait;
use futures_core::Stream;

use super::provider::Provider;
use crate::{
    error::AdapterResult,
    model::{Screenshot, Secret},
};

pub type TokenStream = Pin<Box<dyn Stream<Item = AdapterResult<String>> + Send>>;

/// Quién dijo un mensaje anterior del chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatRole {
    User,
    Assistant,
}

/// Mensaje anterior del chat (solo texto; las capturas viejas no se reenvían).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub system: String,
    /// Turnos anteriores del chat, del más antiguo al más reciente.
    pub history: Vec<ChatMessage>,
    pub user: String,
    pub images: Vec<Screenshot>,
    pub max_tokens: u32,
}

/// Configuración elegida por la persona usuaria (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LlmSettings {
    /// Proveedor elegido; `None` = el primero que tenga API key guardada.
    pub provider: Option<String>,
    /// Modelo; `None` = el recomendado por el proveedor.
    pub model: Option<String>,
}

/// Factory: crea el [`LlmClient`] de un proveedor (se describe con [`Provider::info`]).
pub trait LlmProvider: Provider {
    /// Modelo que se usa si la persona no elige otro.
    fn default_model(&self) -> &'static str;
    fn create(&self, settings: &LlmSettings, api_key: Option<Secret>) -> AdapterResult<Arc<dyn LlmClient>>;
}

/// Cliente LLM con respuesta en streaming. Implementaciones en `cluer-llm`.
#[async_trait]
pub trait LlmClient: std::fmt::Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;
    /// Modelo concreto que responde (para mostrarlo en la UI).
    fn model(&self) -> &str;
    async fn stream(&self, req: LlmRequest) -> AdapterResult<TokenStream>;
}
