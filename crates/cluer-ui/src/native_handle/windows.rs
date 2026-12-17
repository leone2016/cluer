use cluer_domain::ports::RawWindow;
use relm4::gtk::{self, prelude::*};

/// HWND de la superficie GDK (sólo existe después de `realize`).
pub(crate) fn raw(window: &gtk::Window) -> RawWindow {
    window
        .surface()
        .and_then(|s| s.downcast::<gdk4_win32::Win32Surface>().ok())
        .map(|s| RawWindow::Win32(s.handle().0 as isize))
        .unwrap_or(RawWindow::Unknown)
}
