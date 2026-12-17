use cluer_domain::ports::RawWindow;
use relm4::gtk::{self, prelude::*};

/// X11 → XID. Si la superficie no es X11 asumimos Wayland.
pub(crate) fn raw(window: &gtk::Window) -> RawWindow {
    match window.surface() {
        Some(s) => match s.downcast::<gdk4_x11::X11Surface>() {
            Ok(x) => RawWindow::X11(x.xid() as u64),
            Err(_) => RawWindow::Wayland,
        },
        None => RawWindow::Unknown,
    }
}
