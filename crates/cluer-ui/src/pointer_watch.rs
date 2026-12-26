//! La ventana del overlay es más grande que la tarjeta. Este vigilante mira dónde está el
//! puntero y deja pasar los clics a las apps de debajo cuando está sobre la parte
//! transparente (macOS, Windows). En Linux (X11 y Wayland) no se mira el puntero: se fija la
//! región de entrada de la superficie a la tarjeta. La regla está en `cluer-application::overlay`;
//! aquí solo se aplica.

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use cluer_application::use_cases::overlay::{
    InputShape, POINTER_POLL_MS, PRESENCE_POLL_MS, ignore_clicks, input_shape,
};
use cluer_domain::ports::{Area, WindowCloak};
use relm4::gtk::{self, glib, prelude::*};

use crate::native_handle;

/// Estado compartido entre el vigilante y el botón/atajo de click-through.
#[derive(Debug, Clone, Default)]
pub(crate) struct ClickPass {
    /// Click-through activado a mano (botón o ⌘⇧Espacio).
    pub(crate) user: Rc<Cell<bool>>,
    /// Lo que está aplicado ahora en la ventana nativa.
    pub(crate) applied: Rc<Cell<bool>>,
}

fn card_area(frame: &gtk::Box, window: &gtk::Window) -> Option<Area> {
    let r = frame.compute_bounds(window)?;
    Some(Area { x: r.x().into(), y: r.y().into(), width: r.width().into(), height: r.height().into() })
}

/// Arranca el vigilante; dura lo que dure la ventana.
pub(crate) fn watch(window: &gtk::Window, frame: &gtk::Box, cloak: Arc<dyn WindowCloak>, pass: &ClickPass) {
    let (window, frame, pass) = (window.clone(), frame.clone(), pass.clone());
    // Última región aplicada (Linux), para no repetirla en cada vuelta.
    let shaped = Cell::new(None::<InputShape>);
    glib::timeout_add_local(Duration::from_millis(POINTER_POLL_MS), move || {
        if !window.is_visible() {
            shaped.set(None);
            return glib::ControlFlow::Continue;
        }
        if native_handle::USES_INPUT_REGION {
            let shape = input_shape(card_area(&frame, &window), pass.user.get());
            if shaped.get() != Some(shape) && native_handle::set_input_shape(&window, shape) {
                shaped.set(Some(shape));
                pass.applied.set(shape == InputShape::Nothing);
            }
            return glib::ControlFlow::Continue;
        }
        let wref = native_handle::window_ref(&window);
        let want = ignore_clicks(cloak.pointer_position(&wref), card_area(&frame, &window), pass.user.get());
        if want != pass.applied.get() && cloak.set_click_through(&wref, want).is_ok() {
            pass.applied.set(want);
        }
        glib::ControlFlow::Continue
    });
}

/// Vigila que el overlay siga encima de todo (otra app a pantalla completa, cambios de Space o
/// del toolkit) y lo vuelve a aplicar; deja en el registro qué tuvo que arreglar.
pub(crate) fn keep_on_top(window: &gtk::Window, cloak: Arc<dyn WindowCloak>) {
    let window = window.clone();
    // Lo último anotado, para no repetir la misma línea cada medio segundo.
    let last = std::cell::RefCell::new(None::<String>);
    glib::timeout_add_local(Duration::from_millis(PRESENCE_POLL_MS), move || {
        if window.is_visible() {
            let now = match cloak.reassert_overlay(&native_handle::window_ref(&window)) {
                Ok(fixed) => fixed,
                Err(e) => Some(format!("no se pudo comprobar: {e}")),
            };
            if now != *last.borrow() {
                if let Some(fixed) = &now {
                    tracing::info!(%fixed, "overlay vuelto a poner encima");
                }
                last.replace(now);
            }
        }
        glib::ControlFlow::Continue
    });
}
