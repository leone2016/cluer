//! macOS: Keychain de la sesión del usuario.

use std::sync::Arc;

use cluer_domain::AdapterError;
use keyring_core::CredentialStore;

pub(crate) fn store() -> Result<Arc<CredentialStore>, AdapterError> {
    let s: Arc<CredentialStore> =
        apple_native_keyring_store::keychain::Store::new().map_err(crate::map_error)?;
    Ok(s)
}
