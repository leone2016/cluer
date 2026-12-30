//! # cluer-permissions
//!
//! | SO | Micrófono | Grabación de pantalla | Audio del sistema |
//! |---|---|---|---|
//! | 🍎 macOS | `AVCaptureDevice` | `CGPreflight/RequestScreenCaptureAccess` | sin consulta pública: se pide al abrir el tap |
//! | 🪟 Windows | registro `ConsentStore\microphone` | no hace falta | no hace falta |
//! | 🐧 Linux | no hace falta | el portal de Wayland pregunta en cada captura | no hace falta |
//!
//! La lógica (estados, enlaces a Ajustes, lectura del registro) está aquí y tiene tests;
//! los archivos por SO solo llaman al sistema.

use cluer_domain::{
    AdapterError,
    ports::{Permission, PermissionChecker, PermissionStatus},
};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

/// Comprobador de permisos del sistema actual.
pub fn platform_checker() -> Box<dyn PermissionChecker> {
    #[cfg(target_os = "macos")]
    return Box::new(macos::MacPermissions);
    #[cfg(windows)]
    return Box::new(windows::WinPermissions);
    #[cfg(target_os = "linux")]
    return Box::new(linux::LinuxPermissions);
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    return Box::new(NoPermissions);
}

/// Sistema sin permisos que pedir.
#[derive(Debug, Default)]
pub struct NoPermissions;

impl PermissionChecker for NoPermissions {
    fn platform(&self) -> &'static str {
        "ninguno"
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
        Err(AdapterError::Unsupported("este sistema no tiene ajustes de privacidad".into()))
    }
}

/// `AVAuthorizationStatus` de macOS (0 sin preguntar, 1 restringido, 2 denegado, 3 concedido).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn from_av_status(raw: isize) -> PermissionStatus {
    match raw {
        0 => PermissionStatus::NotDetermined,
        1 | 2 => PermissionStatus::Denied,
        3 => PermissionStatus::Granted,
        _ => PermissionStatus::Unknown,
    }
}

/// Enlace a la sección de privacidad de Ajustes del Sistema (macOS).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn macos_settings_url(p: Permission) -> &'static str {
    match p {
        Permission::Microphone => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
        }
        // En macOS 15+ la pantalla y el audio del sistema están en la misma sección.
        Permission::ScreenRecording | Permission::SystemAudio => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        }
    }
}

/// Lee la salida de `reg query … /v Value` (Windows): `Allow` / `Deny`.
#[cfg_attr(not(windows), allow(dead_code))]
fn from_consent_value(reg_output: &str) -> PermissionStatus {
    let value = reg_output
        .lines()
        .find(|l| l.trim_start().starts_with("Value"))
        .and_then(|l| l.split_whitespace().last());
    match value {
        Some("Allow") => PermissionStatus::Granted,
        Some("Deny") => PermissionStatus::Denied,
        _ => PermissionStatus::Unknown,
    }
}

/// Abre un enlace con el programa del sistema (`open` en macOS, `explorer` en Windows).
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn open_url(program: &str, url: &str) -> Result<(), AdapterError> {
    let status = std::process::Command::new(program)
        .arg(url)
        .status()
        .map_err(|e| AdapterError::Backend(format!("no se pudo abrir Ajustes: {e}")))?;
    // `explorer` devuelve 1 aunque abra bien la ventana.
    if status.success() || program == "explorer" {
        Ok(())
    } else {
        Err(AdapterError::Backend(format!("no se pudo abrir Ajustes ({status})")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_av_status() {
        assert_eq!(from_av_status(0), PermissionStatus::NotDetermined);
        assert_eq!(from_av_status(1), PermissionStatus::Denied);
        assert_eq!(from_av_status(2), PermissionStatus::Denied);
        assert_eq!(from_av_status(3), PermissionStatus::Granted);
        assert_eq!(from_av_status(9), PermissionStatus::Unknown);
    }

    #[test]
    fn settings_urls() {
        assert!(macos_settings_url(Permission::Microphone).ends_with("Privacy_Microphone"));
        assert!(macos_settings_url(Permission::ScreenRecording).ends_with("Privacy_ScreenCapture"));
        assert_eq!(
            macos_settings_url(Permission::SystemAudio),
            macos_settings_url(Permission::ScreenRecording)
        );
    }

    #[test]
    fn parses_windows_consent() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\...\\microphone\r\n    Value    REG_SZ    Allow\r\n";
        assert_eq!(from_consent_value(out), PermissionStatus::Granted);
        assert_eq!(from_consent_value("    Value    REG_SZ    Deny"), PermissionStatus::Denied);
        assert_eq!(from_consent_value("ERROR: no existe"), PermissionStatus::Unknown);
    }

    #[test]
    fn open_url_reports_failures() {
        assert!(open_url("/nonexistent/program", "x").is_err());
        assert!(open_url("false", "x").is_err());
        assert!(open_url("true", "x").is_ok());
    }

    #[test]
    fn no_permissions_checker() {
        let c = NoPermissions;
        assert_eq!(c.platform(), "ninguno");
        assert_eq!(c.permissions(), [] as [cluer_domain::ports::Permission; 0]);
        assert_eq!(c.status(Permission::Microphone), PermissionStatus::NotApplicable);
        assert!(c.request(Permission::Microphone).is_ok());
        assert!(c.open_settings(Permission::Microphone).is_err());
        assert_ne!(platform_checker().platform(), "");
    }
}
