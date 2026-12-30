//! HWND de la ventana en Windows.
//!
//! Sin el crate `gdk4-win32`: su versión 0.9 enlaza `gdk_win32_display_get_win32hcursor`, que
//! GTK 4.24 ya no exporta, y el `.exe` no llegaba a enlazar. Solo hacen falta dos funciones de
//! GTK, que siguen ahí (comprobado en la DLL de gvsbuild 2026.12.0).

use cluer_domain::ports::RawWindow;
use relm4::gtk::{
    self, gdk,
    glib::{
        self,
        translate::{ToGlibPtr, from_glib},
    },
    prelude::*,
};

// Las exporta la DLL de GTK 4, que `gtk4-sys` ya enlaza.
unsafe extern "C" {
    fn gdk_win32_surface_get_type() -> glib::ffi::GType;
    fn gdk_win32_surface_get_handle(surface: *mut gdk::ffi::GdkSurface) -> *mut std::ffi::c_void;
}

/// HWND de la superficie GDK (sólo existe después de `realize`).
pub(crate) fn raw(window: &gtk::Window) -> RawWindow {
    let Some(surface) = window.surface() else { return RawWindow::Unknown };
    // SAFETY: función de registro de tipo de GTK, sin argumentos; GTK ya está iniciado.
    let win32: glib::Type = unsafe { from_glib(gdk_win32_surface_get_type()) };
    if !surface.type_().is_a(win32) {
        return RawWindow::Unknown;
    }
    // SAFETY: `surface` es una `GdkWin32Surface` (comprobado arriba) y sigue viva mientras dura
    // la llamada; la función solo lee su HWND.
    let hwnd = unsafe { gdk_win32_surface_get_handle(surface.to_glib_none().0) };
    if hwnd.is_null() { RawWindow::Unknown } else { RawWindow::Win32(hwnd as isize) }
}
