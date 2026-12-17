use std::pin::Pin;

use async_trait::async_trait;
use futures_core::Stream;

use crate::{error::AdapterResult, model::Screenshot};

pub type TokenStream = Pin<Box<dyn Stream<Item = AdapterResult<String>> + Send>>;

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub system: String,
    pub user: String,
    pub images: Vec<Screenshot>,
    pub max_tokens: u32,
}

/// Cliente LLM con respuesta en streaming. Implementaciones en `cluer-llm`.
#[async_trait]
pub trait LlmClient: std::fmt::Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;
    async fn stream(&self, req: LlmRequest) -> AdapterResult<TokenStream>;
}
