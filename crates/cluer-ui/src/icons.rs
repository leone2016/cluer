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
        ] {
            let s = svg(i);
            assert!(s.starts_with("<svg") && s.ends_with("</svg>"));
            assert!(!fallback(i).is_empty());
        }
    }
}
