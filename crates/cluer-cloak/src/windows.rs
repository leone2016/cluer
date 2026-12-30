//! Windows (Win32). La UI extrae el HWND de la superficie GDK (`gdk_win32_surface_get_handle`).
//!
//! `WDA_EXCLUDEFROMCAPTURE` requiere Windows 10 versión 2004 (build 19041) o superior.
//! En versiones anteriores sólo existe `WDA_MONITOR` (la ventana sale en negro).

use std::ffi::c_void;

use cluer_domain::{
    AdapterError,
    ports::{Area, CloakCapabilities, CloakFeature, RawWindow, Support, WindowCloak, WindowRef},
};
use windows::Win32::{
    Foundation::{COLORREF, HWND, POINT, RECT},
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
    },
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, HWND_NOTOPMOST,
            HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            SetLayeredWindowAttributes, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos,
            WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        },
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

#[allow(clippy::needless_pass_by_value)] // se usa como `map_err(win_err)`
fn win_err(e: windows::core::Error) -> AdapterError {
    AdapterError::Backend(e.message())
}

fn area(r: &RECT) -> Area {
    Area {
        x: f64::from(r.left),
        y: f64::from(r.top),
        width: f64::from(r.right - r.left),
        height: f64::from(r.bottom - r.top),
    }
}

/// Estilo extendido `WS_EX_*` como el `isize` que usa `GetWindowLongPtrW` (todos caben en 31 bits).
fn ex_style(bits: u32) -> isize {
    isize::try_from(bits).unwrap_or_default()
}

/// Zona de trabajo y zona entera del monitor.
///
/// # Safety
/// `monitor` debe venir de `MonitorFromWindow`.
unsafe fn monitor_areas(monitor: HMONITOR) -> Option<(Area, Area)> {
    #[allow(clippy::cast_possible_truncation)] // MONITORINFO mide 40 bytes
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: estructura local del tamaño que pide Win32.
    unsafe { GetMonitorInfoW(monitor, &raw mut info) }
        .as_bool()
        .then(|| (area(&info.rcWork), area(&info.rcMonitor)))
}

/// Pone la ventana encima de todo (incluidas otras ventanas `TOPMOST`) sin activarla.
///
/// # Safety
/// `h` debe ser un HWND vivo.
unsafe fn raise_topmost(h: HWND) -> Result<(), AdapterError> {
    // SAFETY: lo garantiza quien llama; solo cambia el orden Z.
    unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
        .map_err(win_err)
}

unsafe fn toggle_ex_style(h: HWND, add: isize, remove: isize, on: bool) {
    // SAFETY: quien llama garantiza que `h` es un HWND vivo; leer y escribir GWL_EXSTYLE no toca memoria nuestra.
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
        // SAFETY: HWND vivo de nuestra ventana; la llamada solo cambia un atributo de la ventana.
        unsafe { SetWindowDisplayAffinity(h, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }
            .map_err(win_err)
    }

    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // SAFETY: HWND vivo de nuestra ventana; sin mover ni redimensionar, solo cambia el orden Z.
        unsafe { SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }
            .map_err(win_err)
    }

    fn set_hidden_from_taskbar(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        // SAFETY: HWND vivo de nuestra ventana.
        unsafe { toggle_ex_style(h, ex_style(WS_EX_TOOLWINDOW.0), ex_style(WS_EX_APPWINDOW.0), on) };
        Ok(())
    }

    fn set_click_through(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        // `WS_EX_TRANSPARENT` solo deja pasar los clics en una ventana `WS_EX_LAYERED`. Una ventana
        // layered sin atributos no se dibuja, así que se le da opacidad total una vez y se deja
        // así; al apagar solo se quita `WS_EX_TRANSPARENT` (se cambia cada 60 ms según el puntero).
        // SAFETY: HWND vivo de nuestra ventana; solo se leen y cambian sus estilos.
        unsafe {
            if on && GetWindowLongPtrW(h, GWL_EXSTYLE) & ex_style(WS_EX_LAYERED.0) == 0 {
                toggle_ex_style(h, ex_style(WS_EX_LAYERED.0), 0, true);
                SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA).map_err(win_err)?;
            }
            toggle_ex_style(h, ex_style(WS_EX_TRANSPARENT.0), 0, on);
        }
        Ok(())
    }

    fn pointer_position(&self, w: &WindowRef) -> Option<(f64, f64)> {
        let h = hwnd(w).ok()?;
        let mut p = POINT::default();
        // SAFETY: HWND vivo de nuestra ventana; `p` es local. El puntero se lee aunque los clics atraviesen.
        let dpi = unsafe {
            GetCursorPos(&raw mut p).ok()?;
            if !ScreenToClient(h, &raw mut p).as_bool() {
                return None;
            }
            GetDpiForWindow(h)
        };
        // GTK trabaja en píxeles lógicos: físicos ÷ escala (96 ppp = 100 %).
        let scale = if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 };
        Some((f64::from(p.x) / scale, f64::from(p.y) / scale))
    }

    fn reassert_overlay(&self, w: &WindowRef) -> Result<Option<String>, AdapterError> {
        let h = hwnd(w)?;
        // SAFETY: HWND vivo de nuestra ventana; el de primer plano solo se lee (puede ser nulo).
        unsafe {
            if GetWindowLongPtrW(h, GWL_EXSTYLE) & ex_style(WS_EX_TOPMOST.0) == 0 {
                raise_topmost(h)?;
                return Ok(Some("había perdido «siempre encima»".into()));
            }
            // Una app a pantalla completa (sin bordes, que tapa su monitor entero) puede ser
            // TOPMOST también y quedar delante: se vuelve a subir el overlay sin quitarle el foco.
            let front = GetForegroundWindow();
            if front.is_invalid() || front == h {
                return Ok(None);
            }
            let mut rect = RECT::default();
            let covering = GetWindowRect(front, &raw mut rect).is_ok()
                && monitor_areas(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST))
                    .is_some_and(|(_, whole)| area(&rect).covers(&whole));
            if covering {
                raise_topmost(h)?;
                return Ok(Some("encima de una app a pantalla completa".into()));
            }
        }
        Ok(None)
    }

    fn move_by(&self, w: &WindowRef, delta: (f64, f64)) -> Result<(), AdapterError> {
        let h = hwnd(w)?;
        let mut rect = RECT::default();
        // SAFETY: HWND vivo de nuestra ventana; las estructuras son locales y del tamaño que pide Win32.
        unsafe {
            GetWindowRect(h, &raw mut rect).map_err(win_err)?;
            let now = area(&rect);
            let next = match monitor_areas(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) {
                Some((work, _)) => now.moved_within(delta, &work),
                None => Area { x: now.x + delta.0, y: now.y + delta.1, ..now },
            };
            #[allow(clippy::cast_possible_truncation)] // píxeles de pantalla: caben en i32
            let (x, y) = (next.x.round() as i32, next.y.round() as i32);
            SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).map_err(win_err)
        }
    }

    fn disable_animations(&self, _w: &WindowRef) -> Result<(), AdapterError> {
        Err(AdapterError::NotImplemented("DwmSetWindowAttribute(DWMWA_TRANSITIONS_FORCEDISABLED)"))
    }
}
