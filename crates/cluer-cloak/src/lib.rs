//! # cluer-cloak
//!
//! Implementaciones del puerto `WindowCloak`, **una por plataforma y en archivos separados**
//! para poder trabajar y probar cada instalación de forma independiente:
//!
//! | Plataforma      | Módulo          | Exclusión de captura | Estado |
//! |-----------------|-----------------|----------------------|--------|
//! | macOS           | `macos.rs`      | `NSWindow.sharingType = .none` | Implementado (etapa 1) |
//! | Windows 10 2004+| `windows.rs`    | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | Implementado, sin compilar en Windows aún |
//! | Linux X11       | `linux/x11.rs`  | No existe API → no soportado | Overlay parcial |
//! | Linux Wayland   | `linux/wayland.rs` | Depende del compositor → no soportado | Overlay vía layer-shell en la UI |
//!
//! `platform_cloak()` devuelve la implementación correcta para el SO de compilación.

use cluer_domain::ports::WindowCloak;

mod noop;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub use noop::NoopCloak;

pub fn platform_cloak() -> Box<dyn WindowCloak> {
    #[cfg(target_os = "macos")]
    return Box::new(macos::MacCloak);
    #[cfg(windows)]
    return Box::new(windows::WinCloak);
    #[cfg(target_os = "linux")]
    return Box::new(linux::LinuxCloak::default());
    #[allow(unreachable_code)]
    Box::new(NoopCloak)
}
