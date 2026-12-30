//! Windows: captura con GDI (`BitBlt`) del monitor donde está el cursor, o del pedido por índice.
//!
//! GDI respeta `WDA_EXCLUDEFROMCAPTURE` (Windows 10 2004+), que `cluer-cloak` pone al overlay: la
//! barra de Cluer no sale en la imagen. Los píxeles (BGRA) se pasan a JPEG en `encode.rs`.
//! Más adelante: `Windows.Graphics.Capture` (más rápido, también con HDR).

use std::ffi::c_void;

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, Screenshot},
    ports::ScreenCapturer,
};
use windows::{
    Win32::{
        Foundation::{LPARAM, POINT, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC,
            GetDIBits, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint, ReleaseDC, SRCCOPY, SelectObject,
        },
        UI::WindowsAndMessaging::GetCursorPos,
    },
    core::BOOL,
};

use crate::encode;

#[derive(Debug)]
pub(crate) struct WinCapturer;

fn failed(what: &str) -> AdapterError {
    AdapterError::Backend(format!("captura de pantalla: falló {what}"))
}

/// Rectángulo (en píxeles de escritorio) de un monitor.
fn monitor_rect(monitor: HMONITOR) -> Option<RECT> {
    let mut info =
        MONITORINFO { cbSize: u32::try_from(size_of::<MONITORINFO>()).ok()?, ..Default::default() };
    // SAFETY: `info` es un MONITORINFO válido con `cbSize` puesto; la función solo escribe en él.
    unsafe { GetMonitorInfoW(monitor, &raw mut info) }.as_bool().then_some(info.rcMonitor)
}

/// Monitor bajo el cursor (o el más cercano).
fn active_monitor() -> Option<RECT> {
    let mut p = POINT::default();
    // SAFETY: `p` es un POINT válido donde la función escribe la posición del cursor.
    unsafe { GetCursorPos(&raw mut p) }.ok()?;
    // SAFETY: solo consulta qué monitor contiene el punto; no hay punteros.
    monitor_rect(unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) })
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` es el `&mut Vec<HMONITOR>` que pasa `all_monitors`, vivo durante toda la
    // enumeración (la función no vuelve hasta terminar).
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL::from(true)
}

/// Monitores en el orden de Windows.
fn all_monitors() -> Vec<HMONITOR> {
    let mut list: Vec<HMONITOR> = vec![];
    // SAFETY: `collect` solo usa el puntero a `list`, que vive hasta que `EnumDisplayMonitors` vuelve.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut list as isize)) };
    list
}

/// Copia un rectángulo del escritorio a BGRA (filas de arriba abajo).
fn grab(r: RECT) -> Result<(Vec<u8>, u32, u32), AdapterError> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (width, height) = (
        u32::try_from(w).map_err(|_| failed("el tamaño"))?,
        u32::try_from(h).map_err(|_| failed("el tamaño"))?,
    );
    let len = usize::try_from(u64::from(width) * u64::from(height) * 4).map_err(|_| failed("el tamaño"))?;
    let mut pixels = vec![0u8; len];
    // SAFETY: GDI con recursos propios que se liberan siempre antes de volver (DC de pantalla, DC
    // en memoria y bitmap). `pixels` tiene justo `ancho × alto × 4` bytes, lo que pide `GetDIBits`
    // con 32 bits por píxel y altura negativa (filas de arriba abajo, sin relleno).
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(failed("GetDC"));
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bitmap.into());
        let copied = BitBlt(mem, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT).is_ok();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).unwrap_or(40),
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        SelectObject(mem, old);
        let lines = if copied {
            GetDIBits(
                mem,
                bitmap,
                0,
                height,
                Some(pixels.as_mut_ptr().cast::<c_void>()),
                &raw mut info,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if !copied {
            return Err(failed("BitBlt"));
        }
        if u32::try_from(lines).ok() != Some(height) {
            return Err(failed("GetDIBits"));
        }
    }
    Ok((pixels, width, height))
}

impl ScreenCapturer for WinCapturer {
    fn backend_name(&self) -> &'static str {
        "windows-gdi"
    }

    fn capture(&self, target: &CaptureTarget) -> Result<Screenshot, AdapterError> {
        let rect = match target {
            CaptureTarget::ActiveDisplay => active_monitor(),
            CaptureTarget::Display(i) => {
                all_monitors().get(usize::try_from(*i).unwrap_or(usize::MAX)).copied().and_then(monitor_rect)
            }
        }
        .ok_or_else(|| AdapterError::Backend("no se encontró la pantalla que capturar".into()))?;
        let (bgra, width, height) = grab(rect)?;
        encode::bgra_to_jpeg(&bgra, width, height)
    }
}
