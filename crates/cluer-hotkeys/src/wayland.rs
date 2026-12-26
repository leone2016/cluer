//! Atajos globales en Linux Wayland con el portal `org.freedesktop.portal.GlobalShortcuts`
//! (GNOME 48+, KDE Plasma 5.27+, Hyprland…). En Wayland una app no puede capturar teclas fuera
//! de su ventana: se le **piden** los atajos al escritorio, que la primera vez muestra un diálogo
//! y deja al usuario cambiarlos. Las teclas que pide Cluer son solo una preferencia.
//!
//! El portal es D-Bus asíncrono: vive en un hilo propio con un runtime de tokio de un solo hilo.

use std::sync::{Arc, Mutex};

use ashpd::desktop::{
    Session,
    global_shortcuts::{GlobalShortcuts, NewShortcut, Shortcut},
};
use cluer_domain::{
    AdapterError,
    ports::{GlobalHotkeys, HotkeyAction, HotkeyBinding, HotkeyHandler},
};
use futures::StreamExt;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::portal_keys::{PortalShortcut, plan, trigger};

/// Acciones activas y a quién avisar. Vacío mientras se edita un atajo: el portal sigue pidiendo
/// los mismos, pero sus pulsaciones se ignoran (así no sale el diálogo del sistema otra vez).
#[derive(Default)]
struct Routes {
    actions: Vec<HotkeyAction>,
    on_press: Option<HotkeyHandler>,
}

impl Routes {
    fn deliver(&self, id: &str) {
        let action = HotkeyAction::from_id(id).filter(|a| self.actions.contains(a));
        if let (Some(action), Some(on_press)) = (action, &self.on_press) {
            on_press(action);
        }
    }
}

/// Canal al hilo del portal y lo último que se le pidió.
type Worker = (UnboundedSender<Vec<PortalShortcut>>, Vec<PortalShortcut>);

#[derive(Default)]
pub struct PortalHotkeys {
    routes: Arc<Mutex<Routes>>,
    /// Canal al hilo del portal (se abre en el primer registro) y lo último que se le pidió.
    worker: Mutex<Option<Worker>>,
}

impl std::fmt::Debug for PortalHotkeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let routes = self.routes.lock().map_or(0, |r| r.actions.len());
        let running = self.worker.lock().is_ok_and(|w| w.is_some());
        f.debug_struct("PortalHotkeys").field("routes", &routes).field("running", &running).finish()
    }
}

impl PortalHotkeys {
    pub fn new() -> Self {
        Self::default()
    }
}

fn spawn(routes: Arc<Mutex<Routes>>) -> Result<UnboundedSender<Vec<PortalShortcut>>, AdapterError> {
    let (tx, rx) = unbounded_channel();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| AdapterError::Backend(format!("runtime del portal: {e}")))?;
    std::thread::Builder::new()
        .name("cluer-portal-atajos".into())
        .spawn(move || rt.block_on(run(rx, routes)))
        .map_err(|e| AdapterError::Backend(format!("hilo del portal: {e}")))?;
    Ok(tx)
}

/// Abre una sesión nueva y pide los atajos. Avisa de los que el escritorio no aceptó.
async fn bind(
    portal: &GlobalShortcuts<'static>,
    wanted: &[PortalShortcut],
) -> Result<Session<'static, GlobalShortcuts<'static>>, ashpd::Error> {
    let session = portal.create_session().await?;
    let shortcuts: Vec<NewShortcut> = wanted
        .iter()
        .map(|p| NewShortcut::new(p.id, p.description).preferred_trigger(Some(p.trigger.as_str())))
        .collect();
    let response = portal.bind_shortcuts(&session, &shortcuts, None).await?.response()?;
    let bound: Vec<&str> = response.shortcuts().iter().map(Shortcut::id).collect();
    for p in wanted.iter().filter(|p| !bound.contains(&p.id)) {
        tracing::warn!(atajo = %p.trigger, accion = p.id, "el escritorio no aceptó este atajo");
    }
    for s in response.shortcuts() {
        tracing::debug!(accion = s.id(), teclas = s.trigger_description(), "atajo del portal");
    }
    tracing::info!(atajos = bound.len(), "atajos globales registrados en el portal de Wayland");
    Ok(session)
}

async fn run(mut rx: UnboundedReceiver<Vec<PortalShortcut>>, routes: Arc<Mutex<Routes>>) {
    let portal = match GlobalShortcuts::new().await {
        Ok(p) => p,
        Err(e) => return tracing::warn!(error = %e, "no hay portal GlobalShortcuts: sin atajos globales"),
    };
    let activated = match portal.receive_activated().await {
        Ok(s) => s,
        Err(e) => return tracing::warn!(error = %e, "no se pueden escuchar los atajos del portal"),
    };
    let mut activated = Box::pin(activated);
    let mut session = None;
    loop {
        tokio::select! {
            wanted = rx.recv() => {
                let Some(wanted) = wanted else { break };
                if let Some(old) = session.take() {
                    let _ = Session::close(&old).await;
                }
                match bind(&portal, &wanted).await {
                    Ok(s) => session = Some(s),
                    Err(e) => tracing::warn!(error = %e, "el portal no registró los atajos"),
                }
            }
            event = activated.next() => {
                let Some(event) = event else { break };
                if let Ok(r) = routes.lock() {
                    r.deliver(event.shortcut_id());
                }
            }
        }
    }
}

impl GlobalHotkeys for PortalHotkeys {
    fn backend_name(&self) -> &'static str {
        "xdg-desktop-portal GlobalShortcuts"
    }

    fn register(
        &self,
        bindings: &[HotkeyBinding],
        on_press: HotkeyHandler,
    ) -> Result<Vec<(HotkeyBinding, AdapterError)>, AdapterError> {
        let failed: Vec<(HotkeyBinding, AdapterError)> = bindings
            .iter()
            .filter(|b| !b.keys.is_empty() && trigger(&b.keys).is_none())
            .map(|b| (b.clone(), AdapterError::Unsupported(format!("el portal no entiende {:?}", b.keys))))
            .collect();
        let wanted = plan(bindings);
        if let Ok(mut r) = self.routes.lock() {
            *r = Routes {
                actions: wanted.iter().filter_map(|p| HotkeyAction::from_id(p.id)).collect(),
                on_press: Some(on_press),
            };
        }
        // Lista vacía = pausa (se está editando un atajo): no se toca la sesión del portal.
        if wanted.is_empty() {
            return Ok(failed);
        }
        let mut worker =
            self.worker.lock().map_err(|_| AdapterError::Backend("estado de atajos envenenado".into()))?;
        if worker.as_ref().is_some_and(|(_, last)| *last == wanted) {
            return Ok(failed);
        }
        let tx = match worker.take() {
            Some((tx, _)) if !tx.is_closed() => tx,
            _ => spawn(self.routes.clone())?,
        };
        tx.send(wanted.clone()).map_err(|_| AdapterError::Backend("el hilo del portal terminó".into()))?;
        *worker = Some((tx, wanted));
        Ok(failed)
    }
}
