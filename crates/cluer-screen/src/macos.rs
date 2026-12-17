//! macOS v0: herramienta del sistema `screencapture`.
//! Requiere el permiso "Grabación de pantalla" para el proceso padre (Terminal en desarrollo,
//! Cluer.app cuando esté empaquetada).

use std::{process::Command, time::SystemTime};

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, ImageFormat, Screenshot},
    ports::ScreenCapturer,
};

use crate::png;

#[derive(Debug)]
pub(crate) struct ScreencaptureCli;

impl ScreenCapturer for ScreencaptureCli {
    fn backend_name(&self) -> &'static str {
        "macos-screencapture-cli"
    }

    fn capture(&self, target: &CaptureTarget) -> Result<Screenshot, AdapterError> {
        let path = std::env::temp_dir().join(format!("cluer-shot-{}.png", std::process::id()));
        let mut cmd = Command::new("/usr/sbin/screencapture");
        cmd.args(["-x", "-t", "png"]); // -x: sin sonido
        match target {
            // TODO(etapa 3): pantalla bajo el cursor. Por ahora, la principal.
            CaptureTarget::ActiveDisplay => cmd.arg("-m"),
            CaptureTarget::Display(n) => cmd.args(["-D", &(n + 1).to_string()]),
        };
        let status = cmd.arg(&path).status().map_err(|e| AdapterError::Backend(e.to_string()))?;
        if !status.success() {
            return Err(AdapterError::Backend(format!("screencapture terminó con {status}")));
        }
        let bytes = std::fs::read(&path).map_err(|_| {
            AdapterError::PermissionDenied(
                "no se generó la imagen: revisa Ajustes > Privacidad > Grabación de pantalla".into(),
            )
        })?;
        let _ = std::fs::remove_file(&path);
        let (width, height) = png::dimensions(&bytes).unwrap_or((0, 0));
        Ok(Screenshot { format: ImageFormat::Png, width, height, bytes, taken_at: SystemTime::now() })
    }
}
