//! # cluer-hotkeys
//!
//! Atajos globales con [`global-hotkey`](https://docs.rs/global-hotkey), que ya separa cada SO:
//!
//! | SO | Mecanismo | Permisos |
//! |---|---|---|
//! | 🍎 macOS | `RegisterEventHotKey` (Carbon) | ninguno |
//! | 🪟 Windows | `RegisterHotKey` | ninguno |
//! | 🐧 Linux X11 | `XGrabKey` | ninguno |
//! | 🐧 Linux Wayland | no disponible (falta el portal `GlobalShortcuts`, etapa 6) | — |
//!
//! Si el registro falla, la UI debe ofrecer una alternativa (p. ej. click-through con tiempo).

use std::sync::Mutex;

use cluer_domain::{
    AdapterError,
    ports::{GlobalHotkeys, HotkeyAction, HotkeyBinding, HotkeyHandler},
};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};

#[derive(Default)]
pub struct GlobalHotkeyService {
    /// Mientras viva el gestor, los atajos siguen registrados.
    manager: Mutex<Option<GlobalHotKeyManager>>,
}

impl std::fmt::Debug for GlobalHotkeyService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let active = self.manager.lock().is_ok_and(|m| m.is_some());
        f.debug_struct("GlobalHotkeyService").field("active", &active).finish()
    }
}

impl GlobalHotkeyService {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Id del atajo en el crate → acción.
type Actions = Vec<(u32, HotkeyAction)>;

/// Convierte los atajos del dominio a los del crate y guarda qué acción tiene cada id.
fn parse_all(bindings: &[HotkeyBinding]) -> Result<(Vec<HotKey>, Actions), AdapterError> {
    let mut keys = vec![];
    let mut actions = vec![];
    for b in bindings {
        let key: HotKey = b
            .keys
            .parse()
            .map_err(|e| AdapterError::Unsupported(format!("atajo no válido {:?}: {e}", b.keys)))?;
        actions.push((key.id(), b.action));
        keys.push(key);
    }
    Ok((keys, actions))
}

/// Solo cuenta la pulsación (no la suelta) de un atajo conocido.
fn dispatch(actions: &Actions, id: u32, state: HotKeyState) -> Option<HotkeyAction> {
    if state != HotKeyState::Pressed {
        return None;
    }
    actions.iter().find(|(k, _)| *k == id).map(|(_, a)| *a)
}

impl GlobalHotkeys for GlobalHotkeyService {
    fn backend_name(&self) -> &'static str {
        "global-hotkey"
    }

    fn register(&self, bindings: &[HotkeyBinding], on_press: HotkeyHandler) -> Result<(), AdapterError> {
        let (keys, actions) = parse_all(bindings)?;
        let manager = GlobalHotKeyManager::new()
            .map_err(|e| AdapterError::Unsupported(format!("no hay atajos globales en este sistema: {e}")))?;
        manager.register_all(&keys).map_err(|e| {
            AdapterError::Backend(format!("no se pudo registrar el atajo (¿lo usa otra app?): {e}"))
        })?;
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if let Some(action) = dispatch(&actions, e.id(), e.state()) {
                on_press(action);
            }
        }));
        if let Ok(mut slot) = self.manager.lock() {
            *slot = Some(manager);
        }
        tracing::info!(atajos = bindings.len(), "atajos globales registrados");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_defaults_and_maps_ids() {
        let (keys, actions) = parse_all(&HotkeyBinding::defaults()).unwrap();
        assert_eq!(keys.len(), 1);
        let id = keys[0].id();
        assert_eq!(dispatch(&actions, id, HotKeyState::Pressed), Some(HotkeyAction::ToggleClickThrough));
        assert_eq!(dispatch(&actions, id, HotKeyState::Released), None);
        assert_eq!(dispatch(&actions, id.wrapping_add(1), HotKeyState::Pressed), None);
    }

    #[test]
    fn rejects_bad_keys() {
        let bad = [HotkeyBinding { action: HotkeyAction::ToggleClickThrough, keys: "Shift+Nope".into() }];
        assert!(matches!(parse_all(&bad), Err(AdapterError::Unsupported(m)) if m.contains("Nope")));
        let svc = GlobalHotkeyService::new();
        assert_eq!(svc.backend_name(), "global-hotkey");
        assert_eq!(format!("{svc:?}"), "GlobalHotkeyService { active: false }");
    }
}
