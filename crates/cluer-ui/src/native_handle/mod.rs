//! Extrae el identificador nativo de una `gtk::Window` para pasarlo al puerto `WindowCloak`.
//! Un archivo por plataforma.

use cluer_application::use_cases::overlay::InputShape;
use cluer_domain::ports::{RawWindow, WindowRef};
use relm4::gtk::{self, prelude::*};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub(crate) fn window_ref(window: &gtk::Window) -> WindowRef {
    let title = window.title().map(|t| t.to_string()).unwrap_or_default();
    WindowRef { title, raw: raw(window) }
}

fn raw(window: &gtk::Window) -> RawWindow {
    #[cfg(target_os = "macos")]
    return macos::raw(window);
    #[cfg(windows)]
    return windows::raw(window);
    #[cfg(target_os = "linux")]
    return linux::raw(window);
    #[allow(unreachable_code)]
    {
        let _ = window;
        RawWindow::Unknown
    }
}

/// Si la plataforma fija la zona que recibe clics como región (Linux) en vez de mirar el puntero.
pub(crate) const USES_INPUT_REGION: bool = cfg!(target_os = "linux");

/// Aplica la zona que recibe clics. `false` si esta plataforma no lo hace así.
pub(crate) fn set_input_shape(window: &gtk::Window, shape: InputShape) -> bool {
    #[cfg(target_os = "linux")]
    return linux::set_input_shape(window, shape);
    #[allow(unreachable_code)]
    {
        let _ = (window, shape);
        false
    }
}
