//! Atajos de teclado globales: funcionan aunque Cluer no tenga el foco.

use std::fmt::Debug;

use crate::AdapterError;

/// Hacia dónde se mueve la ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    /// Desplazamiento en píxeles de pantalla (y crece hacia abajo).
    pub fn offset(self, step: f64) -> (f64, f64) {
        match self {
            Direction::Up => (0.0, -step),
            Direction::Down => (0.0, step),
            Direction::Left => (-step, 0.0),
            Direction::Right => (step, 0.0),
        }
    }
}

/// Qué hace cada atajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    /// Mostrar u ocultar el overlay.
    ToggleOverlay,
    /// "Preguntar" (¿qué digo?), con la pantalla y la conversación.
    Ask,
    /// Vaciar la conversación con el asistente.
    NewChat,
    /// Abrir los ajustes.
    OpenSettings,
    /// Iniciar o detener la sesión (escuchar).
    ToggleSession,
    /// Mover la ventana un paso.
    Move(Direction),
    /// Desplazar la respuesta hacia arriba.
    ScrollUp,
    /// Desplazar la respuesta hacia abajo.
    ScrollDown,
    /// Activar o desactivar que los clics atraviesen el overlay.
    ToggleClickThrough,
}

impl HotkeyAction {
    /// Todas, en el orden en que se muestran.
    pub const ALL: [HotkeyAction; 12] = [
        HotkeyAction::ToggleOverlay,
        HotkeyAction::Ask,
        HotkeyAction::NewChat,
        HotkeyAction::OpenSettings,
        HotkeyAction::ToggleSession,
        HotkeyAction::Move(Direction::Up),
        HotkeyAction::Move(Direction::Down),
        HotkeyAction::Move(Direction::Left),
        HotkeyAction::Move(Direction::Right),
        HotkeyAction::ScrollUp,
        HotkeyAction::ScrollDown,
        HotkeyAction::ToggleClickThrough,
    ];

    /// Nombre estable para guardarlo en la configuración.
    pub fn id(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "toggle_overlay",
            HotkeyAction::Ask => "ask",
            HotkeyAction::NewChat => "new_chat",
            HotkeyAction::OpenSettings => "open_settings",
            HotkeyAction::ToggleSession => "toggle_session",
            HotkeyAction::Move(Direction::Up) => "move_up",
            HotkeyAction::Move(Direction::Down) => "move_down",
            HotkeyAction::Move(Direction::Left) => "move_left",
            HotkeyAction::Move(Direction::Right) => "move_right",
            HotkeyAction::ScrollUp => "scroll_up",
            HotkeyAction::ScrollDown => "scroll_down",
            HotkeyAction::ToggleClickThrough => "toggle_click_through",
        }
    }

    pub fn from_id(id: &str) -> Option<HotkeyAction> {
        HotkeyAction::ALL.into_iter().find(|a| a.id() == id)
    }

    /// Atajo de fábrica (al estilo de Cluely).
    pub fn default_keys(self) -> &'static str {
        match self {
            HotkeyAction::ToggleOverlay => "CmdOrCtrl+Backslash",
            HotkeyAction::Ask => "CmdOrCtrl+Enter",
            HotkeyAction::NewChat => "CmdOrCtrl+KeyE",
            HotkeyAction::OpenSettings => "CmdOrCtrl+Comma",
            HotkeyAction::ToggleSession => "CmdOrCtrl+Shift+Backslash",
            HotkeyAction::Move(Direction::Up) => "CmdOrCtrl+ArrowUp",
            HotkeyAction::Move(Direction::Down) => "CmdOrCtrl+ArrowDown",
            HotkeyAction::Move(Direction::Left) => "CmdOrCtrl+ArrowLeft",
            HotkeyAction::Move(Direction::Right) => "CmdOrCtrl+ArrowRight",
            HotkeyAction::ScrollUp => "CmdOrCtrl+Shift+ArrowUp",
            HotkeyAction::ScrollDown => "CmdOrCtrl+Shift+ArrowDown",
            HotkeyAction::ToggleClickThrough => "CmdOrCtrl+Shift+Space",
        }
    }
}

/// Un atajo: acción + combinación de teclas en el formato del adaptador
/// (`CmdOrCtrl+Shift+Space`: ⌘ en macOS, Ctrl en Windows y Linux). Sin teclas = desactivado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub keys: String,
}

/// Orden de los modificadores al mostrarlos (el de Apple: ⌃ ⌥ ⇧ ⌘); la tecla, al final.
fn rank(token: &str, macos: bool) -> u8 {
    match token.to_ascii_lowercase().as_str() {
        "control" | "ctrl" => 0,
        "cmdorctrl" | "commandorcontrol" if !macos => 0,
        "alt" | "option" => 1,
        "shift" => 2,
        "cmdorctrl" | "commandorcontrol" | "cmd" | "command" | "super" | "meta" => 3,
        _ => 4,
    }
}

/// Cómo se ve una tecla o un modificador.
fn chip(token: &str, macos: bool) -> String {
    let t = token.to_ascii_lowercase();
    let shown = match t.as_str() {
        "cmdorctrl" | "commandorcontrol" if macos => "⌘",
        "cmdorctrl" | "commandorcontrol" | "control" | "ctrl" if !macos => "Ctrl",
        "cmd" | "command" | "super" | "meta" => {
            if macos {
                "⌘"
            } else {
                "Super"
            }
        }
        "control" | "ctrl" => "⌃",
        "alt" | "option" => {
            if macos {
                "⌥"
            } else {
                "Alt"
            }
        }
        "shift" => {
            if macos {
                "⇧"
            } else {
                "Shift"
            }
        }
        "space" => "Espacio",
        "backslash" => "\\",
        "enter" => "↵",
        "tab" => "⇥",
        "arrowup" => "↑",
        "arrowdown" => "↓",
        "arrowleft" => "←",
        "arrowright" => "→",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "semicolon" => ";",
        "quote" => "'",
        "backquote" => "`",
        "bracketleft" => "[",
        "bracketright" => "]",
        "minus" => "-",
        "equal" => "=",
        _ => {
            let plain = token.strip_prefix("Key").or_else(|| token.strip_prefix("Digit")).unwrap_or(token);
            return plain.to_owned();
        }
    };
    shown.to_owned()
}

impl HotkeyBinding {
    /// Atajos de fábrica. Se pueden cambiar en ▦ → Atajos de teclado.
    pub fn defaults() -> Vec<HotkeyBinding> {
        HotkeyAction::ALL
            .into_iter()
            .map(|action| HotkeyBinding { action, keys: action.default_keys().into() })
            .collect()
    }

    /// Cada tecla por separado, en el orden de Apple (`⇧`, `⌘`, `\`). Vacío si no hay atajo.
    pub fn chips_of(keys: &str, macos: bool) -> Vec<String> {
        let mut tokens: Vec<&str> = keys.split('+').filter(|t| !t.is_empty()).collect();
        tokens.sort_by_key(|t| rank(t, macos));
        tokens.into_iter().map(|t| chip(t, macos)).collect()
    }

    /// Texto para mostrar a la persona, según el sistema.
    pub fn label(&self, macos: bool) -> String {
        Self::chips_of(&self.keys, macos).join(if macos { "" } else { "+" })
    }

    /// Texto del atajo de `action` entre los registrados, si lo hay.
    pub fn label_of(bindings: &[HotkeyBinding], action: HotkeyAction, macos: bool) -> Option<String> {
        bindings.iter().find(|b| b.action == action && !b.keys.is_empty()).map(|b| b.label(macos))
    }
}

/// Se llama con la acción cuando se pulsa un atajo (desde cualquier hilo).
pub type HotkeyHandler = Box<dyn Fn(HotkeyAction) + Send + Sync>;

pub trait GlobalHotkeys: Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;

    /// Registra los atajos y quita los de la llamada anterior (con una lista vacía, los quita todos).
    /// Debe llamarse desde el hilo de la UI (en macOS, el principal).
    /// Cada atajo va por separado: si otra app ya usa uno, los demás siguen funcionando.
    /// Devuelve los que no se pudieron registrar; `Err` si el sistema no tiene atajos globales.
    fn register(
        &self,
        bindings: &[HotkeyBinding],
        on_press: HotkeyHandler,
    ) -> Result<Vec<(HotkeyBinding, AdapterError)>, AdapterError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_per_platform() {
        let all = HotkeyBinding::defaults();
        let pass = all.iter().find(|b| b.action == HotkeyAction::ToggleClickThrough).unwrap();
        assert_eq!(pass.label(true), "⇧⌘Espacio");
        assert_eq!(pass.label(false), "Ctrl+Shift+Espacio");
        let other = HotkeyBinding { action: HotkeyAction::Ask, keys: "Alt+KeyK".into() };
        assert_eq!(other.label(true), "⌥K");
        assert_eq!(HotkeyBinding::label_of(&all, HotkeyAction::ToggleOverlay, true).as_deref(), Some("⌘\\"));
        assert_eq!(HotkeyBinding::label_of(&all, HotkeyAction::Ask, false).as_deref(), Some("Ctrl+↵"));
        assert_eq!(
            HotkeyBinding::label_of(&all, HotkeyAction::Move(Direction::Left), true).as_deref(),
            Some("⌘←")
        );
        assert_eq!(HotkeyBinding::label_of(&all[..1], HotkeyAction::Ask, true), None);
        let off = [HotkeyBinding { action: HotkeyAction::Ask, keys: String::new() }];
        assert_eq!(HotkeyBinding::label_of(&off, HotkeyAction::Ask, true), None);
    }

    #[test]
    fn chips_follow_apple_order() {
        let c = |k: &str, mac| HotkeyBinding::chips_of(k, mac);
        assert_eq!(c("CmdOrCtrl+Shift+Backslash", true), ["⇧", "⌘", "\\"]);
        assert_eq!(c("Shift+CmdOrCtrl+Alt+Control+Digit1", true), ["⌃", "⌥", "⇧", "⌘", "1"]);
        assert_eq!(c("Super+CmdOrCtrl+Alt+Comma", false), ["Ctrl", "Alt", "Super", ","]);
        assert_eq!(c("Control+Tab", true), ["⌃", "⇥"]);
        assert_eq!(c("CmdOrCtrl+F5", true), ["⌘", "F5"]);
        assert_eq!(c("", true), [] as [std::string::String; 0]);
        let all_keys = "Period+Slash+Semicolon+Quote+Backquote+BracketLeft+BracketRight+Minus+Equal+ArrowUp+ArrowDown+ArrowRight+Enter+Space";
        assert_eq!(c(all_keys, true).concat(), "./;'`[]-=↑↓→↵Espacio");
    }

    #[test]
    fn ids_round_trip_and_defaults_cover_all() {
        for a in HotkeyAction::ALL {
            assert_eq!(HotkeyAction::from_id(a.id()), Some(a));
            assert_ne!(a.default_keys(), "");
        }
        assert_eq!(HotkeyAction::from_id("nope"), None);
        assert_eq!(HotkeyBinding::defaults().len(), HotkeyAction::ALL.len());
    }

    #[test]
    fn directions_move_on_screen_axes() {
        assert_eq!(Direction::Up.offset(10.0), (0.0, -10.0));
        assert_eq!(Direction::Down.offset(10.0), (0.0, 10.0));
        assert_eq!(Direction::Left.offset(10.0), (-10.0, 0.0));
        assert_eq!(Direction::Right.offset(10.0), (10.0, 0.0));
    }
}
