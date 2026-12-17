//! Extrae el identificador nativo de una `gtk::Window` para pasarlo al puerto `WindowCloak`.
//! Un archivo por plataforma.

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
