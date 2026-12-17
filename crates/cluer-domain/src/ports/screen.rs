use crate::{
    error::AdapterResult,
    model::{CaptureTarget, Screenshot},
};

/// Captura de pantalla. Implementaciones en `cluer-screen::{macos, windows, linux}`.
pub trait ScreenCapturer: std::fmt::Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;
    fn capture(&self, target: &CaptureTarget) -> AdapterResult<Screenshot>;
}
