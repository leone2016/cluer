use std::{sync::Arc, thread, time::Duration};

use cluer_application::{SessionController, use_cases::session::SessionError};
use cluer_domain::{
    model::{AudioChannel, CaptureTarget, Mode},
    ports::{CloakFeature, ScreenCapturer, Support, WindowCloak},
};
use relm4::{
    ComponentParts, ComponentSender, SimpleComponent,
    gtk::{self, glib, prelude::*},
};

use crate::{native_handle, style};

/// El adaptador de macOS localiza la ventana por este título.
pub const WINDOW_TITLE: &str = "Cluer Overlay";

/// Dependencias inyectadas por el composition root.
#[derive(Debug)]
pub struct AppDeps {
    pub cloak: Box<dyn WindowCloak>,
    pub screen: Arc<dyn ScreenCapturer>,
    pub session: SessionController,
    pub modes: Vec<Mode>,
}

pub struct AppModel {
    deps: AppDeps,
    /// Referencia a la ventana raíz (los widgets GTK son refcounted).
    window: gtk::Window,
    mode_idx: usize,
    running: bool,
    cloak_status: String,
    status: String,
    level_me: f32,
    level_them: f32,
}

#[derive(Debug)]
pub enum AppMsg {
    /// La ventana ya tiene superficie nativa: aplicar ocultación.
    Mapped,
    ToggleSession,
    Ask,
    ModeChanged(u32),
    TestClickThrough,
    EndClickThrough,
    Level(AudioChannel, f32),
    Status(String),
}

pub struct AppWidgets {
    session_btn: gtk::Button,
    cloak_label: gtk::Label,
    status_label: gtk::Label,
    level_label: gtk::Label,
}

fn bar(level: f32) -> String {
    let n = (level * 40.0).clamp(0.0, 20.0) as usize;
    format!("{:<20}", "▮".repeat(n))
}

fn support_icon(s: &Support) -> &'static str {
    match s {
        Support::Full => "✔",
        Support::Partial(_) => "◐",
        Support::Unsupported(_) => "✘",
    }
}

impl SimpleComponent for AppModel {
    type Input = AppMsg;
    type Output = ();
    type Init = AppDeps;
    type Root = gtk::Window;
    type Widgets = AppWidgets;

    fn init_root() -> Self::Root {
        gtk::Window::builder()
            .title(WINDOW_TITLE)
            .decorated(false)
            .resizable(false)
            .default_width(560)
            .default_height(240)
            .css_classes(["cluer-overlay"])
            .build()
    }

    fn init(deps: Self::Init, window: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        style::install();

        let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        panel.add_css_class("cluer-panel");

        // Fila de controles
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let names: Vec<&str> = deps.modes.iter().map(|m| m.name.as_str()).collect();
        let mode_dd = gtk::DropDown::from_strings(&names);
        let session_btn = gtk::Button::with_label("▶ Iniciar sesión");
        let ask_btn = gtk::Button::with_label("⌘↩ Preguntar");
        let click_btn = gtk::Button::with_label("Probar click-through (5 s)");
        row.append(&mode_dd);
        row.append(&session_btn);
        row.append(&ask_btn);
        row.append(&click_btn);

        let level_label = gtk::Label::builder().xalign(0.0).css_classes(["cluer-level"]).build();
        let cloak_label = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["cluer-status"]).build();
        let status_label = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["cluer-status"]).build();

        panel.append(&row);
        panel.append(&level_label);
        panel.append(&cloak_label);
        panel.append(&status_label);
        window.set_child(Some(&panel));

        // Señales → mensajes
        {
            let s = sender.clone();
            session_btn.connect_clicked(move |_| s.input(AppMsg::ToggleSession));
        }
        {
            let s = sender.clone();
            ask_btn.connect_clicked(move |_| s.input(AppMsg::Ask));
        }
        {
            let s = sender.clone();
            click_btn.connect_clicked(move |_| s.input(AppMsg::TestClickThrough));
        }
        {
            let s = sender.clone();
            mode_dd.connect_selected_notify(move |dd| s.input(AppMsg::ModeChanged(dd.selected())));
        }
        {
            let s = sender.clone();
            window.connect_map(move |_| s.input(AppMsg::Mapped));
        }

        let model = AppModel {
            deps,
            window: window.clone(),
            mode_idx: 0,
            running: false,
            cloak_status: "Aplicando ocultación…".into(),
            status: "Listo.".into(),
            level_me: 0.0,
            level_them: 0.0,
        };
        let widgets = AppWidgets { session_btn, cloak_label, status_label, level_label };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: AppMsg, sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Mapped => self.apply_cloak(),
            AppMsg::ModeChanged(i) => self.mode_idx = i as usize,
            AppMsg::Status(s) => self.status = s,
            AppMsg::Level(AudioChannel::Me, l) => self.level_me = l,
            AppMsg::Level(AudioChannel::Them, l) => self.level_them = l,
            AppMsg::ToggleSession => self.toggle_session(&sender),
            AppMsg::Ask => {
                // Etapa 3: comprobar la captura. Etapa 5: enviar a AskAssistant.
                self.status = "Capturando pantalla…".into();
                let screen = self.deps.screen.clone();
                let s = sender.clone();
                thread::spawn(move || {
                    let msg = match screen.capture(&CaptureTarget::ActiveDisplay) {
                        Ok(shot) => format!(
                            "Captura OK ({}): {}×{} · {} KB",
                            screen.backend_name(),
                            shot.width,
                            shot.height,
                            shot.bytes.len() / 1024
                        ),
                        Err(e) => format!("Captura falló ({}): {e}", screen.backend_name()),
                    };
                    s.input(AppMsg::Status(msg));
                });
            }
            AppMsg::TestClickThrough => self.click_through(true, &sender),
            AppMsg::EndClickThrough => self.click_through(false, &sender),
        }
    }

    fn update_view(&self, w: &mut AppWidgets, _sender: ComponentSender<Self>) {
        w.session_btn.set_label(if self.running { "■ Detener sesión" } else { "▶ Iniciar sesión" });
        w.status_label.set_label(&format!("Modo: {} · {}", self.mode_name(), self.status));
        w.level_label.set_label(&format!("Yo    {}\nEllos {}", bar(self.level_me), bar(self.level_them)));
        w.cloak_label.set_label(&self.cloak_status);
    }
}

impl AppModel {
    fn mode_name(&self) -> &str {
        self.deps.modes.get(self.mode_idx).map(|m| m.name.as_str()).unwrap_or("?")
    }

    fn toggle_session(&mut self, sender: &ComponentSender<Self>) {
        if self.running {
            match self.deps.session.stop() {
                Ok(s) => self.status = format!("Sesión {} detenida.", s.id.0),
                Err(e) => self.status = e.to_string(),
            }
            self.running = false;
            self.level_me = 0.0;
            self.level_them = 0.0;
            return;
        }
        let mode = self.deps.modes[self.mode_idx].id.clone();
        match self.deps.session.start(mode) {
            Ok(report) => {
                self.running = true;
                let failed: Vec<String> = report.failed.iter().map(|(c, e)| format!("{c:?}: {e}")).collect();
                self.status = if failed.is_empty() {
                    "Sesión en curso (mic + sistema).".into()
                } else {
                    format!("Sesión degradada. Fallos: {}", failed.join(" | "))
                };
                // Etapa 2: medidor de nivel. Etapa 4: estos receptores irán al STT.
                for (ch, rx) in self.deps.session.take_frame_receivers() {
                    let s = sender.clone();
                    thread::spawn(move || {
                        for frame in rx {
                            let rms = (frame.samples.iter().map(|&x| (x as f64).powi(2)).sum::<f64>()
                                / frame.samples.len().max(1) as f64)
                                .sqrt()
                                / i16::MAX as f64;
                            s.input(AppMsg::Level(ch, rms as f32));
                        }
                    });
                }
            }
            Err(SessionError::NoAudio(errs)) => {
                self.status = format!("Sin audio: {errs:?}");
            }
            Err(e) => self.status = e.to_string(),
        }
    }
}

impl AppModel {
    fn apply_cloak(&mut self) {
        let wref = native_handle::window_ref(&self.window);
        let caps = self.deps.cloak.capabilities();
        let errors = self.deps.cloak.apply_overlay_defaults(&wref);
        let mut lines = vec![format!("Ocultación [{}] ventana={:?}", caps.platform, wref.raw)];
        for f in [
            CloakFeature::ExcludeFromCapture,
            CloakFeature::AlwaysOnTop,
            CloakFeature::HideFromTaskbar,
            CloakFeature::ClickThrough,
            CloakFeature::NoAnimations,
        ] {
            let sup = caps.support(f);
            let err =
                errors.iter().find(|(k, _)| *k == f).map(|(_, e)| format!(" → {e}")).unwrap_or_default();
            lines.push(format!("  {} {f:?}{err}", support_icon(&sup)));
        }
        self.cloak_status = lines.join("\n");
    }

    fn click_through(&mut self, on: bool, sender: &ComponentSender<Self>) {
        let wref = native_handle::window_ref(&self.window);
        match self.deps.cloak.set_click_through(&wref, on) {
            Ok(()) if on => {
                self.status = "Click-through activo 5 s: haz clic 'a través' del overlay.".into();
                let s = sender.clone();
                glib::timeout_add_local_once(Duration::from_secs(5), move || {
                    s.input(AppMsg::EndClickThrough)
                });
            }
            Ok(()) => self.status = "Click-through desactivado.".into(),
            Err(e) => self.status = format!("Click-through: {e}"),
        }
    }
}
