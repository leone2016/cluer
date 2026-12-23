//! Windows: solo el micrófono tiene permiso de privacidad para apps de escritorio.

use cluer_domain::{
    AdapterError,
    ports::{Permission, PermissionChecker, PermissionStatus},
};

use crate::{from_consent_value, open_url};

const CONSENT_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

#[derive(Debug, Default)]
pub(crate) struct WinPermissions;

impl PermissionChecker for WinPermissions {
    fn platform(&self) -> &'static str {
        "windows"
    }

    fn permissions(&self) -> Vec<Permission> {
        vec![Permission::Microphone]
    }

    fn status(&self, p: Permission) -> PermissionStatus {
        if p != Permission::Microphone {
            return PermissionStatus::NotApplicable;
        }
        match std::process::Command::new("reg").args(["query", CONSENT_KEY, "/v", "Value"]).output() {
            Ok(out) => from_consent_value(&String::from_utf8_lossy(&out.stdout)),
            Err(_) => PermissionStatus::Unknown,
        }
    }

    /// Windows no muestra aviso para apps de escritorio: se activa en Ajustes.
    fn request(&self, p: Permission) -> Result<(), AdapterError> {
        self.open_settings(p)
    }

    fn open_settings(&self, _p: Permission) -> Result<(), AdapterError> {
        open_url("explorer", "ms-settings:privacy-microphone")
    }
}
