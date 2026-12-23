//! Windows: Credential Manager (cifrado con DPAPI, ligado a la cuenta del usuario).

use std::sync::Arc;

use cluer_domain::AdapterError;
use keyring_core::CredentialStore;

pub(crate) fn store() -> Result<Arc<CredentialStore>, AdapterError> {
    let s: Arc<CredentialStore> =
        windows_native_keyring_store::store::Store::new().map_err(crate::map_error)?;
    Ok(s)
}
