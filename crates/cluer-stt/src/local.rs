//! Modelo local (pendiente): Parakeet v3 con sherpa-onnx o whisper.cpp.
//! Se lista para que la UI lo muestre como "próximamente".

use std::sync::Arc;

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{Provider, ProviderInfo, ProviderKind, SpeechToText, SttProvider, SttSettings},
};

#[derive(Debug, Default)]
pub struct LocalProvider;

impl Provider for LocalProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "local",
            name: "Modelo local",
            kind: ProviderKind::Local,
            needs_api_key: false,
            website: "",
            available: false,
        }
    }
}

impl SttProvider for LocalProvider {
    fn default_model(&self) -> &'static str {
        "local"
    }
    fn create(&self, _: &SttSettings, _: Option<Secret>) -> Result<Arc<dyn SpeechToText>, AdapterError> {
        Err(AdapterError::NotImplemented("transcripción con modelo local"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listed_but_not_available() {
        assert_eq!(LocalProvider.default_model(), "local");
        let p = LocalProvider;
        assert!(!p.info().available);
        assert!(!p.info().needs_api_key);
        assert!(matches!(p.create(&SttSettings::default(), None), Err(AdapterError::NotImplemented(_))));
    }
}
