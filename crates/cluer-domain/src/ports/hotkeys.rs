//! Atajos de teclado globales: funcionan aunque Cluer no tenga el foco.

use std::fmt::Debug;

use crate::AdapterError;

/// Qué hace cada atajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyAction {
    /// Activar o desactivar que los clics atraviesen el overlay.
    ToggleClickThrough,
}

/// Un atajo: acción + combinación de teclas en el formato del adaptador
/// (`CmdOrCtrl+Shift+Space`: ⌘ en macOS, Ctrl en Windows y Linux).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub keys: String,
}

impl HotkeyBinding {
    /// Atajos de fábrica. Más adelante se podrán cambiar en ajustes.
    pub fn defaults() -> Vec<HotkeyBinding> {
        vec![HotkeyBinding { action: HotkeyAction::ToggleClickThrough, keys: "CmdOrCtrl+Shift+Space".into() }]
    }

    /// Texto para mostrar a la persona, según el sistema.
    pub fn label(&self, macos: bool) -> String {
        let ctrl = if macos { "⌘" } else { "Ctrl" };
        self.keys
            .split('+')
            .map(|k| match k {
                "CmdOrCtrl" => ctrl,
                "Shift" if macos => "⇧",
                "Space" => "Espacio",
                other => other,
            })
            .collect::<Vec<_>>()
            .join(if macos { "" } else { "+" })
    }
}

/// Se llama con la acción cuando se pulsa un atajo (desde cualquier hilo).
pub type HotkeyHandler = Box<dyn Fn(HotkeyAction) + Send + Sync>;

pub trait GlobalHotkeys: Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;

    /// Registra los atajos. Debe llamarse desde el hilo de la UI (en macOS, el principal).
    fn register(&self, bindings: &[HotkeyBinding], on_press: HotkeyHandler) -> Result<(), AdapterError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_per_platform() {
        let b = &HotkeyBinding::defaults()[0];
        assert_eq!(b.action, HotkeyAction::ToggleClickThrough);
        assert_eq!(b.label(true), "⌘⇧Espacio");
        assert_eq!(b.label(false), "Ctrl+Shift+Espacio");
        let other = HotkeyBinding { action: HotkeyAction::ToggleClickThrough, keys: "Alt+K".into() };
        assert_eq!(other.label(true), "AltK");
    }
}
