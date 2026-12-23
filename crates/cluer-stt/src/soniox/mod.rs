//! Soniox: transcripción en tiempo real por WebSocket.
//! Referencia: <https://docs.soniox.com/stt/api-reference/websocket-api>

mod client;
mod protocol;

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::{AudioChannel, Secret},
    ports::{Provider, ProviderInfo, ProviderKind, SpeechToText, SttProvider, SttSession, SttSettings},
};

/// Soniox cierra la conexión tras 20 s sin actividad; mandamos keepalive antes.
const KEEPALIVE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone)]
pub struct SonioxProvider {
    url: String,
    keepalive: Duration,
}

impl Default for SonioxProvider {
    fn default() -> Self {
        Self { url: protocol::DEFAULT_URL.into(), keepalive: KEEPALIVE }
    }
}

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
}

impl SttProvider for SonioxProvider {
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
            language_hints: settings.language_hints.clone(),
        }))
    }
}

#[derive(Debug)]
struct SonioxStt {
    url: String,
    keepalive: Duration,
    api_key: Secret,
    language_hints: Vec<String>,
}

#[async_trait]
impl SpeechToText for SonioxStt {
    fn provider_id(&self) -> &'static str {
        "soniox"
    }

    async fn open(&self, channel: AudioChannel, sample_rate: u32) -> Result<SttSession, AdapterError> {
        let start = protocol::start_request(&self.language_hints, sample_rate);
        client::connect(&self.url, &self.api_key, start, channel, self.keepalive).await
    }
}

#[cfg(test)]
mod tests;
