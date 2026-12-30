//! # cluer-hotkeys
//!
//! Atajos globales con [`global-hotkey`](https://docs.rs/global-hotkey), que ya separa cada SO:
//!
//! | SO | Mecanismo | Permisos |
//! |---|---|---|
//! | 🍎 macOS | `RegisterEventHotKey` (Carbon) | ninguno |
//! | 🪟 Windows | `RegisterHotKey` | ninguno |
//! | 🐧 Linux X11 | `XGrabKey` | ninguno |
//! | 🐧 Linux Wayland | portal `GlobalShortcuts` ([`PortalHotkeys`], `wayland.rs`) | diálogo del escritorio la primera vez |
//!
//! [`platform`] elige el que toca. Si el registro falla, la UI debe ofrecer una alternativa
//! (p. ej. click-through con tiempo).

mod portal_keys;
#[cfg(target_os = "linux")]
mod wayland;

use std::{
    cell::RefCell,
    sync::{Arc, Mutex, OnceLock},
};

use cluer_domain::{
    AdapterError,
    ports::{GlobalHotkeys, HotkeyAction, HotkeyBinding, HotkeyHandler},
};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};

/// Gestor del crate + atajos registrados ahora (para quitarlos al volver a registrar).
type Registered = (GlobalHotKeyManager, Vec<HotKey>);

thread_local! {
    /// Mientras viva el gestor, los atajos siguen registrados. Vive en el hilo que registra (el de
    /// la interfaz): en Windows el gestor es una ventana oculta que no puede cambiar de hilo (no es
    /// `Send`), y sus mensajes llegan al bucle de ese hilo.
    static REGISTERED: RefCell<Option<Registered>> = const { RefCell::new(None) };
}

/// A quién llega cada pulsación. Se cambia en cada registro: el crate solo acepta **un**
/// manejador de eventos en toda la vida del proceso (los siguientes los ignora sin avisar).
#[derive(Default)]
struct Routes {
    actions: Actions,
    on_press: Option<HotkeyHandler>,
}

impl Routes {
    fn deliver(&self, id: u32, state: HotKeyState) {
        if let (Some(action), Some(on_press)) = (dispatch(&self.actions, id, state), &self.on_press) {
            on_press(action);
        }
    }
}

#[derive(Default)]
pub struct GlobalHotkeyService {
    routes: Arc<Mutex<Routes>>,
    handler_installed: OnceLock<()>,
}

impl std::fmt::Debug for GlobalHotkeyService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let active = REGISTERED.with_borrow(Option::is_some);
        let routes = self.routes.lock().map_or(0, |r| r.actions.len());
        f.debug_struct("GlobalHotkeyService")
            .field("active", &active)
            .field("routes", &routes)
            .field("handler_installed", &self.handler_installed.get().is_some())
            .finish()
    }
}

impl GlobalHotkeyService {
    pub fn new() -> Self {
        Self::default()
    }
}

pub use portal_keys::{
    PortalShortcut, description as portal_description, plan as portal_plan, trigger as portal_trigger,
};
#[cfg(target_os = "linux")]
pub use wayland::PortalHotkeys;

/// En Wayland (sin forzar GTK a X11) los atajos se piden al portal; en el resto, `global-hotkey`.
pub fn use_portal(wayland_display: bool, gdk_backend: Option<&str>) -> bool {
    wayland_display && !gdk_backend.is_some_and(|b| b.trim_start().starts_with("x11"))
}

/// El servicio de atajos de este sistema.
pub fn platform() -> Box<dyn GlobalHotkeys> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let backend = std::env::var("GDK_BACKEND").ok();
    #[cfg(target_os = "linux")]
    if use_portal(wayland, backend.as_deref()) {
        return Box::new(PortalHotkeys::new());
    }
    let _ = (wayland, backend);
    Box::new(GlobalHotkeyService::new())
}

/// Id del atajo en el crate → acción.
type Actions = Vec<(u32, HotkeyAction)>;

/// Convierte un atajo del dominio al del crate.
fn parse(b: &HotkeyBinding) -> Result<HotKey, AdapterError> {
    b.keys.parse().map_err(|e| AdapterError::Unsupported(format!("atajo no válido {:?}: {e}", b.keys)))
}

/// Solo cuenta la pulsación (no la suelta) de un atajo conocido.
fn dispatch(actions: &Actions, id: u32, state: HotKeyState) -> Option<HotkeyAction> {
    if state != HotKeyState::Pressed {
        return None;
    }
    actions.iter().find(|(k, _)| *k == id).map(|(_, a)| *a)
}

/// Lo que sale de registrar uno a uno.
struct Outcome {
    actions: Actions,
    keys: Vec<HotKey>,
    failed: Vec<(HotkeyBinding, AdapterError)>,
}

/// Registra uno a uno; los que fallan no impiden los demás. Los que no tienen teclas se saltan.
fn register_each(
    bindings: &[HotkeyBinding],
    mut add: impl FnMut(HotKey) -> Result<(), AdapterError>,
) -> Outcome {
    let mut out = Outcome { actions: vec![], keys: vec![], failed: vec![] };
    for b in bindings.iter().filter(|b| !b.keys.is_empty()) {
        match parse(b).and_then(|key| add(key).map(|()| key)) {
            Ok(key) => {
                out.actions.push((key.id(), b.action));
                out.keys.push(key);
            }
            Err(e) => out.failed.push((b.clone(), e)),
        }
    }
    out
}

impl GlobalHotkeys for GlobalHotkeyService {
    fn backend_name(&self) -> &'static str {
        "global-hotkey"
    }

    fn register(
        &self,
        bindings: &[HotkeyBinding],
        on_press: HotkeyHandler,
    ) -> Result<Vec<(HotkeyBinding, AdapterError)>, AdapterError> {
        let manager = match REGISTERED.take() {
            Some((manager, old)) => {
                if let Err(e) = manager.unregister_all(&old) {
                    tracing::warn!(error = %e, "no se pudieron quitar los atajos anteriores");
                }
                manager
            }
            None => GlobalHotKeyManager::new().map_err(|e| {
                AdapterError::Unsupported(format!("no hay atajos globales en este sistema: {e}"))
            })?,
        };
        let Outcome { actions, keys, failed } = register_each(bindings, |key| {
            manager
                .register(key)
                .map_err(|e| AdapterError::Backend(format!("no se pudo registrar (¿lo usa otra app?): {e}")))
        });
        for (b, e) in &failed {
            tracing::warn!(atajo = %b.keys, error = %e, "atajo global no disponible");
        }
        if let Ok(mut routes) = self.routes.lock() {
            *routes = Routes { actions, on_press: Some(on_press) };
        }
        let routes = Arc::clone(&self.routes);
        self.handler_installed.get_or_init(|| {
            GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                if let Ok(r) = routes.lock() {
                    r.deliver(e.id(), e.state());
                }
            }));
        });
        tracing::info!(atajos = keys.len(), "atajos globales registrados");
        REGISTERED.set(Some((manager, keys)));
        Ok(failed)
    }
}

#[cfg(test)]
mod tests {
    use cluer_domain::ports::Direction;

    use super::*;

    #[test]
    fn registers_defaults_and_maps_ids() {
        let all = HotkeyBinding::defaults();
        let Outcome { actions, keys, failed } = register_each(&all, |_| Ok(()));
        assert_eq!(failed, [] as [(cluer_domain::ports::HotkeyBinding, cluer_domain::AdapterError); 0]);
        assert_eq!(actions.len(), all.len());
        assert_eq!(keys.len(), all.len());
        let id = parse(&all[0]).unwrap().id();
        assert_eq!(dispatch(&actions, id, HotKeyState::Pressed), Some(HotkeyAction::ToggleOverlay));
        assert_eq!(dispatch(&actions, id, HotKeyState::Released), None);
        let left = all.iter().find(|b| b.action == HotkeyAction::Move(Direction::Left)).unwrap();
        let left_id = parse(left).unwrap().id();
        assert_eq!(
            dispatch(&actions, left_id, HotKeyState::Pressed),
            Some(HotkeyAction::Move(Direction::Left))
        );
    }

    #[test]
    fn routes_follow_the_latest_registration() {
        use std::sync::mpsc;
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let mut routes = Routes::default();
        routes.deliver(1, HotKeyState::Pressed); // sin manejador: no pasa nada
        routes.actions = vec![(7, HotkeyAction::Ask)];
        routes.on_press = Some(Box::new(move |a| tx.lock().unwrap().send(a).unwrap()));
        routes.deliver(7, HotKeyState::Pressed);
        routes.deliver(7, HotKeyState::Released);
        routes.deliver(8, HotKeyState::Pressed);
        // Se cambia el atajo: el mismo manejador ve el id nuevo.
        routes.actions = vec![(8, HotkeyAction::Ask)];
        routes.deliver(8, HotKeyState::Pressed);
        routes.deliver(7, HotKeyState::Pressed);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [HotkeyAction::Ask, HotkeyAction::Ask]);
    }

    #[test]
    fn one_failure_keeps_the_rest() {
        let mut all = HotkeyBinding::defaults();
        all.push(HotkeyBinding { action: HotkeyAction::Ask, keys: "Shift+Nope".into() });
        all.push(HotkeyBinding { action: HotkeyAction::NewChat, keys: String::new() });
        let busy = parse(&all[1]).unwrap().id();
        let Outcome { actions, failed, .. } = register_each(&all, |k| {
            if k.id() == busy { Err(AdapterError::Backend("ocupado".into())) } else { Ok(()) }
        });
        assert_eq!(actions.len(), all.len() - 3, "uno ocupado, uno inválido y uno sin teclas");
        assert_eq!(failed.len(), 2);
        assert!(matches!(&failed[1].1, AdapterError::Unsupported(m) if m.contains("Nope")));
        let svc = GlobalHotkeyService::new();
        assert_eq!(svc.backend_name(), "global-hotkey");
        assert_eq!(
            format!("{svc:?}"),
            "GlobalHotkeyService { active: false, routes: 0, handler_installed: false }"
        );
    }

    #[test]
    fn picks_the_portal_only_on_real_wayland() {
        assert!(super::use_portal(true, None));
        assert!(super::use_portal(true, Some("wayland")));
        assert!(!super::use_portal(true, Some("x11")), "GTK forzado a XWayland: valen las capturas X11");
        assert!(!super::use_portal(false, None));
        assert_ne!(super::platform().backend_name(), "");
    }
}
