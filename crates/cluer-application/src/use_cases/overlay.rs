//! Qué partes del overlay reciben clics. La ventana es más grande que la tarjeta (para que
//! el panel crezca sin redimensionarla); su parte transparente debe dejar pasar los clics a
//! las apps de debajo.

use cluer_domain::ports::Area;

/// Margen alrededor de la tarjeta que sigue siendo de Cluer (bordes redondeados, punteado).
pub const CARD_MARGIN: f64 = 6.0;

/// Cada cuánto se mira dónde está el puntero (ms). ~16 veces por segundo: no se nota y no gasta.
pub const POINTER_POLL_MS: u64 = 60;

/// Cada cuánto se comprueba que el overlay sigue encima de todo (ms).
pub const PRESENCE_POLL_MS: u64 = 500;

/// Cuánto se mueve la ventana con cada pulsación de ⌘ + flecha (puntos).
pub const MOVE_STEP: f64 = 40.0;

/// Texto de ayuda con su atajo al final, si lo hay: `Preguntar (⌘↵)`.
pub fn with_shortcut(tip: &str, keys: Option<&str>) -> String {
    match keys {
        Some(k) => format!("{tip} ({k})"),
        None => tip.to_owned(),
    }
}

/// Qué muestra el botón de la izquierda del campo de texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldButton {
    /// Panel abierto: ← "Plegar".
    Fold,
    /// Panel plegado con algo dentro: ↓ "Desplegar".
    Unfold,
}

/// Si se ve el panel y qué botón toca. Sin nada que mostrar no hay panel ni botón.
pub fn panel_state(closed: bool, has_content: bool) -> (bool, Option<FoldButton>) {
    match (has_content, closed) {
        (false, _) => (false, None),
        (true, false) => (true, Some(FoldButton::Fold)),
        (true, true) => (false, Some(FoldButton::Unfold)),
    }
}

/// `true` = los clics atraviesan la ventana.
/// - Click-through activado a mano: siempre.
/// - Sin posición del puntero o sin tarjeta medida: nunca (comportamiento de siempre).
/// - Si no, solo fuera de la tarjeta (con un pequeño margen).
pub fn ignore_clicks(pointer: Option<(f64, f64)>, card: Option<Area>, user_click_through: bool) -> bool {
    if user_click_through {
        return true;
    }
    let (Some(p), Some(card)) = (pointer, card) else { return false };
    !grown(card).contains(p)
}

/// La tarjeta con su margen: la parte de la ventana que es de Cluer.
fn grown(card: Area) -> Area {
    Area {
        x: card.x - CARD_MARGIN,
        y: card.y - CARD_MARGIN,
        width: card.width + 2.0 * CARD_MARGIN,
        height: card.height + 2.0 * CARD_MARGIN,
    }
}

/// Zona de la ventana que recibe clics, para plataformas que la fijan de una vez en vez de mirar
/// el puntero (Linux: región de entrada de la superficie GDK, en X11 y en Wayland).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputShape {
    /// Toda la ventana (aún no se ha medido la tarjeta).
    Everything,
    /// Nada: click-through activado a mano.
    Nothing,
    /// Solo la tarjeta con su margen, en píxeles enteros (lo que pide la región).
    Only { x: i32, y: i32, width: i32, height: i32 },
}

/// Misma regla que [`ignore_clicks`], expresada como región.
pub fn input_shape(card: Option<Area>, user_click_through: bool) -> InputShape {
    if user_click_through {
        return InputShape::Nothing;
    }
    let Some(card) = card else { return InputShape::Everything };
    let g = grown(card);
    // Se redondea hacia fuera: mejor un píxel de más de Cluer que cortar el borde.
    #[allow(clippy::cast_possible_truncation)] // píxeles de una ventana: caben en i32
    let (x0, y0, x1, y1) = (
        g.x.floor() as i32,
        g.y.floor() as i32,
        (g.x + g.width).ceil() as i32,
        (g.y + g.height).ceil() as i32,
    );
    let (x0, y0) = (x0.max(0), y0.max(0));
    InputShape::Only { x: x0, y: y0, width: (x1 - x0).max(0), height: (y1 - y0).max(0) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fold_button_follows_the_panel() {
        use super::{FoldButton, panel_state};
        assert_eq!(panel_state(false, false), (false, None));
        assert_eq!(panel_state(true, false), (false, None));
        assert_eq!(panel_state(false, true), (true, Some(FoldButton::Fold)));
        assert_eq!(panel_state(true, true), (false, Some(FoldButton::Unfold)));
    }

    #[test]
    fn tooltips_show_their_shortcut() {
        assert_eq!(super::with_shortcut("Preguntar", Some("⌘↵")), "Preguntar (⌘↵)");
        assert_eq!(super::with_shortcut("Preguntar", None), "Preguntar");
    }

    use super::*;

    const CARD: Area = Area { x: 30.0, y: 0.0, width: 720.0, height: 200.0 };

    #[test]
    fn clicks_pass_only_outside_the_card() {
        assert!(!ignore_clicks(Some((100.0, 100.0)), Some(CARD), false));
        assert!(!ignore_clicks(Some((27.0, 100.0)), Some(CARD), false), "margen del borde");
        assert!(ignore_clicks(Some((100.0, 400.0)), Some(CARD), false), "zona transparente de abajo");
        assert!(ignore_clicks(Some((5.0, 50.0)), Some(CARD), false));
    }

    #[test]
    fn manual_click_through_and_unknowns() {
        assert!(ignore_clicks(Some((100.0, 100.0)), Some(CARD), true));
        assert!(ignore_clicks(None, None, true));
        assert!(!ignore_clicks(None, Some(CARD), false));
        assert!(!ignore_clicks(Some((100.0, 400.0)), None, false));
    }

    #[test]
    fn input_shape_follows_the_card() {
        assert_eq!(input_shape(Some(CARD), true), InputShape::Nothing);
        assert_eq!(input_shape(None, false), InputShape::Everything);
        assert_eq!(
            input_shape(Some(CARD), false),
            InputShape::Only { x: 24, y: 0, width: 732, height: 206 },
            "con margen, sin salir por arriba"
        );
        let odd = Area { x: 10.4, y: 20.6, width: 100.2, height: 50.0 };
        assert_eq!(input_shape(Some(odd), false), InputShape::Only { x: 4, y: 14, width: 113, height: 63 });
    }
}
