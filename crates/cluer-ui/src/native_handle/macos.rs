use cluer_domain::ports::RawWindow;
use relm4::gtk;

/// En macOS el adaptador localiza la `NSWindow` por título: no hace falta puntero.
pub(crate) fn raw(_window: &gtk::Window) -> RawWindow {
    RawWindow::AppKitByTitle
}
