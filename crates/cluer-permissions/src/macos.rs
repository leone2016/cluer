//! macOS: micrófono con `AVCaptureDevice`, pantalla con `CoreGraphics`.
//! El permiso queda a nombre de la app que lo pide (en desarrollo, la terminal).

use block2::RcBlock;
use cluer_domain::{
    AdapterError,
    ports::{Permission, PermissionChecker, PermissionStatus},
};
use objc2::runtime::Bool;
use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio};

use crate::{from_av_status, macos_settings_url, open_url};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[derive(Debug, Default)]
pub(crate) struct MacPermissions;

fn microphone_status() -> PermissionStatus {
    // SAFETY: constante de AVFoundation enlazada estáticamente; puede faltar en sistemas antiguos.
    let Some(media) = (unsafe { AVMediaTypeAudio }) else { return PermissionStatus::Unknown };
    // SAFETY: método de clase sin estado; se puede llamar desde cualquier hilo.
    from_av_status(unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) }.0)
}

fn request_microphone() {
    // SAFETY: igual que arriba.
    let Some(media) = (unsafe { AVMediaTypeAudio }) else { return };
    let done = RcBlock::new(|granted: Bool| {
        tracing::info!(concedido = granted.as_bool(), "respuesta al permiso de micrófono");
    });
    // SAFETY: AVFoundation copia el bloque y lo llama una vez cuando la persona responde.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &done) };
}

impl PermissionChecker for MacPermissions {
    fn platform(&self) -> &'static str {
        "macos"
    }

    fn permissions(&self) -> Vec<Permission> {
        vec![Permission::Microphone, Permission::SystemAudio, Permission::ScreenRecording]
    }

    fn status(&self, p: Permission) -> PermissionStatus {
        match p {
            Permission::Microphone => microphone_status(),
            Permission::ScreenRecording => {
                // SAFETY: función de CoreGraphics sin argumentos ni efectos.
                if unsafe { CGPreflightScreenCaptureAccess() } {
                    PermissionStatus::Granted
                } else {
                    PermissionStatus::Denied
                }
            }
            Permission::SystemAudio => PermissionStatus::Unknown,
        }
    }

    fn request(&self, p: Permission) -> Result<(), AdapterError> {
        match p {
            Permission::Microphone => request_microphone(),
            Permission::ScreenRecording => {
                // SAFETY: muestra el aviso del sistema una sola vez; luego solo devuelve el estado.
                let _ = unsafe { CGRequestScreenCaptureAccess() };
            }
            // Se pide al abrir el tap de audio al iniciar la sesión.
            Permission::SystemAudio => {}
        }
        Ok(())
    }

    fn open_settings(&self, p: Permission) -> Result<(), AdapterError> {
        open_url("open", macos_settings_url(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Solo consulta (no muestra avisos ni abre Ajustes).
    #[test]
    fn reads_real_statuses_without_prompting() {
        let m = MacPermissions;
        assert_eq!(m.platform(), "macos");
        assert_eq!(m.permissions().len(), 3);
        assert_eq!(m.status(Permission::SystemAudio), PermissionStatus::Unknown);
        assert!(m.request(Permission::SystemAudio).is_ok());
        let _ = (m.status(Permission::Microphone), m.status(Permission::ScreenRecording));
    }
}
