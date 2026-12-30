//! Atajos de teclado configurables: nombres, atajos efectivos (fábrica + cambios de la persona),
//! choques entre atajos y cómo se convierte una tecla pulsada en un atajo.

use cluer_domain::ports::{Direction, HotkeyAction, HotkeyBinding};

/// Texto de ayuda bajo la lista.
pub const HINT: &str = "Haz clic en un atajo para cambiarlo. Esc cancela y Borrar lo quita. \
                        La flecha circular vuelve al de fábrica.";

/// Nombre de cada acción para la persona.
pub fn name(action: HotkeyAction) -> &'static str {
    match action {
        HotkeyAction::ToggleOverlay => "Mostrar u ocultar Cluer",
        HotkeyAction::Ask => "Preguntar sobre la pantalla o el audio",
        HotkeyAction::NewChat => "Empezar un chat nuevo",
        HotkeyAction::OpenSettings => "Abrir los ajustes",
        HotkeyAction::ToggleSession => "Iniciar o detener la sesión",
        HotkeyAction::Move(Direction::Up) => "Mover la ventana hacia arriba",
        HotkeyAction::Move(Direction::Down) => "Mover la ventana hacia abajo",
        HotkeyAction::Move(Direction::Left) => "Mover la ventana a la izquierda",
        HotkeyAction::Move(Direction::Right) => "Mover la ventana a la derecha",
        HotkeyAction::ScrollUp => "Subir en la respuesta",
        HotkeyAction::ScrollDown => "Bajar en la respuesta",
        HotkeyAction::ToggleClickThrough => "Dejar pasar los clics (click-through)",
    }
}

/// Teclas actuales de `action`: las cambiadas por la persona o las de fábrica.
pub fn keys_of(overrides: &[HotkeyBinding], action: HotkeyAction) -> String {
    overrides
        .iter()
        .find(|b| b.action == action)
        .map_or_else(|| action.default_keys().to_owned(), |b| b.keys.clone())
}

/// Todos los atajos en orden de pantalla (los desactivados, con teclas vacías).
pub fn effective(overrides: &[HotkeyBinding]) -> Vec<HotkeyBinding> {
    HotkeyAction::ALL
        .into_iter()
        .map(|action| HotkeyBinding { action, keys: keys_of(overrides, action) })
        .collect()
}

pub fn is_default(overrides: &[HotkeyBinding], action: HotkeyAction) -> bool {
    keys_of(overrides, action) == action.default_keys()
}

/// Forma comparable de unas teclas (`CmdOrCtrl+Shift+A` = `Shift+CmdOrCtrl+KeyA` en el mismo SO).
fn canonical(keys: &str, macos: bool) -> Vec<String> {
    let mut c = HotkeyBinding::chips_of(keys, macos);
    c.sort();
    c
}

/// Pone `keys` a `action` (vacío = desactivar). Falla si otra acción ya usa esas teclas.
/// Si coinciden con las de fábrica, se quita el cambio guardado.
pub fn assign(
    overrides: &[HotkeyBinding],
    action: HotkeyAction,
    keys: &str,
    macos: bool,
) -> Result<Vec<HotkeyBinding>, String> {
    if !keys.is_empty() {
        let wanted = canonical(keys, macos);
        let clash = effective(overrides)
            .into_iter()
            .find(|b| b.action != action && !b.keys.is_empty() && canonical(&b.keys, macos) == wanted);
        if let Some(other) = clash {
            let label = HotkeyBinding::chips_of(keys, macos).join(if macos { "" } else { "+" });
            return Err(format!("{label} ya es el atajo de «{}»", name(other.action)));
        }
    }
    let mut next: Vec<HotkeyBinding> = overrides.iter().filter(|b| b.action != action).cloned().collect();
    if keys != action.default_keys() {
        next.push(HotkeyBinding { action, keys: keys.to_owned() });
    }
    Ok(next)
}

/// Vuelve al atajo de fábrica (falla si ahora lo usa otra acción).
pub fn reset(
    overrides: &[HotkeyBinding],
    action: HotkeyAction,
    macos: bool,
) -> Result<Vec<HotkeyBinding>, String> {
    assign(overrides, action, action.default_keys(), macos)
}

/// Una tecla pulsada mientras se cambia un atajo. `key` es el nombre GDK de la tecla sin
/// modificadores aplicados (`a`, `1`, `Return`, `backslash`, `Up`…).
#[allow(clippy::struct_excessive_bools)] // uno por tecla modificadora, como el evento de teclado
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyPress {
    pub key: String,
    /// ⌘ en macOS; tecla Windows/Super en el resto.
    pub command: bool,
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Qué hacer con la tecla pulsada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Capture {
    /// Esc: dejarlo como estaba.
    Cancel,
    /// Borrar / Suprimir: quitar el atajo.
    Clear,
    /// Solo un modificador por ahora: seguir esperando.
    Waiting,
    /// Una tecla sin modificador robaría esa tecla a todas las apps.
    NeedsModifier,
    /// Tecla que los atajos globales no admiten.
    Unsupported(String),
    /// Atajo listo, en el formato del adaptador.
    Keys(String),
}

/// Nombre de tecla GDK → nombre del atajo (`KeyA`, `Digit1`, `Enter`…).
fn code(key: &str) -> Option<String> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return if c.is_ascii_alphabetic() {
            Some(format!("Key{}", c.to_ascii_uppercase()))
        } else if c.is_ascii_digit() {
            Some(format!("Digit{c}"))
        } else {
            None
        };
    }
    if let Some(n) = key.strip_prefix('F').filter(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))) {
        return Some(format!("F{n}"));
    }
    let named = match key {
        "Return" | "KP_Enter" | "ISO_Enter" => "Enter",
        "space" => "Space",
        "backslash" => "Backslash",
        "comma" => "Comma",
        "period" => "Period",
        "slash" => "Slash",
        "semicolon" => "Semicolon",
        "apostrophe" => "Quote",
        "grave" => "Backquote",
        "bracketleft" => "BracketLeft",
        "bracketright" => "BracketRight",
        "minus" => "Minus",
        "equal" => "Equal",
        "Tab" | "ISO_Left_Tab" => "Tab",
        "Up" => "ArrowUp",
        "Down" => "ArrowDown",
        "Left" => "ArrowLeft",
        "Right" => "ArrowRight",
        "Home" => "Home",
        "End" => "End",
        "Page_Up" => "PageUp",
        "Page_Down" => "PageDown",
        "Insert" => "Insert",
        _ => return None,
    };
    Some(named.to_owned())
}

fn is_modifier(key: &str) -> bool {
    ["Shift", "Control", "Alt", "Meta", "Super", "Hyper", "ISO_Level3", "Caps_Lock", "Option", "Command"]
        .iter()
        .any(|m| key.starts_with(m))
}

/// Convierte la tecla pulsada. En macOS ⌘ se guarda como `CmdOrCtrl` (y ⌃ como `Control`);
/// en Windows/Linux, Ctrl es `CmdOrCtrl` y la tecla Windows, `Super`.
pub fn capture(press: &KeyPress, macos: bool) -> Capture {
    match press.key.as_str() {
        "Escape" => return Capture::Cancel,
        "BackSpace" | "Delete" | "KP_Delete" => return Capture::Clear,
        k if is_modifier(k) => return Capture::Waiting,
        _ => {}
    }
    let Some(key) = code(&press.key) else { return Capture::Unsupported(press.key.clone()) };
    let (cmd, ctrl) = if macos { (press.command, press.control) } else { (press.control, press.command) };
    let mods = [
        (ctrl, if macos { "Control" } else { "Super" }),
        (press.alt, "Alt"),
        (press.shift, "Shift"),
        (cmd, "CmdOrCtrl"),
    ];
    let mut parts: Vec<&str> = mods.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
    // Solo ⇧ no basta: ⇧+letra es escribir en mayúscula.
    if parts.is_empty() || parts == ["Shift"] {
        return Capture::NeedsModifier;
    }
    parts.push(&key);
    Capture::Keys(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: &str) -> KeyPress {
        KeyPress { key: key.into(), ..KeyPress::default() }
    }

    #[test]
    fn every_action_has_a_name() {
        for a in HotkeyAction::ALL {
            assert_ne!(name(a).len(), 0);
        }
        assert!(HINT.contains("Esc"));
    }

    #[test]
    fn effective_mixes_defaults_and_changes() {
        let changed = [HotkeyBinding { action: HotkeyAction::Ask, keys: "Alt+CmdOrCtrl+Enter".into() }];
        let all = effective(&changed);
        assert_eq!(all.len(), HotkeyAction::ALL.len());
        assert_eq!(all[1].keys, "Alt+CmdOrCtrl+Enter");
        assert_eq!(all[0].keys, HotkeyAction::ToggleOverlay.default_keys());
        assert!(!is_default(&changed, HotkeyAction::Ask));
        assert!(is_default(&changed, HotkeyAction::NewChat));
    }

    #[test]
    fn assign_detects_clashes_and_drops_defaults() {
        let next = assign(&[], HotkeyAction::Ask, "Alt+CmdOrCtrl+Enter", true).unwrap();
        assert_eq!(keys_of(&next, HotkeyAction::Ask), "Alt+CmdOrCtrl+Enter");
        // El de mostrar/ocultar, escrito en otro orden: choca.
        let err = assign(&next, HotkeyAction::NewChat, "Backslash+CmdOrCtrl", true).unwrap_err();
        assert!(err.contains("⌘\\") && err.contains("Mostrar u ocultar"), "{err}");
        // Desactivar nunca choca, y se guarda vacío.
        let off = assign(&next, HotkeyAction::ToggleOverlay, "", true).unwrap();
        assert_eq!(keys_of(&off, HotkeyAction::ToggleOverlay), "");
        // Con mostrar/ocultar desactivado, ⌘\ queda libre.
        assert!(assign(&off, HotkeyAction::NewChat, "CmdOrCtrl+Backslash", true).is_ok());
        // Volver a fábrica quita el cambio guardado.
        let back = reset(&next, HotkeyAction::Ask, true).unwrap();
        assert_eq!(back.len(), 0);
        // Reset falla si otra acción tomó el de fábrica.
        let took = assign(&off, HotkeyAction::NewChat, "CmdOrCtrl+Backslash", true).unwrap();
        assert!(reset(&took, HotkeyAction::ToggleOverlay, true).is_err());
        // En Windows/Linux CmdOrCtrl y Control son lo mismo.
        assert!(assign(&[], HotkeyAction::NewChat, "Control+Backslash", false).is_err());
        assert!(assign(&[], HotkeyAction::NewChat, "Control+Backslash", true).is_ok());
    }

    #[test]
    fn capture_special_keys() {
        assert_eq!(capture(&press("Escape"), true), Capture::Cancel);
        assert_eq!(capture(&press("BackSpace"), true), Capture::Clear);
        assert_eq!(capture(&press("Delete"), false), Capture::Clear);
        assert_eq!(capture(&KeyPress { command: true, ..press("Meta_L") }, true), Capture::Waiting);
        assert_eq!(capture(&press("Shift_R"), true), Capture::Waiting);
        assert_eq!(capture(&press("a"), true), Capture::NeedsModifier);
        assert_eq!(capture(&KeyPress { shift: true, ..press("a") }, true), Capture::NeedsModifier);
        let weird = KeyPress { command: true, ..press("dead_acute") };
        assert_eq!(capture(&weird, true), Capture::Unsupported("dead_acute".into()));
    }

    #[test]
    fn capture_builds_keys_per_platform() {
        let p = KeyPress { command: true, alt: true, ..press("Return") };
        assert_eq!(capture(&p, true), Capture::Keys("Alt+CmdOrCtrl+Enter".into()));
        let p = KeyPress { control: true, shift: true, ..press("backslash") };
        assert_eq!(capture(&p, true), Capture::Keys("Control+Shift+Backslash".into()));
        assert_eq!(capture(&p, false), Capture::Keys("Shift+CmdOrCtrl+Backslash".into()));
        let p = KeyPress { command: true, ..press("e") };
        assert_eq!(capture(&p, false), Capture::Keys("Super+KeyE".into()));
        let keys = [
            ("7", "Digit7"),
            ("F5", "F5"),
            ("space", "Space"),
            ("Up", "ArrowUp"),
            ("Page_Down", "PageDown"),
            ("comma", "Comma"),
            ("grave", "Backquote"),
        ];
        for (gdk, want) in keys {
            let p = KeyPress { command: true, ..press(gdk) };
            assert_eq!(capture(&p, true), Capture::Keys(format!("CmdOrCtrl+{want}")), "{gdk}");
        }
        assert_eq!(
            capture(&KeyPress { command: true, ..press("F30") }, true),
            Capture::Unsupported("F30".into())
        );
        assert_eq!(
            capture(&KeyPress { command: true, ..press("é") }, true),
            Capture::Unsupported("é".into())
        );
    }

    #[test]
    fn captured_keys_round_trip_to_labels() {
        let p = KeyPress { command: true, shift: true, ..press("backslash") };
        let Capture::Keys(k) = capture(&p, true) else { panic!() };
        assert_eq!(HotkeyBinding::chips_of(&k, true), ["⇧", "⌘", "\\"]);
        assert_eq!(canonical(&k, true), canonical(HotkeyAction::ToggleSession.default_keys(), true));
    }
}
