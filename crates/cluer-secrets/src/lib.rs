//! # cluer-secrets
//!
//! Guarda las API keys **cifradas por el sistema operativo**, no en archivos de Cluer:
//!
//! | Plataforma | Almacén | Archivo |
//! |---|---|---|
//! | macOS   | Keychain (llavero de la sesión) | `macos.rs` |
//! | Windows | Credential Manager (`DPAPI`) | `windows.rs` |
//! | Linux   | Secret Service (GNOME Keyring, `KWallet`) | `linux.rs` |
//!
//! Los tests usan el almacén en memoria de `keyring-core`, con el mismo código de producción.

use std::sync::Arc;

use cluer_domain::{AdapterError, model::Secret, ports::SecretStore};
use keyring_core::{CredentialStore, Entry, Error};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Nombre del servicio con el que aparecen las claves en el llavero.
pub const SERVICE: &str = "app.cluer.Cluer";

pub struct KeyringSecretStore {
    store: Arc<CredentialStore>,
    service: String,
}

impl std::fmt::Debug for KeyringSecretStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringSecretStore").field("service", &self.service).finish_non_exhaustive()
    }
}

impl KeyringSecretStore {
    /// Llavero del sistema operativo actual.
    pub fn platform() -> Result<Self, AdapterError> {
        Ok(Self::with_store(platform_store()?, SERVICE))
    }

    /// Para tests o almacenes alternativos.
    pub fn with_store(store: Arc<CredentialStore>, service: &str) -> Self {
        Self { store, service: service.into() }
    }

    fn entry(&self, key: &str) -> Result<Entry, AdapterError> {
        if key.trim().is_empty() {
            return Err(AdapterError::Backend("el nombre del secreto está vacío".into()));
        }
        Entry::new_in_store(&self.store, &self.service, key).map_err(map_error)
    }
}

fn platform_store() -> Result<Arc<CredentialStore>, AdapterError> {
    #[cfg(target_os = "macos")]
    return macos::store();
    #[cfg(windows)]
    return windows::store();
    #[cfg(target_os = "linux")]
    return linux::store();
    #[allow(unreachable_code)]
    Err(AdapterError::Unsupported("no hay llavero del sistema en esta plataforma".into()))
}

pub(crate) fn map_error(e: Error) -> AdapterError {
    match e {
        Error::NoStorageAccess(inner) => {
            AdapterError::PermissionDenied(format!("no se pudo acceder al llavero del sistema: {inner}"))
        }
        Error::NoDefaultStore => AdapterError::Unsupported("no hay llavero del sistema disponible".into()),
        other => AdapterError::Backend(format!("llavero del sistema: {other}")),
    }
}

impl SecretStore for KeyringSecretStore {
    fn get(&self, key: &str) -> Result<Option<Secret>, AdapterError> {
        match self.entry(key)?.get_password() {
            Ok(v) => Ok(Some(Secret::new(v))),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(map_error(e)),
        }
    }

    fn set(&self, key: &str, value: &Secret) -> Result<(), AdapterError> {
        self.entry(key)?.set_password(value.expose()).map_err(map_error)
    }

    fn delete(&self, key: &str) -> Result<(), AdapterError> {
        match self.entry(key)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(e) => Err(map_error(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use keyring_core::mock;

    use super::*;

    fn store() -> KeyringSecretStore {
        KeyringSecretStore::with_store(mock::Store::new().unwrap(), "cluer-test")
    }

    #[test]
    fn set_get_delete_roundtrip() {
        let s = store();
        assert!(s.get("stt.soniox.api_key").unwrap().is_none());
        s.set("stt.soniox.api_key", &Secret::new("sk-1")).unwrap();
        assert_eq!(s.get("stt.soniox.api_key").unwrap().unwrap().expose(), "sk-1");
        s.set("stt.soniox.api_key", &Secret::new("sk-2")).unwrap();
        assert_eq!(s.get("stt.soniox.api_key").unwrap().unwrap().expose(), "sk-2");
        s.delete("stt.soniox.api_key").unwrap();
        s.delete("stt.soniox.api_key").unwrap();
        assert!(s.get("stt.soniox.api_key").unwrap().is_none());
        assert!(format!("{s:?}").contains("cluer-test"));
    }

    #[test]
    fn errors_are_translated() {
        assert!(matches!(map_error(Error::NoDefaultStore), AdapterError::Unsupported(_)));
        assert!(matches!(map_error(Error::NoStorageAccess("x".into())), AdapterError::PermissionDenied(_)));
        assert!(matches!(map_error(Error::NoEntry), AdapterError::Backend(_)));
        assert!(store().entry("").is_err(), "una clave vacía no es válida");
    }
}
