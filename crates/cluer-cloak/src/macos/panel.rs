//! Hace que la ventana de GTK cuente como panel no activante.
//!
//! En macOS 26 y posteriores, una `NSWindow` normal nunca se muestra sobre otra app a pantalla
//! completa, aunque tenga `CanJoinAllSpaces | FullScreenAuxiliary`: el `WindowServer` solo lo
//! permite a paneles no activantes (así lo hacen Cluely, `tauri-nspanel`…).
//!
//! No se cambia la clase de la ventana (GTK usa la suya, `GdkMacosWindow`, y macOS la envuelve
//! con KVO). En `NSWindow`, `_setNonactivatingPanel:` no hace nada si la ventana no es un panel:
//! lo decide `_isNonactivatingPanel`. Se añade ese método a `GdkMacosWindow` y responde que sí
//! **solo para el overlay** (se compara la dirección); para el resto, lo de siempre. Después se
//! piden de nuevo las marcas de la ventana al `WindowServer`. Son métodos privados: se usan solo
//! si existen. `CLUER_NO_PANEL=1` lo desactiva.

use std::sync::atomic::{AtomicUsize, Ordering};

use objc2::{
    ClassType, ffi, msg_send,
    runtime::{AnyClass, AnyObject, Bool, Imp, Sel},
    sel,
};
use objc2_app_kit::NSWindow;

/// Dirección de la ventana del overlay (0 = ninguna).
static OVERLAY: AtomicUsize = AtomicUsize::new(0);

/// `_isNonactivatingPanel` de `GdkMacosWindow`: sí para el overlay; para las demás, lo de `NSWindow`.
extern "C-unwind" fn is_nonactivating(this: &AnyObject, _cmd: Sel) -> Bool {
    if std::ptr::from_ref(this).addr() == OVERLAY.load(Ordering::Relaxed) {
        return Bool::YES;
    }
    // SAFETY: la implementación original de NSWindow, con el mismo objeto.
    let yes: bool = unsafe { msg_send![super(this, NSWindow::class()), _isNonactivatingPanel] };
    Bool::new(yes)
}

fn responds(win: &NSWindow, sel: Sel) -> bool {
    // SAFETY: `respondsToSelector:` es público y no tiene efectos.
    unsafe { msg_send![win, respondsToSelector: sel] }
}

/// La clase `GdkMacosWindow` de la ventana (por debajo de la de KVO, si la hay).
fn gtk_class(win: &NSWindow) -> Option<&'static AnyClass> {
    let obj: *const AnyObject = std::ptr::from_ref(win).cast();
    // SAFETY: lectura de la clase de un objeto vivo.
    let mut cls = unsafe { ffi::object_getClass(obj).as_ref() };
    while let Some(c) = cls {
        if c.name() == c"GdkMacosWindow" {
            return Some(c);
        }
        cls = c.superclass();
    }
    None
}

/// Marca la ventana como panel no activante. Devuelve qué cambió (vacío si ya lo estaba).
///
/// # Safety
/// Hilo principal, con una `NSWindow` viva.
pub(super) unsafe fn make_nonactivating(win: &NSWindow) -> Vec<&'static str> {
    if std::env::var_os("CLUER_NO_PANEL").is_some() {
        return vec![];
    }
    let mut changed = vec![];
    if !responds(win, sel!(_isNonactivatingPanel)) {
        return changed;
    }
    // SAFETY: existe (comprobado) y devuelve BOOL (`B16@0:8`).
    let already: bool = unsafe { msg_send![win, _isNonactivatingPanel] };
    if !already {
        let Some(gtk) = gtk_class(win) else { return changed };
        OVERLAY.store(std::ptr::from_ref(win).addr(), Ordering::Relaxed);
        // SAFETY: se añade a GdkMacosWindow (que no lo redefine) un método con la firma original;
        // si ya estaba añadido, `class_addMethod` no hace nada.
        unsafe {
            let imp =
                std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel) -> Bool, Imp>(is_nonactivating);
            ffi::class_addMethod(
                std::ptr::from_ref(gtk).cast_mut(),
                sel!(_isNonactivatingPanel),
                imp,
                c"B16@0:8".as_ptr(),
            );
        }
        changed.push("panel no activante");
    }
    if responds(win, sel!(_preventsActivation)) && responds(win, sel!(_setPreventsActivation:)) {
        // SAFETY: existen (comprobado) y sus tipos son `BOOL` / `void (BOOL)`.
        unsafe {
            let on: bool = msg_send![win, _preventsActivation];
            if !on {
                let _: () = msg_send![win, _setPreventsActivation: true];
                changed.push("no activa la app al hacer clic");
            }
        }
    }
    if !changed.is_empty() && responds(win, sel!(_setWindowTag)) {
        // SAFETY: existe (comprobado), sin argumentos ni resultado (`v16@0:8`).
        unsafe {
            let _: () = msg_send![win, _setWindowTag];
        }
    }
    changed
}
