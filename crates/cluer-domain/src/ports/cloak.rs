//! Puerto de "ocultación": que la ventana overlay sea visible para el usuario
//! pero **no** aparezca en capturas / screen share, y que se comporte como overlay
//! (siempre encima, sin icono en barra de tareas, click-through).

use crate::error::AdapterResult;

/// Identificador nativo de la ventana, extraído por la UI (GTK) según plataforma.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawWindow {
    /// macOS: no hace falta handle; el adaptador localiza la `NSWindow` por título.
    AppKitByTitle,
    /// Windows: `HWND`.
    Win32(isize),
    /// Linux X11: `XID`.
    X11(u64),
    /// Linux Wayland: no existe handle utilizable para estas operaciones.
    Wayland,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowRef {
    pub title: String,
    pub raw: RawWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloakFeature {
    /// Excluir de capturas / screen share.
    ExcludeFromCapture,
    /// Siempre encima, incluso sobre apps a pantalla completa.
    AlwaysOnTop,
    /// Sin icono en Dock / barra de tareas.
    HideFromTaskbar,
    /// Los clics atraviesan la ventana.
    ClickThrough,
    /// Sin animaciones de mostrar/ocultar.
    NoAnimations,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Support {
    Full,
    /// Funciona con matices (se explica el porqué).
    Partial(String),
    Unsupported(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloakCapabilities {
    pub platform: &'static str,
    pub features: Vec<(CloakFeature, Support)>,
}

impl CloakCapabilities {
    pub fn support(&self, f: CloakFeature) -> Support {
        self.features
            .iter()
            .find(|(k, _)| *k == f)
            .map_or_else(|| Support::Unsupported("no declarado".into()), |(_, s)| s.clone())
    }
}

/// Implementaciones (una por plataforma, separadas):
/// - `cluer-cloak::macos`   → `NSWindow.sharingType = .none`, nivel, collectionBehavior…
/// - `cluer-cloak::windows` → `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`, `WS_EX_*`
/// - `cluer-cloak::linux::x11` / `linux::wayland` → soporte parcial (ver capacidades)
pub trait WindowCloak: std::fmt::Debug + Send + Sync {
    fn capabilities(&self) -> CloakCapabilities;
    fn set_excluded_from_capture(&self, w: &WindowRef, on: bool) -> AdapterResult<()>;
    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> AdapterResult<()>;
    fn set_hidden_from_taskbar(&self, w: &WindowRef, on: bool) -> AdapterResult<()>;
    fn set_click_through(&self, w: &WindowRef, on: bool) -> AdapterResult<()>;
    fn disable_animations(&self, w: &WindowRef) -> AdapterResult<()>;

    /// Aplica todo lo soportado. Devuelve los errores por función sin abortar.
    fn apply_overlay_defaults(&self, w: &WindowRef) -> Vec<(CloakFeature, crate::AdapterError)> {
        let mut errs = vec![];
        let mut run = |f: CloakFeature, r: AdapterResult<()>| {
            if let Err(e) = r {
                errs.push((f, e));
            }
        };
        run(CloakFeature::ExcludeFromCapture, self.set_excluded_from_capture(w, true));
        run(CloakFeature::AlwaysOnTop, self.set_always_on_top(w, true));
        run(CloakFeature::HideFromTaskbar, self.set_hidden_from_taskbar(w, true));
        run(CloakFeature::NoAnimations, self.disable_animations(w));
        errs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AdapterError;

    /// Fake: sólo soporta always-on-top.
    #[derive(Debug)]
    struct OnlyTop;

    fn unsupported() -> AdapterResult<()> {
        Err(AdapterError::Unsupported("x".into()))
    }

    impl WindowCloak for OnlyTop {
        fn capabilities(&self) -> CloakCapabilities {
            CloakCapabilities { platform: "fake", features: vec![(CloakFeature::AlwaysOnTop, Support::Full)] }
        }
        fn set_excluded_from_capture(&self, _: &WindowRef, _: bool) -> AdapterResult<()> {
            unsupported()
        }
        fn set_always_on_top(&self, _: &WindowRef, _: bool) -> AdapterResult<()> {
            Ok(())
        }
        fn set_hidden_from_taskbar(&self, _: &WindowRef, _: bool) -> AdapterResult<()> {
            unsupported()
        }
        fn set_click_through(&self, _: &WindowRef, _: bool) -> AdapterResult<()> {
            unsupported()
        }
        fn disable_animations(&self, _: &WindowRef) -> AdapterResult<()> {
            unsupported()
        }
    }

    #[test]
    fn support_lookup_defaults_to_unsupported() {
        let caps = OnlyTop.capabilities();
        assert_eq!(caps.support(CloakFeature::AlwaysOnTop), Support::Full);
        assert!(matches!(caps.support(CloakFeature::ClickThrough), Support::Unsupported(_)));
    }

    #[test]
    fn apply_defaults_collects_errors_without_aborting() {
        let w = WindowRef { title: "t".into(), raw: RawWindow::Unknown };
        let errs = OnlyTop.apply_overlay_defaults(&w);
        let failed: Vec<_> = errs.iter().map(|(f, _)| *f).collect();
        assert_eq!(
            failed,
            vec![CloakFeature::ExcludeFromCapture, CloakFeature::HideFromTaskbar, CloakFeature::NoAnimations]
        );
    }
}
