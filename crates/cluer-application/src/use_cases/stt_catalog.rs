//! Catálogo de proveedores de transcripción: listar, guardar la API key y crear el
//! proveedor elegido. Es el único sitio que une configuración, secretos y factorías.

use std::sync::Arc;

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{SecretStore, SpeechToText, SttProvider, SttProviderInfo, SttSettings},
};

#[derive(Debug, thiserror::Error)]
pub enum SttSetupError {
    #[error("proveedor desconocido: {0}")]
    UnknownProvider(String),
    #[error("el proveedor {0} todavía no está disponible")]
    NotAvailable(String),
    #[error("falta la API key de {0}")]
    MissingApiKey(String),
    #[error("el proveedor {0} no usa API key")]
    NoKeyNeeded(String),
    #[error("la API key está vacía")]
    EmptyApiKey,
    #[error(transparent)]
    Adapter(#[from] AdapterError),
}

#[derive(Debug)]
pub struct SttCatalog {
    providers: Vec<Arc<dyn SttProvider>>,
    secrets: Arc<dyn SecretStore>,
}

/// Nombre con el que se guarda la API key de un proveedor en el almacén de secretos.
pub fn api_key_name(provider_id: &str) -> String {
    format!("stt.{provider_id}.api_key")
}

impl SttCatalog {
    pub fn new(providers: Vec<Arc<dyn SttProvider>>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { providers, secrets }
    }

    pub fn list(&self) -> Vec<SttProviderInfo> {
        self.providers.iter().map(|p| p.info()).collect()
    }

    fn find(&self, id: &str) -> Result<&Arc<dyn SttProvider>, SttSetupError> {
        self.providers
            .iter()
            .find(|p| p.info().id == id)
            .ok_or_else(|| SttSetupError::UnknownProvider(id.to_string()))
    }

    fn keyed(&self, id: &str) -> Result<(), SttSetupError> {
        if self.find(id)?.info().needs_api_key { Ok(()) } else { Err(SttSetupError::NoKeyNeeded(id.into())) }
    }

    pub fn save_api_key(&self, id: &str, key: &Secret) -> Result<(), SttSetupError> {
        self.keyed(id)?;
        if key.is_blank() {
            return Err(SttSetupError::EmptyApiKey);
        }
        Ok(self.secrets.set(&api_key_name(id), &Secret::new(key.expose().trim()))?)
    }

    pub fn delete_api_key(&self, id: &str) -> Result<(), SttSetupError> {
        self.keyed(id)?;
        Ok(self.secrets.delete(&api_key_name(id))?)
    }

    pub fn has_api_key(&self, id: &str) -> Result<bool, SttSetupError> {
        self.keyed(id)?;
        Ok(self.secrets.get(&api_key_name(id))?.is_some())
    }

    /// Crea el proveedor configurado, con su API key si la necesita.
    pub fn build(&self, settings: &SttSettings) -> Result<Arc<dyn SpeechToText>, SttSetupError> {
        let provider = self.find(&settings.provider)?;
        let info = provider.info();
        if !info.available {
            return Err(SttSetupError::NotAvailable(info.id.into()));
        }
        let key = if info.needs_api_key {
            let key = self.secrets.get(&api_key_name(info.id))?;
            Some(key.ok_or_else(|| SttSetupError::MissingApiKey(info.id.into()))?)
        } else {
            None
        };
        Ok(provider.create(settings, key)?)
    }
}

#[cfg(test)]
pub(crate) mod fakes {
    use std::{collections::HashMap, sync::Mutex};

    use async_trait::async_trait;
    use cluer_domain::{
        model::AudioChannel,
        ports::{ProviderKind, SttSession},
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

    #[derive(Debug)]
    pub(crate) struct FakeStt(pub(crate) Option<String>);

    #[async_trait]
    impl SpeechToText for FakeStt {
        /// Indica si la factoría le pasó la API key correcta.
        fn provider_id(&self) -> &'static str {
            if self.0.as_deref() == Some("sk-1") { "fake+key" } else { "fake" }
        }
        async fn open(&self, _: AudioChannel, _: u32) -> Result<SttSession, AdapterError> {
            Err(AdapterError::NotImplemented("fake"))
        }
    }

    #[derive(Debug)]
    pub(crate) struct FakeProvider {
        pub(crate) id: &'static str,
        pub(crate) kind: ProviderKind,
        pub(crate) available: bool,
    }

    impl SttProvider for FakeProvider {
        fn info(&self) -> SttProviderInfo {
            SttProviderInfo {
                id: self.id,
                name: "Fake",
                kind: self.kind,
                needs_api_key: self.kind == ProviderKind::Cloud,
                website: "https://example.com",
                available: self.available,
            }
        }
        fn create(
            &self,
            _: &SttSettings,
            key: Option<Secret>,
        ) -> Result<Arc<dyn SpeechToText>, AdapterError> {
            Ok(Arc::new(FakeStt(key.map(|k| k.expose().to_string()))))
        }
    }
}

#[cfg(test)]
mod tests {
    use cluer_domain::{model::AudioChannel, ports::ProviderKind};

    use super::{fakes::*, *};

    fn catalog() -> SttCatalog {
        SttCatalog::new(
            vec![
                Arc::new(FakeProvider { id: "cloud", kind: ProviderKind::Cloud, available: true }),
                Arc::new(FakeProvider { id: "local", kind: ProviderKind::Local, available: true }),
                Arc::new(FakeProvider { id: "soon", kind: ProviderKind::Cloud, available: false }),
            ],
            Arc::new(MemSecrets::default()),
        )
    }

    fn settings(p: &str) -> SttSettings {
        SttSettings { provider: p.into(), ..SttSettings::default() }
    }

    #[test]
    fn key_lifecycle_is_trimmed_and_named() {
        let c = catalog();
        assert!(!c.has_api_key("cloud").unwrap());
        c.save_api_key("cloud", &Secret::new("  sk-1 \n")).unwrap();
        assert!(c.has_api_key("cloud").unwrap());
        assert_eq!(api_key_name("cloud"), "stt.cloud.api_key");
        c.delete_api_key("cloud").unwrap();
        assert!(!c.has_api_key("cloud").unwrap());
    }

    #[test]
    fn rejects_bad_key_operations() {
        let c = catalog();
        assert!(matches!(c.save_api_key("cloud", &Secret::new(" ")), Err(SttSetupError::EmptyApiKey)));
        assert!(matches!(c.save_api_key("local", &Secret::new("x")), Err(SttSetupError::NoKeyNeeded(_))));
        assert!(matches!(c.delete_api_key("nope"), Err(SttSetupError::UnknownProvider(_))));
        assert_eq!(c.list().len(), 3);
    }

    #[test]
    fn build_requires_key_only_for_cloud() {
        let c = catalog();
        assert!(matches!(c.build(&settings("cloud")), Err(SttSetupError::MissingApiKey(_))));
        c.save_api_key("cloud", &Secret::new("sk-1")).unwrap();
        assert_eq!(c.build(&settings("cloud")).unwrap().provider_id(), "fake+key");
        let local = c.build(&settings("local")).unwrap();
        assert_eq!(local.provider_id(), "fake");
        assert!(futures::executor::block_on(local.open(AudioChannel::Me, 16_000)).is_err());
        assert!(matches!(c.build(&settings("soon")), Err(SttSetupError::NotAvailable(_))));
        assert!(matches!(c.build(&settings("x")), Err(SttSetupError::UnknownProvider(_))));
        assert!(SttSetupError::EmptyApiKey.to_string().contains("vacía"));
    }
}
