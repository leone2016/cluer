//! Linux X11 vía `x11rb` (EWMH: `_NET_WM_STATE_ABOVE`, `_NET_WM_STATE_SKIP_TASKBAR`;
//! extensión SHAPE para click-through).

use cluer_domain::{
    AdapterError,
    ports::{Area, CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef},
};
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, StackMode,
        },
    },
};

#[derive(Debug, Default)]
pub(crate) struct X11Cloak;

fn xid(w: &WindowRef) -> Result<u32, AdapterError> {
    match w.raw {
        RawWindow::X11(x) => u32::try_from(x).map_err(be),
        other => Err(AdapterError::Backend(format!("se esperaba XID, llegó {other:?}"))),
    }
}

fn be<E: std::fmt::Display>(e: E) -> AdapterError {
    AdapterError::Backend(e.to_string())
}

/// Envía `_NET_WM_STATE` (add/remove) al window manager.
fn set_wm_state(win: u32, atoms: &[&str], on: bool) -> Result<(), AdapterError> {
    let (conn, screen_num) = x11rb::connect(None).map_err(be)?;
    let root = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| AdapterError::Backend("pantalla X11 no encontrada".into()))?
        .root;
    let intern = |name: &str| -> Result<u32, AdapterError> {
        Ok(conn.intern_atom(false, name.as_bytes()).map_err(be)?.reply().map_err(be)?.atom)
    };
    let net_wm_state = intern("_NET_WM_STATE")?;
    for a in atoms {
        let atom = intern(a)?;
        let action = u32::from(on); // 1 = _NET_WM_STATE_ADD, 0 = REMOVE
        let ev = ClientMessageEvent::new(32, win, net_wm_state, [action, atom, 0, 1, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev)
            .map_err(be)?;
    }
    conn.flush().map_err(be)?;
    Ok(())
}

/// Átomos de una propiedad de tipo lista de átomos (`_NET_WM_STATE`) o la ventana de `_NET_ACTIVE_WINDOW`.
fn atoms_of(conn: &impl Connection, win: u32, prop: u32, kind: AtomEnum) -> Result<Vec<u32>, AdapterError> {
    let reply = conn.get_property(false, win, prop, kind, 0, 64).map_err(be)?.reply().map_err(be)?;
    Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
}

/// Comprueba que el overlay sigue «encima» y que no lo tapa una app a pantalla completa.
fn reassert(win: u32) -> Result<Option<String>, AdapterError> {
    let (conn, screen_num) = x11rb::connect(None).map_err(be)?;
    let root = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| AdapterError::Backend("pantalla X11 no encontrada".into()))?
        .root;
    let intern = |name: &str| -> Result<u32, AdapterError> {
        Ok(conn.intern_atom(false, name.as_bytes()).map_err(be)?.reply().map_err(be)?.atom)
    };
    let (state, above, full, active) = (
        intern("_NET_WM_STATE")?,
        intern("_NET_WM_STATE_ABOVE")?,
        intern("_NET_WM_STATE_FULLSCREEN")?,
        intern("_NET_ACTIVE_WINDOW")?,
    );
    if !atoms_of(&conn, win, state, AtomEnum::ATOM)?.contains(&above) {
        set_wm_state(win, &["_NET_WM_STATE_ABOVE", "_NET_WM_STATE_STICKY"], true)?;
        return Ok(Some("había perdido «siempre encima»".into()));
    }
    let front = atoms_of(&conn, root, active, AtomEnum::WINDOW)?.first().copied().unwrap_or(x11rb::NONE);
    if front == x11rb::NONE || front == win || !atoms_of(&conn, front, state, AtomEnum::ATOM)?.contains(&full)
    {
        return Ok(None);
    }
    // La app activa está a pantalla completa: muchos WM la ponen por encima de la capa «encima».
    conn.configure_window(win, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE)).map_err(be)?;
    conn.flush().map_err(be)?;
    Ok(Some("encima de una app a pantalla completa".into()))
}

impl WindowCloak for X11Cloak {
    fn capabilities(&self) -> CloakCapabilities {
        CloakCapabilities {
            platform: "linux-x11",
            features: vec![
                (
                    CloakFeature::ExcludeFromCapture,
                    Support::Unsupported("X11 no tiene exclusión de captura".into()),
                ),
                (CloakFeature::AlwaysOnTop, Support::Partial("depende de que el WM respete EWMH".into())),
                (CloakFeature::HideFromTaskbar, Support::Partial("depende de que el WM respete EWMH".into())),
                (CloakFeature::ClickThrough, Support::Full),
                (CloakFeature::NoAnimations, Support::Unsupported("lo decide el compositor".into())),
            ],
        }
    }

    fn set_excluded_from_capture(&self, _: &WindowRef, _: bool) -> Result<(), AdapterError> {
        Err(AdapterError::Unsupported("X11 no permite excluir ventanas de la captura".into()))
    }

    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        set_wm_state(xid(w)?, &["_NET_WM_STATE_ABOVE", "_NET_WM_STATE_STICKY"], on)
    }

    fn set_hidden_from_taskbar(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        set_wm_state(xid(w)?, &["_NET_WM_STATE_SKIP_TASKBAR", "_NET_WM_STATE_SKIP_PAGER"], on)
    }

    fn set_click_through(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let win = xid(w)?;
        let (conn, _) = x11rb::connect(None).map_err(be)?;
        if on {
            // Región de input vacía: los clics atraviesan la ventana.
            conn.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                x11rb::protocol::xproto::ClipOrdering::UNSORTED,
                win,
                0,
                0,
                &[],
            )
            .map_err(be)?;
        } else {
            conn.shape_mask(shape::SO::SET, shape::SK::INPUT, win, 0, 0, x11rb::NONE).map_err(be)?;
        }
        conn.flush().map_err(be)?;
        Ok(())
    }

    fn move_by(&self, w: &WindowRef, delta: (f64, f64)) -> Result<(), AdapterError> {
        let win = xid(w)?;
        let (conn, screen_num) = x11rb::connect(None).map_err(be)?;
        let screen = conn
            .setup()
            .roots
            .get(screen_num)
            .ok_or_else(|| AdapterError::Backend("pantalla X11 no encontrada".into()))?;
        let root = screen.root;
        let bounds = Area {
            x: 0.0,
            y: 0.0,
            width: f64::from(screen.width_in_pixels),
            height: f64::from(screen.height_in_pixels),
        };
        let geo = conn.get_geometry(win).map_err(be)?.reply().map_err(be)?;
        let pos = conn.translate_coordinates(win, root, 0, 0).map_err(be)?.reply().map_err(be)?;
        let now = Area {
            x: f64::from(pos.dst_x),
            y: f64::from(pos.dst_y),
            width: f64::from(geo.width),
            height: f64::from(geo.height),
        };
        let next = now.moved_within(delta, &bounds);
        #[allow(clippy::cast_possible_truncation)] // píxeles de pantalla: caben en i32
        let aux = ConfigureWindowAux::new().x(next.x.round() as i32).y(next.y.round() as i32);
        conn.configure_window(win, &aux).map_err(be)?;
        conn.flush().map_err(be)?;
        Ok(())
    }

    fn reassert_overlay(&self, w: &WindowRef) -> Result<Option<String>, AdapterError> {
        reassert(xid(w)?)
    }

    fn disable_animations(&self, _: &WindowRef) -> Result<(), AdapterError> {
        Err(AdapterError::Unsupported("las animaciones las controla el compositor".into()))
    }
}
