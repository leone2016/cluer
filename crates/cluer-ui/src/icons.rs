//! Íconos propios en SVG (trazo blanco, cuadrícula de 24). Se dibujan al doble de tamaño
//! y GTK los reduce, para que se vean nítidos en pantallas Retina.

use relm4::gtk::{self, gdk, glib, prelude::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Logo,
    Send,
    Screen,
    ScreenOff,
    Incognito,
    Eye,
    Grid,
    Wave,
    Stop,
    ArrowDown,
    ArrowUp,
    ArrowLeft,
    Copy,
    Pointer,
    Window,
    Chat,
    ChatPlus,
    Gear,
    Mic,
    BoxUp,
    BoxDown,
    BoxLeft,
    BoxRight,
    ScrollUp,
    ScrollDown,
    Reset,
}

const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="rgb(242,242,245)" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#;

fn body(icon: Icon) -> &'static str {
    match icon {
        Icon::Logo => {
            r#"<circle cx="12" cy="12" r="9"/><path d="M15.5 8.5a5 5 0 1 0 0 7"/><circle cx="12" cy="12" r="1.2" fill="rgb(242,242,245)"/>"#
        }
        Icon::Send => r#"<path d="M20 5v6a3 3 0 0 1-3 3H5"/><path d="M9 10l-4 4 4 4"/>"#,
        Icon::Screen => {
            r#"<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.8"/><path d="M21 16l-5-5-9 9"/>"#
        }
        Icon::ScreenOff => {
            r#"<rect x="3" y="4" width="18" height="16" rx="3" stroke-opacity="0.45"/><path d="M4 3l17 18"/>"#
        }
        Icon::Incognito => {
            r#"<path d="M3 11h18"/><path d="M6 11l1.5-6h9L18 11"/><circle cx="7.5" cy="16.5" r="3"/><circle cx="16.5" cy="16.5" r="3"/><path d="M10.5 16.5h3"/>"#
        }
        Icon::Eye => {
            r#"<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>"#
        }
        Icon::Grid => {
            r#"<g fill="rgb(242,242,245)" stroke="none"><rect x="3" y="3" width="8" height="8" rx="2.5"/><rect x="13" y="3" width="8" height="8" rx="2.5"/><rect x="3" y="13" width="8" height="8" rx="2.5"/><rect x="13" y="13" width="8" height="8" rx="2.5"/></g>"#
        }
        Icon::Wave => r#"<path d="M3 10v4M7 7v10M11 4v16M15 8v8M19 10v4"/>"#,
        Icon::Stop => r#"<rect x="6" y="6" width="12" height="12" rx="2.5" fill="rgb(242,242,245)"/>"#,
        Icon::ArrowDown => r#"<path d="M12 5v14M6 13l6 6 6-6"/>"#,
        Icon::ArrowUp => r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#,
        Icon::ArrowLeft => r#"<path d="M19 12H5M11 6l-6 6 6 6"/>"#,
        Icon::Pointer => r#"<path d="M5 3l6 17 2.5-7.5L21 10z"/><path d="M14 14l5 5"/>"#,
        Icon::Copy => {
            r#"<rect x="8" y="8" width="13" height="13" rx="3"/><path d="M16 4.5A2.5 2.5 0 0 0 13.5 2h-8A2.5 2.5 0 0 0 3 4.5v8A2.5 2.5 0 0 0 5.5 15"/>"#
        }
        Icon::Window => {
            r#"<rect x="3" y="4" width="18" height="16" rx="2.5"/><path d="M7 8h.01M10 8h.01M13 8h.01"/>"#
        }
        Icon::Chat => {
            r#"<path d="M21 12a8.5 8.5 0 0 1-12.5 7.5L3 21l1.5-5.5A8.5 8.5 0 1 1 21 12z"/><path d="M8.5 12h.01M12 12h.01M15.5 12h.01"/>"#
        }
        Icon::ChatPlus => r#"<path d="M4 4h16v12H9l-5 4z"/><path d="M12 7v6M9 10h6"/>"#,
        Icon::Gear => {
            r#"<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>"#
        }
        Icon::Mic => {
            r#"<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/>"#
        }
        Icon::BoxUp => r#"<rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M8 14l4-4 4 4"/>"#,
        Icon::BoxDown => r#"<rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M8 10l4 4 4-4"/>"#,
        Icon::BoxLeft => r#"<rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M14 8l-4 4 4 4"/>"#,
        Icon::BoxRight => r#"<rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M10 8l4 4-4 4"/>"#,
        Icon::ScrollUp => r#"<path d="M5 3h14M12 21V8M7 12l5-5 5 5"/>"#,
        Icon::ScrollDown => r#"<path d="M5 21h14M12 3v13M7 12l5 5 5-5"/>"#,
        Icon::Reset => r#"<path d="M4 12a8 8 0 1 0 2.5-5.8"/><path d="M4 3v5h5"/>"#,
    }
}

/// Documento SVG completo de un ícono.
pub(crate) fn svg(icon: Icon) -> String {
    format!("{HEAD}{}</svg>", body(icon))
}

/// Carga el ícono como textura. Si el sistema no sabe leer SVG, deja un texto de reserva.
fn texture(icon: Icon) -> Option<gdk::Texture> {
    let bytes = glib::Bytes::from_owned(svg(icon).into_bytes());
    match gdk::Texture::from_bytes(&bytes) {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!(?icon, error = %e, "no se pudo dibujar el ícono SVG");
            None
        }
    }
}

/// Texto de reserva si no hay cargador de SVG.
fn fallback(icon: Icon) -> &'static str {
    match icon {
        Icon::Logo => "◎",
        Icon::Send => "↵",
        Icon::Screen => "▣",
        Icon::ScreenOff => "▢",
        Icon::Incognito => "🕶",
        Icon::Eye => "👁",
        Icon::Grid => "▦",
        Icon::Wave => "〰",
        Icon::Stop => "■",
        Icon::ArrowDown => "↓",
        Icon::ArrowUp => "↑",
        Icon::ArrowLeft => "←",
        Icon::Pointer => "⇱",
        Icon::Copy => "⧉",
        Icon::Window => "▭",
        Icon::Chat => "💬",
        Icon::ChatPlus => "＋",
        Icon::Gear => "⚙",
        Icon::Mic => "🎙",
        Icon::BoxUp => "⇡",
        Icon::BoxDown => "⇣",
        Icon::BoxLeft => "⇠",
        Icon::BoxRight => "⇢",
        Icon::ScrollUp => "⤒",
        Icon::ScrollDown => "⤓",
        Icon::Reset => "↺",
    }
}

/// Pone el ícono como contenido de un botón.
pub(crate) fn set(button: &gtk::Button, icon: Icon, size: i32) {
    match texture(icon) {
        Some(t) => {
            let img = gtk::Image::from_paintable(Some(&t));
            img.set_pixel_size(size);
            button.set_child(Some(&img));
        }
        None => button.set_label(fallback(icon)),
    }
}

/// Imagen suelta (para combinar con texto).
pub(crate) fn image(icon: Icon, size: i32) -> gtk::Widget {
    match texture(icon) {
        Some(t) => {
            let img = gtk::Image::from_paintable(Some(&t));
            img.set_pixel_size(size);
            img.upcast()
        }
        None => gtk::Label::new(Some(fallback(icon))).upcast(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_a_closed_svg() {
        for i in [
            Icon::Logo,
            Icon::Send,
            Icon::Screen,
            Icon::ScreenOff,
            Icon::Incognito,
            Icon::Eye,
            Icon::Grid,
            Icon::Wave,
            Icon::Stop,
            Icon::ArrowDown,
            Icon::ArrowUp,
            Icon::ArrowLeft,
            Icon::Copy,
            Icon::Pointer,
            Icon::Window,
            Icon::Chat,
            Icon::ChatPlus,
            Icon::Gear,
            Icon::Mic,
            Icon::BoxUp,
            Icon::BoxDown,
            Icon::BoxLeft,
            Icon::BoxRight,
            Icon::ScrollUp,
            Icon::ScrollDown,
            Icon::Reset,
        ] {
            let s = svg(i);
            assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
            assert!(!fallback(i).is_empty());
        }
    }
}
