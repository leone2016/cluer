//! Windows (Win32). La UI extrae el HWND de la superficie GDK (`gdk4-win32`).
//!
//! `WDA_EXCLUDEFROMCAPTURE` requiere Windows 10 versión 2004 (build 19041) o superior.
//! En versiones anteriores sólo existe `WDA_MONITOR` (la ventana sale en negro).

use std::ffi::c_void;

use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef},
};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    },
};

#[derive(Debug)]
pub(crate) struct WinCloak;

fn hwnd(w: &WindowRef) -> Result<HWND, AdapterError> {
    match w.raw {
        RawWindow::Win32(h) => Ok(HWND(h as *mut c_void)),
        other => Err(AdapterError::Backend(format!("se esperaba HWND, llegó {other:?}"))),
    }
}

fn win_err(e: windows::core::Error) -> AdapterError {
    AdapterError::Backend(e.message().to_string())
}

unsafe fn toggle_ex_style(h: HWND, add: isize, remove: isize, on: bool) {
    unsafe {
        let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let new = if on { (cur | add) & !remove } else { (cur & !add) | remove };
        SetWindowLongPtrW(h, GWL_EXSTYLE, new);
    }
}

impl WindowCloak for WinCloak {
    fn capabilities(&self) -> CloakCapabilities {
        CloakCapabilities {
            platform: "windows",
            features: vec![
                (CloakFeature::ExcludeFromCapture, Support::Partial("requiere Windows 10 2004+".into())),
                (CloakFeature::AlwaysOnTop, Support::Full),
                (CloakFeature::HideFromTaskbar, Support::Full),
                (CloakFeature::ClickThrough, Support::Full),
                (
                    CloakFeature::NoAnimations,
                    Support::Partial("DWM: usar DWMWA_TRANSITIONS_FORCEDISABLED (pendiente)".into()),
                ),
            ],
        }
    }

    fn set_excluded_from_capture(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        unsafe { SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }
            .map_err(win_err)
    }

    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe { SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
            .map_err(win_err)
    }

    fn set_hidden_from_taskbar(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        unsafe { toggle_ex_style(h, WS_EX_TOOLWINDOW.0 as isize, WS_EX_APPWINDOW.0 as isize, on) };
        Ok(())
    }

    fn set_click_through(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        unsafe { toggle_ex_style(h, (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize, 0, on) };
        Ok(())
    }

    fn disable_animations(&self, _w: &WindowRef) -> Result<(), AdapterError> {
        Err(AdapterError::NotImplemented("DwmSetWindowAttribute(DWMWA_TRANSITIONS_FORCEDISABLED)"))
    }
}
