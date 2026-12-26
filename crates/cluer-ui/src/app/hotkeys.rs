//! Atajos globales: funcionan aunque Cluer no tenga el foco. Se cambian en
//! ▦ → Atajos de teclado (se guardan en `config.toml`, sección `[shortcuts]`).

use std::{cell::Cell, rc::Rc};

use cluer_application::use_cases::{
    overlay::{self, MOVE_STEP},
    shortcuts::{self, Capture, KeyPress},
};
use cluer_domain::ports::{Direction, HotkeyAction, HotkeyBinding, HotkeyHandler};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};

use super::{AppModel, AppMsg, PanelView};
use crate::{
    native_handle,
    shortcuts_view::{self, Row, ShortcutsMsg},
    view::AppWidgets,
};

const MACOS: bool = cfg!(target_os = "macos");

#[derive(Debug)]
pub(super) struct ShortcutsState {
    /// Los cambiados por la persona (los demás, de fábrica).
    pub(super) overrides: Vec<HotkeyBinding>,
    /// Los que funcionan ahora.
    active: Vec<HotkeyBinding>,
    /// Los que otra app ya usa.
    failed: Vec<HotkeyAction>,
    /// `false` si el sistema no tiene atajos globales.
    available: bool,
    /// Acción cuyo atajo se está cambiando.
    editing: Option<HotkeyAction>,
    /// Compartido con el teclado de la ventana: mientras es `true`, las teclas son para el atajo.
    pub(super) capturing: Rc<Cell<bool>>,
    /// Desplazamiento pedido por atajo, que aplica el dibujo (+1 abajo, -1 arriba).
    scroll: Cell<i8>,
    rev: u64,
}

impl Default for ShortcutsState {
    fn default() -> Self {
        Self {
            overrides: vec![],
            active: vec![],
            failed: vec![],
            available: true,
            editing: None,
            capturing: Rc::default(),
            scroll: Cell::new(0),
            rev: 1,
        }
    }
}

fn handler(sender: &ComponentSender<AppModel>) -> HotkeyHandler {
    let s = sender.clone();
    Box::new(move |action| s.input(AppMsg::Hotkey(action)))
}

impl AppModel {
    /// Texto del atajo de `action` (`⌘↵`), si funciona.
    pub(super) fn shortcut(&self, action: HotkeyAction) -> Option<String> {
        HotkeyBinding::label_of(&self.keys.active, action, MACOS)
    }

    /// Registra los atajos efectivos (quita los anteriores) y avisa de los que otra app ya usa.
    pub(super) fn apply_shortcuts(&mut self, sender: &ComponentSender<Self>) {
        let all = shortcuts::effective(&self.keys.overrides);
        self.keys.rev += 1;
        match self.deps.hotkeys.register(&all, handler(sender)) {
            Ok(failed) => {
                self.keys.available = true;
                self.keys.failed = failed.iter().map(|(b, _)| b.action).collect();
                self.keys.active = all
                    .into_iter()
                    .filter(|b| !b.keys.is_empty() && !self.keys.failed.contains(&b.action))
                    .collect();
                if let Some((b, e)) = failed.first() {
                    let more = if failed.len() > 1 {
                        format!(" (y {} más)", failed.len() - 1)
                    } else {
                        String::new()
                    };
                    self.notify(format!("El atajo {} no está disponible{more}: {e}", b.label(MACOS)));
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "sin atajos globales");
                self.keys.available = false;
                self.keys.active.clear();
            }
        }
    }

    pub(super) fn on_hotkey(&mut self, action: HotkeyAction, sender: &ComponentSender<Self>) {
        match action {
            HotkeyAction::ToggleClickThrough => self.set_click_through(!self.click_through, sender),
            HotkeyAction::ToggleOverlay => self.window.set_visible(!self.window.is_visible()),
            HotkeyAction::Ask => {
                self.window.set_visible(true);
                sender.input(AppMsg::Ask(None));
            }
            HotkeyAction::NewChat => {
                self.window.set_visible(true);
                sender.input(AppMsg::NewChat);
            }
            HotkeyAction::OpenSettings => {
                self.window.set_visible(true);
                sender.input(AppMsg::ShowSettings);
            }
            HotkeyAction::ToggleSession => self.toggle_session(sender),
            HotkeyAction::Move(d) => self.move_window(d),
            HotkeyAction::ScrollUp => self.keys.scroll.set(-1),
            HotkeyAction::ScrollDown => self.keys.scroll.set(1),
        }
    }

    fn move_window(&mut self, d: Direction) {
        let wref = native_handle::window_ref(&self.window);
        if let Err(e) = self.deps.cloak.move_by(&wref, d.offset(MOVE_STEP)) {
            self.notify(format!("Mover la ventana: {e}"));
        }
    }

    pub(super) fn on_shortcuts(&mut self, msg: ShortcutsMsg, sender: &ComponentSender<Self>) {
        match msg {
            ShortcutsMsg::Show => {
                self.view = PanelView::Shortcuts;
                self.flags.panel_closed = false;
            }
            ShortcutsMsg::Edit(action) if self.keys.editing == Some(action) => self.stop_editing(sender),
            ShortcutsMsg::Edit(action) => {
                self.keys.editing = Some(action);
                self.keys.capturing.set(true);
                self.keys.rev += 1;
                // Mientras se elige, ningún atajo debe dispararse (ni los de otras acciones).
                if let Err(e) = self.deps.hotkeys.register(&[], handler(sender)) {
                    tracing::warn!(error = %e, "no se pudieron pausar los atajos");
                }
            }
            ShortcutsMsg::Reset(action) => match shortcuts::reset(&self.keys.overrides, action, MACOS) {
                Ok(next) => self.store_shortcuts(next, sender),
                Err(e) => self.notify(e),
            },
            ShortcutsMsg::Key(press) => self.on_key(&press, sender),
        }
    }

    fn on_key(&mut self, press: &KeyPress, sender: &ComponentSender<Self>) {
        let Some(action) = self.keys.editing else { return };
        let keys = match shortcuts::capture(press, MACOS) {
            Capture::Waiting => return,
            Capture::NeedsModifier => {
                return self.notify("Usa al menos ⌘, ⌃ o ⌥ (Ctrl, Alt o Windows en otros sistemas).".into());
            }
            Capture::Unsupported(k) => {
                return self.notify(format!("La tecla «{k}» no se puede usar en un atajo."));
            }
            Capture::Cancel => return self.stop_editing(sender),
            Capture::Clear => String::new(),
            Capture::Keys(k) => k,
        };
        match shortcuts::assign(&self.keys.overrides, action, &keys, MACOS) {
            Ok(next) => self.store_shortcuts(next, sender),
            // Sigue esperando otra combinación.
            Err(e) => self.notify(e),
        }
    }

    fn store_shortcuts(&mut self, next: Vec<HotkeyBinding>, sender: &ComponentSender<Self>) {
        self.keys.overrides = next;
        self.notice.clear();
        if let Err(e) = self.save_config() {
            self.notify(format!("No se pudieron guardar los atajos: {e}"));
        }
        self.stop_editing(sender);
    }

    /// Deja de escuchar teclas y vuelve a activar los atajos.
    pub(super) fn stop_editing(&mut self, sender: &ComponentSender<Self>) {
        self.keys.editing = None;
        self.keys.capturing.set(false);
        self.apply_shortcuts(sender);
    }

    /// Si se sale de la página a medio cambiar un atajo, se cancela.
    pub(super) fn leave_shortcuts_if_hidden(&mut self, sender: &ComponentSender<Self>) {
        if self.keys.editing.is_some() && self.view != PanelView::Shortcuts {
            self.stop_editing(sender);
        }
    }

    pub(super) fn draw_shortcuts(&self, w: &mut AppWidgets, sender: &ComponentSender<Self>) {
        if self.view == PanelView::Shortcuts && w.shortcuts_drawn != self.keys.rev {
            let rows: Vec<Row> = shortcuts::effective(&self.keys.overrides)
                .into_iter()
                .map(|b| Row {
                    action: b.action,
                    is_default: shortcuts::is_default(&self.keys.overrides, b.action),
                    failed: self.keys.failed.contains(&b.action),
                    keys: b.keys,
                })
                .collect();
            shortcuts_view::fill(&w.shortcuts_box, &rows, self.keys.editing, self.keys.available, sender);
            w.shortcuts_drawn = self.keys.rev;
        }
        let tips = (self.keys.rev, self.running);
        if w.tips_drawn != Some(tips) {
            w.tips_drawn = Some(tips);
            let session = if self.running {
                "Detener la sesión (deja de escuchar y de cobrar transcripción)"
            } else {
                "Iniciar sesión: escuchar y transcribir la conversación"
            };
            let keys = self.shortcut(HotkeyAction::ToggleSession);
            w.session_btn.set_tooltip_text(Some(&overlay::with_shortcut(session, keys.as_deref())));
        }
        self.apply_scroll(w);
    }

    /// Desplaza la respuesta (o la transcripción) si un atajo lo pidió.
    fn apply_scroll(&self, w: &AppWidgets) {
        let dir = self.keys.scroll.replace(0);
        if dir == 0 {
            return;
        }
        let scroll: &gtk::ScrolledWindow = match self.view {
            PanelView::Transcript => &w.transcript_scroll,
            _ => &w.chat_scroll,
        };
        let adj = scroll.vadjustment();
        let step = adj.page_size() * 0.8;
        adj.set_value(adj.value() + f64::from(dir) * step);
    }
}
