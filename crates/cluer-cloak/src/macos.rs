//! macOS (`AppKit`). GTK4 crea una `NSWindow` por cada `gtk::Window`; la localizamos
//! por título dentro de `NSApp.windows` y ajustamos sus propiedades nativas.
//!
//! Todas las llamadas deben hacerse en el hilo principal (el de GTK en macOS);
//! `MainThreadMarker` lo garantiza en tiempo de ejecución.
#![allow(unused_unsafe)] // según la versión de objc2 algunos setters son `unsafe` y otros no

use cluer_domain::{
    AdapterError,
    ports::{CloakCapabilities, CloakFeature, Support, WindowCloak, WindowRef},
};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSWindow, NSWindowAnimationBehavior,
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
            (
                SCREEN_SAVER_LEVEL,
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary,
            )
        } else {
            (NORMAL_LEVEL, NSWindowCollectionBehavior::Default)
        };
        // SAFETY: setters de AppKit sobre una NSWindow viva, en el hilo principal.
        with_window(w, |win| unsafe {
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
