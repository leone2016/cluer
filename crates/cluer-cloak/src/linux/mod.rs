//! Linux: el comportamiento depende del servidor gráfico, así que se separa en
//! `x11.rs` y `wayland.rs`. La UI indica cuál es mediante `RawWindow::{X11, Wayland}`.
//!
//! **Limitación importante:** en Linux no existe una API estándar para excluir una ventana
//! de las capturas. En X11 cualquier cliente puede leer el framebuffer; en Wayland la captura
//! pasa por `xdg-desktop-portal` + `PipeWire` y la decide el compositor.

mod wayland;
mod x11;

use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, RawWindow, WindowCloak, WindowRef},
};

#[derive(Debug, Default)]
pub(crate) struct LinuxCloak {
    x11: x11::X11Cloak,
    wayland: wayland::WaylandCloak,
}

impl LinuxCloak {
    fn pick(&self, w: &WindowRef) -> &dyn WindowCloak {
        match w.raw {
            RawWindow::X11(_) => &self.x11,
            _ => &self.wayland,
        }
    }
}

impl WindowCloak for LinuxCloak {
    fn capabilities(&self) -> CloakCapabilities {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            self.wayland.capabilities()
        } else {
            self.x11.capabilities()
        }
    }
    fn set_excluded_from_capture(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        self.pick(w).set_excluded_from_capture(w, on)
    }
    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        self.pick(w).set_always_on_top(w, on)
    }
    fn set_hidden_from_taskbar(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        self.pick(w).set_hidden_from_taskbar(w, on)
    }
    fn set_click_through(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        self.pick(w).set_click_through(w, on)
    }
    fn disable_animations(&self, w: &WindowRef) -> Result<(), AdapterError> {
        self.pick(w).disable_animations(w)
    }
    fn move_by(&self, w: &WindowRef, delta: (f64, f64)) -> Result<(), AdapterError> {
        self.pick(w).move_by(w, delta)
    }
    fn reassert_overlay(&self, w: &WindowRef) -> Result<Option<String>, AdapterError> {
        self.pick(w).reassert_overlay(w)
    }
}
