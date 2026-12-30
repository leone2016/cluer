//! # cluer-screen
//!
//! | Plataforma | v0 (ahora) | Objetivo |
//! |---|---|---|
//! | macOS   | `screencapture -x` (respeta `sharingType = none`, así que el overlay no sale) | ScreenCaptureKit (`SCScreenshotManager`) |
//! | Windows | pendiente | Windows.Graphics.Capture o crate `xcap` |
//! | Linux X11 | pendiente | `xcap` (XGetImage / XShm) |
//! | Linux Wayland | pendiente | xdg-desktop-portal `Screenshot` (crate `ashpd`): pide confirmación al usuario |

use std::sync::Arc;

use cluer_domain::ports::ScreenCapturer;

// Solo lo usa macOS (`screencapture` da JPEG/PNG); los tests lo cubren en todos los sistemas.
#[cfg_attr(not(target_os = "macos"), allow(dead_code, reason = "solo lo usa macos.rs"))]
mod png;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub fn platform_capturer() -> Arc<dyn ScreenCapturer> {
    #[cfg(target_os = "macos")]
    return Arc::new(macos::ScreencaptureCli);
    #[cfg(windows)]
    return Arc::new(windows::WinCapturer);
    #[cfg(target_os = "linux")]
    return Arc::new(linux::LinuxCapturer::detect());
}

#[cfg(test)]
mod tests {
    #[test]
    fn platform_capturer_has_backend() {
        assert_ne!(super::platform_capturer().backend_name(), "");
    }
}
