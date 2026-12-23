//! macOS v0: herramientas del sistema `screencapture` (captura) y `sips` (reduce a
//! `MAX_SIDE` px en JPEG). Si `sips` falla, se envía el PNG original.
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
        if !path.exists() {
            return Err(AdapterError::PermissionDenied(
                "no se generó la imagen: revisa Ajustes > Privacidad > Grabación de pantalla".into(),
            ));
        }
        let shot = shrink(&path).or_else(|| original(&path));
        let _ = std::fs::remove_file(&path);
        shot.ok_or_else(|| AdapterError::Backend("no se pudo leer la captura".into()))
    }
}

/// Reduce y pasa a JPEG con `sips`. `None` si algo falla (se usará el PNG).
fn shrink(png_path: &std::path::Path) -> Option<Screenshot> {
    let jpg = png_path.with_extension("jpg");
    let status = Command::new("/usr/bin/sips")
        .args(["-Z", &png::MAX_SIDE.to_string(), "-s", "format", "jpeg"])
        .args(["-s", "formatOptions", &png::JPEG_QUALITY.to_string()])
        .arg(png_path)
        .arg("--out")
        .arg(&jpg)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .ok()?;
    let bytes = status.success().then(|| std::fs::read(&jpg).ok()).flatten();
    let _ = std::fs::remove_file(&jpg);
    let bytes = bytes?;
    let (width, height) = png::jpeg_dimensions(&bytes)?;
    Some(Screenshot { format: ImageFormat::Jpeg, width, height, bytes, taken_at: SystemTime::now() })
}

fn original(png_path: &std::path::Path) -> Option<Screenshot> {
    let bytes = std::fs::read(png_path).ok()?;
    let (width, height) = png::dimensions(&bytes).unwrap_or((0, 0));
    Some(Screenshot { format: ImageFormat::Png, width, height, bytes, taken_at: SystemTime::now() })
}
