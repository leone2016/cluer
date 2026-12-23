use crate::{error::AdapterResult, model::Secret};

/// Almacén cifrado de secretos (API keys). Implementación: `cluer-secrets`
/// (Keychain en macOS, Credential Manager en Windows, Secret Service en Linux).
pub trait SecretStore: std::fmt::Debug + Send + Sync {
    /// `Ok(None)` si no hay nada guardado con esa clave.
    fn get(&self, key: &str) -> AdapterResult<Option<Secret>>;
    fn set(&self, key: &str, value: &Secret) -> AdapterResult<()>;
    /// Borrar algo que no existe no es un error.
    fn delete(&self, key: &str) -> AdapterResult<()>;
}
