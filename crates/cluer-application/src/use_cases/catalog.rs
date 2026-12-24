//! Catálogo de proveedores (transcripción, asistente…): listar, guardar la API key en el
//! almacén cifrado y crear el proveedor elegido. Es el único sitio que une configuración,
//! secretos y factorías. Una familia = un prefijo de clave (`stt`, `llm`).

use std::sync::Arc;

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{
        AccountInfo, LlmClient, LlmProvider, LlmSettings, ModelInfo, Provider, ProviderInfo, SecretStore,
        SpeechToText, SttProvider, SttSettings,
    },
};

#[derive(Debug, thiserror::Error)]
pub enum SetupError {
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
    #[error("no hay ningún proveedor con API key guardada")]
    NothingConfigured,
    #[error(transparent)]
    Adapter(#[from] AdapterError),
}

#[derive(Debug)]
pub struct ProviderCatalog<P: ?Sized> {
    family: &'static str,
    providers: Vec<Arc<P>>,
    secrets: Arc<dyn SecretStore>,
}

/// Copia barata (todo son `Arc`): para llevar el catálogo a una tarea asíncrona.
impl<P: ?Sized> Clone for ProviderCatalog<P> {
    fn clone(&self) -> Self {
        Self { family: self.family, providers: self.providers.clone(), secrets: self.secrets.clone() }
    }
}

pub type SttCatalog = ProviderCatalog<dyn SttProvider>;
pub type LlmCatalog = ProviderCatalog<dyn LlmProvider>;

/// Nombre con el que se guarda la API key de un proveedor en el almacén de secretos.
pub fn api_key_name(family: &str, provider_id: &str) -> String {
    format!("{family}.{provider_id}.api_key")
}

impl<P: ?Sized + Provider> ProviderCatalog<P> {
    pub fn list(&self) -> Vec<ProviderInfo> {
        self.providers.iter().map(|p| p.info()).collect()
    }

    fn find(&self, id: &str) -> Result<&Arc<P>, SetupError> {
        self.providers
            .iter()
            .find(|p| p.info().id == id)
            .ok_or_else(|| SetupError::UnknownProvider(id.to_string()))
    }

    fn key_name(&self, id: &str) -> String {
        api_key_name(self.family, id)
    }

    fn keyed(&self, id: &str) -> Result<(), SetupError> {
        if self.find(id)?.info().needs_api_key { Ok(()) } else { Err(SetupError::NoKeyNeeded(id.into())) }
    }

    pub fn save_api_key(&self, id: &str, key: &Secret) -> Result<(), SetupError> {
        self.keyed(id)?;
        if key.is_blank() {
            return Err(SetupError::EmptyApiKey);
        }
        Ok(self.secrets.set(&self.key_name(id), &Secret::new(key.expose().trim()))?)
    }

    pub fn delete_api_key(&self, id: &str) -> Result<(), SetupError> {
        self.keyed(id)?;
        Ok(self.secrets.delete(&self.key_name(id))?)
    }

    /// Modelos que ofrece el proveedor (consulta en la web con la clave guardada).
    pub async fn models(&self, id: &str) -> Result<Vec<ModelInfo>, SetupError> {
        let (provider, key) = self.prepare(id)?;
        let provider = provider.clone();
        Ok(provider.models(key.as_ref()).await?)
    }

    /// Saldo o consumo de la cuenta, si el proveedor lo permite.
    pub async fn account(&self, id: &str) -> Result<AccountInfo, SetupError> {
        let (provider, key) = self.prepare(id)?;
        let provider = provider.clone();
        Ok(provider.account(key.as_ref()).await?)
    }

    pub fn has_api_key(&self, id: &str) -> Result<bool, SetupError> {
        self.keyed(id)?;
        Ok(self.secrets.get(&self.key_name(id))?.is_some())
    }

    /// Proveedor listo para crear y su API key (si la necesita).
    fn prepare(&self, id: &str) -> Result<(&Arc<P>, Option<Secret>), SetupError> {
        let provider = self.find(id)?;
        let info = provider.info();
        if !info.available {
            return Err(SetupError::NotAvailable(info.id.into()));
        }
        if !info.needs_api_key {
            return Ok((provider, None));
        }
        let key = self.secrets.get(&self.key_name(info.id))?;
        Ok((provider, Some(key.ok_or_else(|| SetupError::MissingApiKey(info.id.into()))?)))
    }

    /// Primer proveedor (en orden de registro) con API key guardada.
    fn first_configured(&self) -> Result<&'static str, SetupError> {
        for p in &self.providers {
            let info = p.info();
            if info.available && info.needs_api_key && self.secrets.get(&self.key_name(info.id))?.is_some() {
                return Ok(info.id);
            }
        }
        Err(SetupError::NothingConfigured)
    }
}

impl SttCatalog {
    pub fn new(providers: Vec<Arc<dyn SttProvider>>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { family: "stt", providers, secrets }
    }

    /// Crea el proveedor configurado, con su API key si la necesita.
    pub fn build(&self, settings: &SttSettings) -> Result<Arc<dyn SpeechToText>, SetupError> {
        let (provider, key) = self.prepare(&settings.provider)?;
        Ok(provider.create(settings, key)?)
    }

    pub fn default_model(&self, id: &str) -> Result<&'static str, SetupError> {
        Ok(self.find(id)?.default_model())
    }
}

impl LlmCatalog {
    pub fn new(providers: Vec<Arc<dyn LlmProvider>>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { family: "llm", providers, secrets }
    }

    /// Crea el proveedor elegido o, si no hay elección, el primero con API key guardada.
    pub fn build(&self, settings: &LlmSettings) -> Result<Arc<dyn LlmClient>, SetupError> {
        let id = match &settings.provider {
            Some(id) => id.as_str(),
            None => self.first_configured()?,
        };
        let (provider, key) = self.prepare(id)?;
        Ok(provider.create(settings, key)?)
    }

    pub fn default_model(&self, id: &str) -> Result<&'static str, SetupError> {
        Ok(self.find(id)?.default_model())
    }
}

#[cfg(test)]
pub(crate) mod fakes;

#[cfg(test)]
mod tests;
