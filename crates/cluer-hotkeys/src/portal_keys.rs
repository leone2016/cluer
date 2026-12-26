//! Traducción de los atajos de Cluer al formato del portal `GlobalShortcuts` de Wayland
//! (especificación XDG «shortcuts»: `CTRL+SHIFT+backslash`). Sin dependencias de Linux, para
//! poder probarla en cualquier sistema.

use cluer_domain::ports::{Direction, HotkeyAction, HotkeyBinding};

/// Un atajo tal como se pide al portal: id estable, descripción para el usuario y teclas preferidas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortalShortcut {
    pub id: &'static str,
    pub description: &'static str,
    pub trigger: String,
}

/// Lo que ve el usuario en el diálogo del sistema.
pub fn description(action: HotkeyAction) -> &'static str {
    match action {
        HotkeyAction::ToggleOverlay => "Mostrar u ocultar Cluer",
        HotkeyAction::Ask => "Preguntar a Cluer",
        HotkeyAction::NewChat => "Nueva conversación",
        HotkeyAction::OpenSettings => "Abrir ajustes de Cluer",
        HotkeyAction::ToggleSession => "Iniciar o detener la sesión",
        HotkeyAction::Move(Direction::Up) => "Mover Cluer arriba",
        HotkeyAction::Move(Direction::Down) => "Mover Cluer abajo",
        HotkeyAction::Move(Direction::Left) => "Mover Cluer a la izquierda",
        HotkeyAction::Move(Direction::Right) => "Mover Cluer a la derecha",
        HotkeyAction::ScrollUp => "Desplazar respuesta arriba",
        HotkeyAction::ScrollDown => "Desplazar respuesta abajo",
        HotkeyAction::ToggleClickThrough => "Dejar pasar los clics",
    }
}

fn modifier(part: &str) -> Option<&'static str> {
    Some(match part {
        // En Linux, «Cmd o Ctrl» es Ctrl.
        "CmdOrCtrl" | "Control" | "Ctrl" => "CTRL",
        "Alt" | "Option" => "ALT",
        "Shift" => "SHIFT",
        "Super" | "Meta" | "Command" | "Cmd" => "LOGO",
        _ => return None,
    })
}

/// Nombre del keysym de XKB para una tecla de Cluer (`KeyE` → `e`, `Enter` → `Return`).
fn keysym(code: &str) -> Option<String> {
    if let Some(c) = code.strip_prefix("Key").filter(|c| c.len() == 1) {
        return Some(c.to_ascii_lowercase());
    }
    if let Some(d) =
        code.strip_prefix("Digit").filter(|d| d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()))
    {
        return Some(d.to_owned());
    }
    if code.strip_prefix('F').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))) {
        return Some(code.to_owned());
    }
    let named = match code {
        "Enter" => "Return",
        "Space" => "space",
        "Backslash" => "backslash",
        "Comma" => "comma",
        "Period" => "period",
        "Slash" => "slash",
        "Semicolon" => "semicolon",
        "Quote" => "apostrophe",
        "Backquote" => "grave",
        "BracketLeft" => "bracketleft",
        "BracketRight" => "bracketright",
        "Minus" => "minus",
        "Equal" => "equal",
        "Tab" => "Tab",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "Insert" => "Insert",
        "Delete" => "Delete",
        "Escape" => "Escape",
        _ => return None,
    };
    Some(named.to_owned())
}

/// `CmdOrCtrl+Shift+Backslash` → `CTRL+SHIFT+backslash`. `None` si no se entiende o no hay tecla.
pub fn trigger(keys: &str) -> Option<String> {
    let mut parts: Vec<String> = vec![];
    let mut key = None;
    for part in keys.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(m) = modifier(part) {
            if !parts.iter().any(|p| p == m) {
                parts.push(m.to_owned());
            }
        } else if key.is_none() {
            key = Some(keysym(part)?);
        } else {
            return None;
        }
    }
    parts.push(key?);
    Some(parts.join("+"))
}

/// Atajos que se piden al portal. Los vacíos (desactivados) o que no se entienden se saltan.
pub fn plan(bindings: &[HotkeyBinding]) -> Vec<PortalShortcut> {
    bindings
        .iter()
        .filter_map(|b| {
            Some(PortalShortcut {
                id: b.action.id(),
                description: description(b.action),
                trigger: trigger(&b.keys)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_become_portal_triggers() {
        assert_eq!(trigger("CmdOrCtrl+Backslash").as_deref(), Some("CTRL+backslash"));
        assert_eq!(trigger("CmdOrCtrl+Shift+Backslash").as_deref(), Some("CTRL+SHIFT+backslash"));
        assert_eq!(trigger("CmdOrCtrl+Enter").as_deref(), Some("CTRL+Return"));
        assert_eq!(trigger("Control+Alt+KeyE").as_deref(), Some("CTRL+ALT+e"));
        assert_eq!(trigger("Super+Digit1").as_deref(), Some("LOGO+1"));
        assert_eq!(trigger("CmdOrCtrl+ArrowUp").as_deref(), Some("CTRL+Up"));
        assert_eq!(trigger("Shift+F12").as_deref(), Some("SHIFT+F12"));
        assert_eq!(trigger("CmdOrCtrl+PageDown").as_deref(), Some("CTRL+Page_Down"));
        assert_eq!(trigger("CmdOrCtrl+Control+Space").as_deref(), Some("CTRL+space"), "Ctrl repetido");
    }

    #[test]
    fn nonsense_is_rejected() {
        assert_eq!(trigger(""), None);
        assert_eq!(trigger("CmdOrCtrl+Shift"), None, "sin tecla");
        assert_eq!(trigger("CmdOrCtrl+KeyA+KeyB"), None, "dos teclas");
        assert_eq!(trigger("CmdOrCtrl+Banana"), None);
        assert_eq!(trigger("F25"), None);
        assert_eq!(trigger("KeyAB"), None);
    }

    #[test]
    fn plan_skips_disabled_and_describes_each() {
        let mut bindings = cluer_domain::ports::HotkeyBinding::defaults();
        bindings.push(HotkeyBinding { action: HotkeyAction::Ask, keys: String::new() });
        let planned = plan(&bindings);
        assert_eq!(planned.len(), HotkeyAction::ALL.len());
        let ask = planned.iter().find(|p| p.id == "ask");
        assert_eq!(ask.map(|p| p.trigger.as_str()), Some("CTRL+Return"));
        assert!(HotkeyAction::ALL.iter().all(|a| !description(*a).is_empty()));
    }
}
