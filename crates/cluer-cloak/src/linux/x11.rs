//! Linux X11 vía `x11rb` (EWMH: `_NET_WM_STATE_ABOVE`, `_NET_WM_STATE_SKIP_TASKBAR`;
//! extensión SHAPE para click-through).

use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef},
};
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{ClientMessageEvent, ConnectionExt as _, EventMask},
    },
};

#[derive(Debug, Default)]
pub(crate) struct X11Cloak;

fn xid(w: &WindowRef) -> Result<u32, AdapterError> {
    match w.raw {
        RawWindow::X11(x) => Ok(x as u32),
        other => Err(AdapterError::Backend(format!("se esperaba XID, llegó {other:?}"))),
    }
}

fn be<E: std::fmt::Display>(e: E) -> AdapterError {
    AdapterError::Backend(e.to_string())
}

/// Envía `_NET_WM_STATE` (add/remove) al window manager.
fn set_wm_state(win: u32, atoms: &[&str], on: bool) -> Result<(), AdapterError> {
    let (conn, screen_num) = x11rb::connect(None).map_err(be)?;
    let root = conn.setup().roots[screen_num].root;
    let intern = |name: &str| -> Result<u32, AdapterError> {
        Ok(conn.intern_atom(false, name.as_bytes()).map_err(be)?.reply().map_err(be)?.atom)
    };
    let net_wm_state = intern("_NET_WM_STATE")?;
    for a in atoms {
        let atom = intern(a)?;
        let action = if on { 1u32 } else { 0u32 }; // 1 = _NET_WM_STATE_ADD, 0 = REMOVE
        let ev = ClientMessageEvent::new(32, win, net_wm_state, [action, atom, 0, 1, 0]);
        conn.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev)
            .map_err(be)?;
    }
    conn.flush().map_err(be)?;
    Ok(())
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

    fn disable_animations(&self, _: &WindowRef) -> Result<(), AdapterError> {
        Err(AdapterError::Unsupported("las animaciones las controla el compositor".into()))
    }
}
