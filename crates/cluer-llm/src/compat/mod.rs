//! Cliente del protocolo de chat compatible (Gemini, `DeepSeek`, `OpenRouter`, Ollama, LM Studio…).

pub(crate) mod account;
pub(crate) mod protocol;

pub use account::{AccountApi, ModelsApi};

use std::{collections::VecDeque, sync::Arc, time::Duration};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{
        AccountInfo, LlmClient, LlmProvider, LlmRequest, LlmSettings, ModelInfo, Provider, ProviderInfo,
        TokenStream,
    },
};
use futures::{StreamExt, stream};

use protocol::{Decode, Event, SseDecoder};

/// Ficha + URL de un proveedor compatible (ver `presets.rs`).
#[derive(Debug, Clone)]
pub struct CompatProvider {
    pub info: ProviderInfo,
    /// Sin `/chat/completions` al final.
    pub base_url: String,
    pub default_model: &'static str,
    /// Nombre del límite de tokens en el cuerpo: `max_tokens` o, en `OpenAI`, `max_completion_tokens`.
    pub tokens_field: &'static str,
    /// Campos extra del proveedor para responder rápido (sin razonamiento largo).
    /// Si el modelo los rechaza (HTTP 400), se repite la petición sin ellos.
    pub fast: Option<serde_json::Value>,
    /// Dónde pedir la lista de modelos.
    pub models_api: ModelsApi,
    /// Cómo consultar saldo o consumo.
    pub account_api: AccountApi,
}

impl CompatProvider {
    fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url.trim_end_matches('/'))
    }
}

#[async_trait]
impl Provider for CompatProvider {
    fn info(&self) -> ProviderInfo {
        self.info.clone()
    }

    async fn models(&self, api_key: Option<&Secret>) -> Result<Vec<ModelInfo>, AdapterError> {
        let id = self.info.id;
        match &self.models_api {
            ModelsApi::OpenAi | ModelsApi::OpenAiChat => {
                let v = account::get_json(id, &self.url("models"), api_key, account::Auth::Bearer).await?;
                Ok(if self.models_api == ModelsApi::OpenAiChat {
                    account::openai_chat_models(&v)
                } else {
                    account::openai_models(&v)
                })
            }
            ModelsApi::Ollama { url } => {
                let v = account::get_json(id, url, api_key, account::Auth::Bearer).await?;
                Ok(account::ollama_models(&v))
            }
            ModelsApi::Gemini { url } => {
                let v = account::get_json(id, url, api_key, account::Auth::GoogleKey).await?;
                Ok(account::gemini_models(&v))
            }
        }
    }

    async fn account(&self, api_key: Option<&Secret>) -> Result<AccountInfo, AdapterError> {
        let id = self.info.id;
        let bearer = account::Auth::Bearer;
        match self.account_api {
            AccountApi::None => Err(AdapterError::Unsupported(format!(
                "{} no permite consultar el saldo por API; revísalo en su web",
                self.info.name
            ))),
            AccountApi::DeepSeek => Ok(account::deepseek_account(
                &account::get_json(id, &self.url("user/balance"), api_key, bearer).await?,
            )),
            AccountApi::OpenRouter => Ok(account::openrouter_account(
                &account::get_json(id, &self.url("key"), api_key, bearer).await?,
            )),
        }
    }
}

impl LlmProvider for CompatProvider {
    fn default_model(&self) -> &'static str {
        self.default_model
    }

    fn create(
        &self,
        settings: &LlmSettings,
        api_key: Option<Secret>,
    ) -> Result<Arc<dyn LlmClient>, AdapterError> {
        if self.info.needs_api_key && api_key.is_none() {
            return Err(AdapterError::PermissionDenied(format!("falta la API key de {}", self.info.name)));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| AdapterError::Backend(e.to_string()))?;
        let model = settings.model.clone().unwrap_or_else(|| self.default_model.to_string());
        Ok(Arc::new(CompatClient {
            id: self.info.id,
            url: format!("{}/chat/completions", self.base_url.trim_end_matches('/')),
            model,
            api_key,
            http,
            tokens_field: self.tokens_field,
            fast: self.fast.clone(),
        }))
    }
}

#[derive(Debug)]
struct CompatClient {
    id: &'static str,
    url: String,
    model: String,
    /// `Debug` de `Secret` no muestra el valor.
    api_key: Option<Secret>,
    http: reqwest::Client,
    tokens_field: &'static str,
    fast: Option<serde_json::Value>,
}

impl CompatClient {
    async fn send(
        &self,
        req: &LlmRequest,
        extra: Option<&serde_json::Value>,
    ) -> Result<reqwest::Response, AdapterError> {
        let mut http = self.http.post(&self.url).json(&protocol::request_body(
            &self.model,
            req,
            self.tokens_field,
            extra,
        ));
        if let Some(key) = &self.api_key {
            http = http.bearer_auth(key.expose());
        }
        http.send().await.map_err(|e| account::send_error(self.id, &self.url, &e))
    }
}

#[async_trait]
impl LlmClient for CompatClient {
    fn backend_name(&self) -> &'static str {
        self.id
    }

    fn model(&self) -> &str {
        &self.model
    }

    /// Si el proveedor responde 400, se reintenta: sin la captura si el modelo no ve imágenes
    /// (avisándolo al principio de la respuesta) y sin el modo rápido si no lo acepta.
    async fn stream(&self, mut req: LlmRequest) -> Result<TokenStream, AdapterError> {
        let mut extra = self.fast.as_ref();
        let mut notice = None;
        loop {
            let resp = self.send(&req, extra).await?;
            let status = resp.status();
            if status.is_success() {
                let text = tokens::<SseDecoder, _, _, _>(resp.bytes_stream());
                return Ok(Box::pin(stream::iter(notice.map(Ok)).chain(text)));
            }
            let body = resp.text().await.unwrap_or_default();
            if status == reqwest::StatusCode::BAD_REQUEST {
                if !req.images.is_empty() && protocol::rejects_images(&body) {
                    tracing::warn!(provider = self.id, model = %self.model, "el modelo no ve imágenes; se repite sin la captura");
                    req.images.clear();
                    notice = Some(protocol::NO_VISION_NOTICE.to_owned());
                    continue;
                }
                if extra.take().is_some() {
                    tracing::warn!(provider = self.id, model = %self.model, "el modelo no acepta el modo rápido; se repite sin él");
                    continue;
                }
            }
            return Err(protocol::http_error(self.id, status.as_u16(), &body));
        }
    }
}

/// Convierte los bytes de la respuesta en texto con el decodificador `D`.
/// Termina en el evento de fin, al primer error o al cerrarse la conexión.
pub(crate) fn tokens<D, S, B, E>(body: S) -> impl futures::Stream<Item = Result<String, AdapterError>> + Send
where
    D: Decode,
    S: futures::Stream<Item = Result<B, E>> + Send + Unpin + 'static,
    B: AsRef<[u8]>,
    E: std::fmt::Display,
{
    let state = (body, D::default(), VecDeque::<Event>::new(), false);
    stream::unfold(state, |(mut body, mut dec, mut pending, mut ended)| async move {
        loop {
            if ended {
                return None;
            }
            match pending.pop_front() {
                Some(Event::Text(t)) => return Some((Ok(t), (body, dec, pending, ended))),
                Some(Event::Done) => return None,
                Some(Event::Error(e)) => {
                    ended = true;
                    return Some((Err(e), (body, dec, pending, ended)));
                }
                None => {}
            }
            match body.next().await {
                Some(Ok(bytes)) => pending.extend(dec.push(bytes.as_ref())),
                Some(Err(e)) => {
                    ended = true;
                    return Some((
                        Err(AdapterError::Backend(format!("conexión cortada: {e}"))),
                        (body, dec, pending, ended),
                    ));
                }
                None => return None,
            }
        }
    })
}

#[cfg(test)]
pub(crate) mod tests;
