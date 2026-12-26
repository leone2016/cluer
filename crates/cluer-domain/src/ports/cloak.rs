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

/// Rectángulo en coordenadas de la ventana (puntos, origen arriba a la izquierda).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn contains(&self, (px, py): (f64, f64)) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.width && py < self.y + self.height
    }

    /// `true` si cubre entera la zona `other` (p. ej. una ventana que tapa todo su monitor: pantalla completa).
    pub fn covers(&self, other: &Area) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }

    /// El mismo rectángulo desplazado `(dx, dy)` sin salirse de `bounds`
    /// (si no cabe, queda pegado al borde de arriba a la izquierda).
    #[must_use]
    pub fn moved_within(&self, (dx, dy): (f64, f64), bounds: &Area) -> Area {
        let clamp = |v: f64, lo: f64, size: f64, room: f64| v.min(lo + room - size).max(lo);
        Area {
            x: clamp(self.x + dx, bounds.x, self.width, bounds.width),
            y: clamp(self.y + dy, bounds.y, self.height, bounds.height),
            ..*self
        }
    }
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

    /// Posición del puntero en coordenadas de la ventana, aunque los clics la atraviesen.
    /// `None` si la plataforma no lo permite: entonces la parte transparente no deja pasar clics.
    fn pointer_position(&self, _w: &WindowRef) -> Option<(f64, f64)> {
        None
    }

    /// Mueve la ventana `(dx, dy)` píxeles (y hacia abajo) sin sacarla de su pantalla.
    fn move_by(&self, _w: &WindowRef, _delta: (f64, f64)) -> AdapterResult<()> {
        Err(crate::AdapterError::Unsupported(
            "mover la ventana con el teclado no está disponible aquí".into(),
        ))
    }

    /// Comprueba que el overlay sigue por encima de todo (nivel, Spaces, pantalla completa) y lo
    /// vuelve a aplicar si el sistema o el toolkit lo cambiaron. Devuelve qué hubo que arreglar.
    fn reassert_overlay(&self, _w: &WindowRef) -> AdapterResult<Option<String>> {
        Ok(None)
    }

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
    #[test]
    fn covers_means_the_whole_area() {
        let screen = super::Area { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
        assert!(screen.covers(&screen));
        assert!(super::Area { x: -8.0, y: -8.0, width: 1936.0, height: 1096.0 }.covers(&screen));
        assert!(!super::Area { x: 0.0, y: 40.0, width: 1920.0, height: 1040.0 }.covers(&screen));
    }

    #[test]
    fn area_contains_its_inside_only() {
        let a = Area { x: 30.0, y: 0.0, width: 720.0, height: 300.0 };
        assert!(a.contains((30.0, 0.0)));
        assert!(a.contains((400.0, 299.9)));
        assert!(!a.contains((750.0, 10.0)));
        assert!(!a.contains((400.0, 300.0)));
        assert!(!a.contains((29.0, 10.0)));
    }

    #[test]
    fn moving_stays_on_screen() {
        let screen = Area { x: 0.0, y: 25.0, width: 1000.0, height: 800.0 };
        let win = Area { x: 100.0, y: 100.0, width: 400.0, height: 300.0 };
        assert_eq!(win.moved_within((50.0, -20.0), &screen), Area { x: 150.0, y: 80.0, ..win });
        assert_eq!(win.moved_within((-500.0, -500.0), &screen), Area { x: 0.0, y: 25.0, ..win });
        assert_eq!(win.moved_within((900.0, 900.0), &screen), Area { x: 600.0, y: 525.0, ..win });
        let huge = Area { x: 10.0, y: 30.0, width: 2000.0, height: 300.0 };
        assert_eq!(huge.moved_within((40.0, 0.0), &screen), Area { x: 0.0, ..huge });
    }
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
        assert!(matches!(OnlyTop.move_by(&w, (1.0, 0.0)), Err(AdapterError::Unsupported(_))));
        assert_eq!(OnlyTop.pointer_position(&w), None);
        assert!(matches!(OnlyTop.reassert_overlay(&w), Ok(None)));
        let errs = OnlyTop.apply_overlay_defaults(&w);
        let failed: Vec<_> = errs.iter().map(|(f, _)| *f).collect();
        assert_eq!(
            failed,
            vec![CloakFeature::ExcludeFromCapture, CloakFeature::HideFromTaskbar, CloakFeature::NoAnimations]
        );
    }
}
