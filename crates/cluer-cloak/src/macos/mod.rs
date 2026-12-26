//! macOS (`AppKit`). GTK4 crea una `NSWindow` por cada `gtk::Window`; la localizamos
//! por título dentro de `NSApp.windows` y ajustamos sus propiedades nativas.
//!
//! Todas las llamadas deben hacerse en el hilo principal (el de GTK en macOS);
//! `MainThreadMarker` lo garantiza en tiempo de ejecución.
#![allow(unused_unsafe)] // según la versión de objc2 algunos setters son `unsafe` y otros no

mod panel;

use cluer_domain::{
    AdapterError,
    ports::{Area, CloakCapabilities, CloakFeature, Support, WindowCloak, WindowRef},
};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSWindow, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowSharingType,
};

/// `kCGScreenSaverWindowLevel`: por encima de apps a pantalla completa.
const SCREEN_SAVER_LEVEL: isize = 1000;
const NORMAL_LEVEL: isize = 0;

#[derive(Debug, Default)]
pub(crate) struct MacCloak;

fn main_thread() -> Result<MainThreadMarker, AdapterError> {
    MainThreadMarker::new()
        .ok_or_else(|| AdapterError::Backend("cloak de macOS llamado fuera del hilo principal".into()))
}

fn with_window(w: &WindowRef, f: impl FnOnce(&NSWindow)) -> Result<(), AdapterError> {
    let app = NSApplication::sharedApplication(main_thread()?);
    let found: Option<Retained<NSWindow>> =
        app.windows().iter().find(|win| win.title().to_string() == w.title);
    let win = found
        .ok_or_else(|| AdapterError::Backend(format!("no se encontró NSWindow con título {:?}", w.title)))?;
    f(&win);
    Ok(())
}

/// Panel no activante: puede ir sobre otra app a pantalla completa. Devuelve qué hubo que cambiar.
///
/// # Safety
/// Hilo principal, con una `NSWindow` viva.
unsafe fn ensure_panel(win: &NSWindow) -> Vec<String> {
    // SAFETY: lo garantiza quien llama.
    unsafe { panel::make_nonactivating(win) }.into_iter().map(str::to_owned).collect()
}

/// En todos los Spaces, también sobre apps a pantalla completa, y quieta en Mission Control.
fn overlay_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
}

fn capture_note() -> String {
    "oculta de screencapture/QuickTime/Zoom/Meet; ScreenCaptureKit en macOS 15+ \
     puede ignorarlo según la app que capture: verificar por versión"
        .into()
}

impl WindowCloak for MacCloak {
    fn capabilities(&self) -> CloakCapabilities {
        CloakCapabilities {
            platform: "macos",
            features: vec![
                (CloakFeature::ExcludeFromCapture, Support::Partial(capture_note())),
                (CloakFeature::AlwaysOnTop, Support::Full),
                (CloakFeature::HideFromTaskbar, Support::Full),
                (CloakFeature::ClickThrough, Support::Full),
                (CloakFeature::NoAnimations, Support::Full),
            ],
        }
    }

    fn set_excluded_from_capture(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let kind = if on { NSWindowSharingType::None } else { NSWindowSharingType::ReadOnly };
        // SAFETY: setter de AppKit sobre una NSWindow viva, en el hilo principal (with_window).
        with_window(w, |win| unsafe { win.setSharingType(kind) })
    }

    fn set_always_on_top(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let (level, behavior) = if on {
            (SCREEN_SAVER_LEVEL, overlay_behavior())
        } else {
            (NORMAL_LEVEL, NSWindowCollectionBehavior::Default)
        };
        // SAFETY: setters de AppKit sobre una NSWindow viva, en el hilo principal.
        with_window(w, |win| unsafe {
            if on {
                for change in ensure_panel(win) {
                    tracing::info!(%change, "overlay");
                }
            }
            win.setLevel(level);
            win.setCollectionBehavior(behavior);
        })
    }

    /// En macOS "ocultar de la barra" = sin icono en el Dock (política Accessory).
    /// Afecta a toda la app, no a una ventana.
    fn set_hidden_from_taskbar(&self, _w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        let app = NSApplication::sharedApplication(main_thread()?);
        let policy = if on {
            NSApplicationActivationPolicy::Accessory
        } else {
            NSApplicationActivationPolicy::Regular
        };
        // SAFETY: llamada a NSApplication en el hilo principal (MainThreadMarker obtenido arriba).
        let ok = unsafe { app.setActivationPolicy(policy) };
        if ok { Ok(()) } else { Err(AdapterError::Backend("setActivationPolicy devolvió false".into())) }
    }

    fn set_click_through(&self, w: &WindowRef, on: bool) -> Result<(), AdapterError> {
        // SAFETY: setter de AppKit sobre una NSWindow viva, en el hilo principal.
        with_window(w, |win| unsafe { win.setIgnoresMouseEvents(on) })
    }

    fn pointer_position(&self, w: &WindowRef) -> Option<(f64, f64)> {
        let mut pos = None;
        // SAFETY: lecturas de AppKit (posición del ratón y marco de una NSWindow viva) en el hilo principal.
        let found = with_window(w, |win| unsafe {
            let mouse = NSEvent::mouseLocation();
            let frame = win.frame();
            // AppKit cuenta desde abajo a la izquierda de la pantalla; la ventana, desde arriba.
            pos = Some((mouse.x - frame.origin.x, frame.origin.y + frame.size.height - mouse.y));
        });
        found.ok().and(pos)
    }

    fn move_by(&self, w: &WindowRef, (dx, dy): (f64, f64)) -> Result<(), AdapterError> {
        // SAFETY: lectura del marco y de la pantalla de una NSWindow viva y cambio de su origen,
        // en el hilo principal.
        with_window(w, |win| unsafe {
            let frame = win.frame();
            let now = Area {
                x: frame.origin.x,
                y: frame.origin.y,
                width: frame.size.width,
                height: frame.size.height,
            };
            // AppKit cuenta y hacia arriba: bajar la ventana es restar.
            let delta = (dx, -dy);
            let next = match win.screen() {
                Some(screen) => {
                    let v = screen.visibleFrame();
                    let bounds =
                        Area { x: v.origin.x, y: v.origin.y, width: v.size.width, height: v.size.height };
                    now.moved_within(delta, &bounds)
                }
                None => Area { x: now.x + delta.0, y: now.y + delta.1, ..now },
            };
            let mut origin = frame.origin;
            origin.x = next.x;
            origin.y = next.y;
            win.setFrameOrigin(origin);
        })
    }

    fn reassert_overlay(&self, w: &WindowRef) -> Result<Option<String>, AdapterError> {
        let app = NSApplication::sharedApplication(main_thread()?);
        let mut fixed: Vec<String> = vec![];
        // SAFETY: lecturas y setters de AppKit sobre NSApplication y una NSWindow viva, en el hilo principal.
        unsafe {
            if app.activationPolicy() != NSApplicationActivationPolicy::Accessory {
                fixed.push(format!("política {:?}", app.activationPolicy()));
                app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
            }
        }
        // SAFETY: igual que arriba.
        with_window(w, |win| unsafe {
            fixed.extend(ensure_panel(win));
            let want = overlay_behavior();
            if win.level() != SCREEN_SAVER_LEVEL {
                fixed.push(format!("nivel {}", win.level()));
                win.setLevel(SCREEN_SAVER_LEVEL);
            }
            if !win.collectionBehavior().contains(want) {
                fixed.push(format!("collectionBehavior {:?}", win.collectionBehavior()));
                win.setCollectionBehavior(want);
            }
            if win.isVisible() && !win.isOnActiveSpace() {
                // Sacarla y volver a mostrarla obliga a macOS a decidir de nuevo en qué Space va.
                win.orderOut(None);
                win.orderFrontRegardless();
                let result = if win.isOnActiveSpace() { "arreglado" } else { "sigue fuera" };
                fixed.push(format!("fuera del Space activo → {result}"));
            }
        })?;
        Ok((!fixed.is_empty()).then(|| fixed.join(", ")))
    }

    fn disable_animations(&self, w: &WindowRef) -> Result<(), AdapterError> {
        // SAFETY: setter de AppKit sobre una NSWindow viva, en el hilo principal.
        // También sin sombra nativa: la ventana es transparente y la tarjeta dibuja su propia forma;
        // con sombra, macOS pinta un borde alrededor de toda la ventana.
        with_window(w, |win| unsafe {
            win.setAnimationBehavior(NSWindowAnimationBehavior::None);
            win.setHasShadow(false);
        })
    }
}
