use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, WindowCloak, WindowRef},
};

/// Implementación vacía: para plataformas no soportadas y para tests de la UI.
#[derive(Debug, Default)]
pub struct NoopCloak;

fn no() -> Result<(), AdapterError> {
    Err(AdapterError::Unsupported("plataforma sin implementación de cloak".into()))
}

impl WindowCloak for NoopCloak {
    fn capabilities(&self) -> CloakCapabilities {
        CloakCapabilities { platform: "noop", features: vec![] }
    }
    fn set_excluded_from_capture(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        no()
    }
    fn set_always_on_top(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        no()
    }
    fn set_hidden_from_taskbar(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        no()
    }
    fn set_click_through(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        no()
    }
    fn disable_animations(&self, _: &WindowRef) -> Result<(), AdapterError> {
        no()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::ports::RawWindow;

    #[test]
    fn everything_unsupported() {
        let w = WindowRef { title: "x".into(), raw: RawWindow::Unknown };
        let c = NoopCloak;
        assert_eq!(c.capabilities().platform, "noop");
        assert!(c.set_click_through(&w, true).is_err());
        assert_eq!(c.apply_overlay_defaults(&w).len(), 4);
    }

    #[test]
    fn platform_cloak_declares_capabilities() {
        let caps = crate::platform_cloak().capabilities();
        assert!(!caps.platform.is_empty());
    }
}
