use std::{collections::HashMap, sync::Mutex};

use async_trait::async_trait;
use cluer_domain::{
    model::AudioChannel,
    ports::{LlmRequest, ProviderKind, SttSession, TokenStream},
};

use super::*;

#[derive(Debug, Default)]
pub(crate) struct MemSecrets(pub(crate) Mutex<HashMap<String, String>>);

impl SecretStore for MemSecrets {
    fn get(&self, key: &str) -> Result<Option<Secret>, AdapterError> {
        Ok(self.0.lock().unwrap().get(key).map(|v| Secret::new(v.clone())))
    }
    fn set(&self, key: &str, value: &Secret) -> Result<(), AdapterError> {
        self.0.lock().unwrap().insert(key.into(), value.expose().into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), AdapterError> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

/// Indica en su nombre si la factoría le pasó la API key correcta.
#[derive(Debug)]
pub(crate) struct FakeEngine(pub(crate) Option<String>, pub(crate) String);

impl FakeEngine {
    fn tag(&self) -> &'static str {
        if self.0.as_deref() == Some("sk-1") { "fake+key" } else { "fake" }
    }
}

#[async_trait]
impl SpeechToText for FakeEngine {
    fn provider_id(&self) -> &'static str {
        self.tag()
    }
    async fn open(&self, _: AudioChannel, _: u32) -> Result<SttSession, AdapterError> {
        Err(AdapterError::NotImplemented("fake"))
    }
}

#[async_trait]
impl LlmClient for FakeEngine {
    fn backend_name(&self) -> &'static str {
        self.tag()
    }
    fn model(&self) -> &str {
        &self.1
    }
    async fn stream(&self, _: LlmRequest) -> Result<TokenStream, AdapterError> {
        Err(AdapterError::NotImplemented("fake"))
    }
}

#[derive(Debug)]
pub(crate) struct FakeProvider {
    pub(crate) id: &'static str,
    pub(crate) kind: ProviderKind,
    pub(crate) available: bool,
}

impl FakeProvider {
    pub(crate) fn new(id: &'static str, kind: ProviderKind, available: bool) -> Self {
        Self { id, kind, available }
    }
}

impl Provider for FakeProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: self.id,
            name: "Fake",
            kind: self.kind,
            needs_api_key: self.kind == ProviderKind::Cloud,
            website: "https://example.com",
            available: self.available,
        }
    }
}

impl SttProvider for FakeProvider {
    fn default_model(&self) -> &'static str {
        "stt-falso"
    }
    fn create(&self, _: &SttSettings, key: Option<Secret>) -> Result<Arc<dyn SpeechToText>, AdapterError> {
        Ok(Arc::new(FakeEngine(key.map(|k| k.expose().to_string()), String::new())))
    }
}

impl LlmProvider for FakeProvider {
    fn default_model(&self) -> &'static str {
        "modelo-por-defecto"
    }
    fn create(&self, s: &LlmSettings, key: Option<Secret>) -> Result<Arc<dyn LlmClient>, AdapterError> {
        let model = s.model.clone().unwrap_or_else(|| LlmProvider::default_model(self).into());
        Ok(Arc::new(FakeEngine(key.map(|k| k.expose().to_string()), model)))
    }
}
