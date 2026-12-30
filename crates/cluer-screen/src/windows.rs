//! Windows (pendiente, etapa 3): `Windows.Graphics.Capture` (respeta `WDA_EXCLUDEFROMCAPTURE`)
//! o crate `xcap` como primera versión.

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, Screenshot},
    ports::ScreenCapturer,
};

#[derive(Debug)]
pub(crate) struct WinCapturer;

impl ScreenCapturer for WinCapturer {
    fn backend_name(&self) -> &'static str {
        "windows-pending"
    }
    fn capture(&self, _: &CaptureTarget) -> Result<Screenshot, AdapterError> {
        Err(AdapterError::NotImplemented("captura en Windows (etapa 3)"))
    }
}
