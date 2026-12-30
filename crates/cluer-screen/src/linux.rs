//! Linux (pendiente, etapa 3). Separado por servidor gráfico:
//! - X11: `xcap` / `XShm`, sin diálogo.
//! - Wayland: portal `org.freedesktop.portal.Screenshot` (crate `ashpd`); el usuario confirma
//!   la primera vez. **Ojo:** en Linux el overlay SÍ aparecerá en la captura (no hay exclusión),
//!   así que hay que ocultarlo un instante antes de capturar.

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, Screenshot},
    ports::ScreenCapturer,
};

#[derive(Debug)]
pub(crate) enum LinuxCapturer {
    X11,
    Wayland,
}

impl LinuxCapturer {
    pub(crate) fn detect() -> Self {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() { Self::Wayland } else { Self::X11 }
    }
}

impl ScreenCapturer for LinuxCapturer {
    fn backend_name(&self) -> &'static str {
        match self {
            Self::X11 => "linux-x11-pending",
            Self::Wayland => "linux-wayland-portal-pending",
        }
    }
    fn capture(&self, _: &CaptureTarget) -> Result<Screenshot, AdapterError> {
        Err(AdapterError::NotImplemented("captura en Linux (etapa 3)"))
    }
}
