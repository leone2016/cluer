use cluer_application::use_cases::overlay::InputShape;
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

/// Fija qué parte de la superficie recibe clics (X11 y Wayland): el resto los deja pasar.
pub(crate) fn set_input_shape(window: &gtk::Window, shape: InputShape) -> bool {
    let Some(surface) = window.surface() else { return false };
    let region = match shape {
        InputShape::Nothing => gtk::cairo::Region::create(),
        InputShape::Everything => gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(
            0,
            0,
            surface.width(),
            surface.height(),
        )),
        InputShape::Only { x, y, width, height } => {
            gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(x, y, width, height))
        }
    };
    surface.set_input_region(&region);
    true
}
