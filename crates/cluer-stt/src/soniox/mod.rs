//! Soniox: transcripción en tiempo real por WebSocket.
//! Referencia: <https://docs.soniox.com/stt/api-reference/websocket-api>

mod client;
mod protocol;
mod rest;

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::{AudioChannel, Secret},
    ports::{
        AccountInfo, ModelInfo, Provider, ProviderInfo, ProviderKind, SpeechToText, SttProvider, SttSession,
        SttSettings,
    },
};

/// Soniox cierra la conexión tras 20 s sin actividad; mandamos keepalive antes.
const KEEPALIVE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct SonioxProvider {
    url: String,
    /// API REST (modelos y consumo).
    api: String,
    keepalive: Duration,
}

impl Default for SonioxProvider {
    fn default() -> Self {
        Self { url: protocol::DEFAULT_URL.into(), api: rest::DEFAULT_API.into(), keepalive: KEEPALIVE }
    }
}

fn need_key(key: Option<&Secret>) -> Result<&Secret, AdapterError> {
    key.ok_or_else(|| AdapterError::PermissionDenied("falta la API key de Soniox".into()))
}

#[async_trait]
impl Provider for SonioxProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "soniox",
            name: "Soniox",
            kind: ProviderKind::Cloud,
            needs_api_key: true,
            website: "https://console.soniox.com",
            available: true,
        }
    }

    async fn models(&self, api_key: Option<&Secret>) -> Result<Vec<ModelInfo>, AdapterError> {
        let v = rest::get_json(&format!("{}/models", self.api), need_key(api_key)?).await?;
        Ok(rest::realtime_models(&v))
    }

    async fn account(&self, api_key: Option<&Secret>) -> Result<AccountInfo, AdapterError> {
        let (start, end) = rest::month_window(rest::now_secs());
        let url = format!("{}/usage/summary?start_time={start}&end_time={end}", self.api);
        Ok(rest::usage_account(&rest::get_json(&url, need_key(api_key)?).await?))
    }
}

impl SttProvider for SonioxProvider {
    fn default_model(&self) -> &'static str {
        protocol::MODEL
    }
    fn create(
        &self,
        settings: &SttSettings,
        api_key: Option<Secret>,
    ) -> Result<Arc<dyn SpeechToText>, AdapterError> {
        let api_key =
            api_key.ok_or_else(|| AdapterError::PermissionDenied("falta la API key de Soniox".into()))?;
        Ok(Arc::new(SonioxStt {
            url: self.url.clone(),
            keepalive: self.keepalive,
            api_key,
            model: settings.model.clone().unwrap_or_else(|| protocol::MODEL.to_owned()),
            language_hints: settings.language_hints.clone(),
        }))
    }
}

#[derive(Debug)]
struct SonioxStt {
    url: String,
    keepalive: Duration,
    api_key: Secret,
    model: String,
    language_hints: Vec<String>,
}

#[async_trait]
impl SpeechToText for SonioxStt {
    fn provider_id(&self) -> &'static str {
        "soniox"
    }

    async fn open(&self, channel: AudioChannel, sample_rate: u32) -> Result<SttSession, AdapterError> {
        let start = protocol::start_request(&self.model, &self.language_hints, sample_rate);
        client::connect(&self.url, &self.api_key, start, channel, self.keepalive).await
    }
}

#[cfg(test)]
mod tests;
