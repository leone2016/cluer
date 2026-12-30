//! Linux: Secret Service por D-Bus (GNOME Keyring, `KWallet`…).
//! Si no hay ninguno en marcha (servidores sin escritorio), Cluer no guarda la clave en claro:
//! devuelve un error para que la persona instale o active un llavero.

use std::sync::Arc;

use cluer_domain::AdapterError;
use keyring_core::CredentialStore;

pub(crate) fn store() -> Result<Arc<CredentialStore>, AdapterError> {
    let s: Arc<CredentialStore> =
        zbus_secret_service_keyring_store::store::Store::new().map_err(crate::map_error)?;
    Ok(s)
}
