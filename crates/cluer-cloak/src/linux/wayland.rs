//! Linux Wayland. Por diseño de Wayland, un cliente no puede posicionarse por encima
//! de otros ni ocultarse de capturas. Alternativas (se aplican en la UI, no aquí):
//! - **Overlay siempre encima:** `gtk4-layer-shell` (protocolo `wlr-layer-shell`):
//!   funciona en KDE Plasma, Sway, Hyprland, etc. **No** en GNOME/Mutter.
//! - **Click-through:** región de input vacía en la `gdk::Surface` (GTK lo soporta).
//! - **Exclusión de captura:** no hay protocolo estándar. Pendiente de investigar por compositor.

use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, CloakFeature, Support, WindowCloak, WindowRef},
};

#[derive(Debug, Default)]
pub(crate) struct WaylandCloak;

fn unsupported(why: &str) -> Result<(), AdapterError> {
    Err(AdapterError::Unsupported(why.into()))
}

impl WindowCloak for WaylandCloak {
    fn capabilities(&self) -> CloakCapabilities {
        CloakCapabilities {
            platform: "linux-wayland",
            features: vec![
                (
                    CloakFeature::ExcludeFromCapture,
                    Support::Unsupported("sin protocolo estándar en Wayland".into()),
                ),
                (
                    CloakFeature::AlwaysOnTop,
                    Support::Partial("vía gtk4-layer-shell en la UI; no en GNOME".into()),
                ),
                (
                    CloakFeature::HideFromTaskbar,
                    Support::Partial("las superficies layer-shell no aparecen en la barra".into()),
                ),
                (CloakFeature::ClickThrough, Support::Partial("región de input vacía en la UI".into())),
                (CloakFeature::NoAnimations, Support::Unsupported("lo decide el compositor".into())),
            ],
        }
    }
    fn set_excluded_from_capture(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        unsupported("Wayland no permite excluir ventanas de la captura")
    }
    fn set_always_on_top(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        unsupported("usar gtk4-layer-shell desde cluer-ui (feature `layer-shell`)")
    }
    fn set_hidden_from_taskbar(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        unsupported("usar gtk4-layer-shell desde cluer-ui (feature `layer-shell`)")
    }
    fn set_click_through(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        unsupported("aplicar región de input vacía en la gdk::Surface desde cluer-ui")
    }
    fn disable_animations(&self, _: &WindowRef) -> Result<(), AdapterError> {
        unsupported("las animaciones las controla el compositor")
    }
}
