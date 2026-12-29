//! Cliente de la Messages API de Anthropic (Claude). Protocolo propio: cabeceras `x-api-key`
//! y `anthropic-version`, `system` aparte y eventos SSE con tipo (ver `protocol.rs`).

pub(crate) mod protocol;

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{
        LlmClient, LlmProvider, LlmRequest, LlmSettings, ModelInfo, Provider, ProviderInfo, TokenStream,
    },
};

use crate::compat::{account, protocol::http_error, tokens};
use protocol::AnthropicDecoder;

/// Versión de la API que se pide en cada llamada.
pub(crate) const API_VERSION: &str = "2026-10-21";

/// Ficha de Anthropic. `base_url` sin `/messages` al final (se cambia en los tests).
#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    pub info: ProviderInfo,
    pub base_url: String,
    pub default_model: &'static str,
}

impl AnthropicProvider {
    pub(crate) fn new() -> Self {
        Self {
            info: ProviderInfo {
                id: "anthropic",
                name: "Anthropic (Claude)",
                kind: cluer_domain::ports::ProviderKind::Cloud,
                needs_api_key: true,
                website: "https://platform.claude.com/settings/keys",
                available: true,
            },
            base_url: "https://api.anthropic.com/v1".into(),
            default_model: "claude-opus-5-5",
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url.trim_end_matches('/'))
    }
}

#[async_trait]
impl Provider for AnthropicProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn models(&self, api_key: Option<&Secret>) -> Result<Vec<ModelInfo>, AdapterError> {
        let url = self.url("models?limit=1000");
        let v = account::get_json(self.info.id, &url, api_key, account::Auth::Anthropic).await?;
        Ok(account::anthropic_models(&v))
    }
}

impl LlmProvider for AnthropicProvider {
    fn default_model(&self) -> &'static str {
        self.default_model
    }

    fn create(
        &self,
        settings: &LlmSettings,
        api_key: Option<Secret>,
    ) -> Result<Arc<dyn LlmClient>, AdapterError> {
        let Some(api_key) = api_key else {
            return Err(AdapterError::PermissionDenied(format!("falta la API key de {}", self.info.name)));
        };
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| AdapterError::Backend(e.to_string()))?;
        let model = settings.model.clone().unwrap_or_else(|| self.default_model.to_string());
        Ok(Arc::new(AnthropicClient { url: self.url("messages"), model, api_key, http }))
    }
}

#[derive(Debug)]
struct AnthropicClient {
    url: String,
    model: String,
    /// `Debug` de `Secret` no muestra el valor.
    api_key: Secret,
    http: reqwest::Client,
}

impl AnthropicClient {
    /// `fast`: esfuerzo bajo y, si el modelo lo admite, `fallbacks` (con su cabecera beta).
    async fn send(&self, req: &LlmRequest, fast: bool) -> Result<reqwest::Response, AdapterError> {
        let extra = fast.then(|| protocol::fast_fields(&self.model));
        let mut http = self
            .http
            .post(&self.url)
            .header("x-api-key", self.api_key.expose())
            .header("anthropic-version", API_VERSION)
            .json(&protocol::request_body(&self.model, req, extra.as_ref()));
        if fast && protocol::has_fallback(&self.model) {
            http = http.header("anthropic-beta", protocol::FALLBACK_BETA);
        }
        http.send().await.map_err(|e| account::send_error("anthropic", &self.url, &e))
    }
}

#[async_trait]
impl LlmClient for AnthropicClient {
    fn backend_name(&self) -> &'static str {
        "anthropic"
    }

    fn model(&self) -> &str {
        &self.model
    }

    async fn stream(&self, req: LlmRequest) -> Result<TokenStream, AdapterError> {
        let mut resp = self.send(&req, true).await?;
        if resp.status() == reqwest::StatusCode::BAD_REQUEST {
            tracing::warn!(model = %self.model, "el modelo no acepta el modo rápido; se repite sin él");
            resp = self.send(&req, false).await?;
        }
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(http_error("anthropic", status.as_u16(), &body));
        }
        Ok(Box::pin(tokens::<AnthropicDecoder, _, _, _>(resp.bytes_stream())))
    }
}

#[cfg(test)]
mod tests;
