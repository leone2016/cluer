//! Linux: no hay permisos previos; en Wayland el portal pregunta en cada captura.

use cluer_domain::{
    AdapterError,
    ports::{Permission, PermissionChecker, PermissionStatus},
};

#[derive(Debug, Default)]
pub(crate) struct LinuxPermissions;

impl PermissionChecker for LinuxPermissions {
    fn platform(&self) -> &'static str {
        "linux"
    }
    fn permissions(&self) -> Vec<Permission> {
        vec![]
    }
    fn status(&self, _p: Permission) -> PermissionStatus {
        PermissionStatus::NotApplicable
    }
    fn request(&self, _p: Permission) -> Result<(), AdapterError> {
        Ok(())
    }
    fn open_settings(&self, _p: Permission) -> Result<(), AdapterError> {
        Err(AdapterError::Unsupported("en Linux no hay ajustes de privacidad que abrir".into()))
    }
}
