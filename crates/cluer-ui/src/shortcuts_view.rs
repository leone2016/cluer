//! Página "Atajos de teclado": una fila por acción con sus teclas (clic = cambiarlas) y la
//! flecha para volver al de fábrica. Aquí solo se crean widgets; la lógica está en
//! `cluer-application::use_cases::shortcuts`.

use std::{cell::Cell, rc::Rc};

use cluer_application::use_cases::shortcuts::{self, KeyPress};
use cluer_domain::ports::{Direction, HotkeyAction, HotkeyBinding};
use relm4::{
    ComponentSender,
    gtk::{self, gdk, glib, prelude::*},
};

use crate::{
    app::{AppModel, AppMsg},
    icons::{self, Icon},
};

const MACOS: bool = cfg!(target_os = "macos");

#[derive(Debug, Clone)]
pub enum ShortcutsMsg {
    Show,
    /// Empezar (o dejar) de cambiar el atajo de una acción.
    Edit(HotkeyAction),
    Reset(HotkeyAction),
    /// Tecla pulsada mientras se cambia un atajo.
    Key(KeyPress),
}

/// Lo que se dibuja de cada acción.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) action: HotkeyAction,
    pub(crate) keys: String,
    pub(crate) is_default: bool,
    /// Otra app ya usa esas teclas.
    pub(crate) failed: bool,
}

fn icon_of(action: HotkeyAction) -> Icon {
    match action {
        HotkeyAction::ToggleOverlay => Icon::Window,
        HotkeyAction::Ask => Icon::Chat,
        HotkeyAction::NewChat => Icon::ChatPlus,
        HotkeyAction::OpenSettings => Icon::Gear,
        HotkeyAction::ToggleSession => Icon::Mic,
        HotkeyAction::Move(Direction::Up) => Icon::BoxUp,
        HotkeyAction::Move(Direction::Down) => Icon::BoxDown,
        HotkeyAction::Move(Direction::Left) => Icon::BoxLeft,
        HotkeyAction::Move(Direction::Right) => Icon::BoxRight,
        HotkeyAction::ScrollUp => Icon::ScrollUp,
        HotkeyAction::ScrollDown => Icon::ScrollDown,
        HotkeyAction::ToggleClickThrough => Icon::Pointer,
    }
}

/// Contenido del botón de teclas: una "tecla" por modificador, o el texto que toque.
fn keys_content(row: &Row, editing: bool) -> gtk::Widget {
    let text = |t: &str| gtk::Label::builder().label(t).css_classes(["cluer-keys-text"]).build().upcast();
    if editing {
        return text("Pulsa las teclas…");
    }
    if row.keys.is_empty() {
        return text("Sin atajo");
    }
    let chips = gtk::Box::builder().spacing(4).build();
    for c in HotkeyBinding::chips_of(&row.keys, MACOS) {
        chips.append(&gtk::Label::builder().label(c).css_classes(["cluer-key"]).build());
    }
    chips.upcast()
}

fn row_widget(row: &Row, editing: bool, sender: &ComponentSender<AppModel>) -> gtk::Box {
    let line = gtk::Box::builder().spacing(12).css_classes(["cluer-shortcut-row"]).build();
    line.append(&icons::image(icon_of(row.action), 18));
    line.append(
        &gtk::Label::builder()
            .label(shortcuts::name(row.action))
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build(),
    );
    let keys = gtk::Button::builder().css_classes(["cluer-keys"]).child(&keys_content(row, editing)).build();
    if editing {
        keys.add_css_class("editing");
    }
    if row.failed {
        keys.add_css_class("cluer-danger");
        keys.set_tooltip_text(Some("Otra app ya usa este atajo: no funciona. Haz clic para cambiarlo"));
    } else {
        keys.set_tooltip_text(Some("Haz clic para cambiarlo"));
    }
    let (s, action) = (sender.clone(), row.action);
    keys.connect_clicked(move |_| s.input(AppMsg::Shortcuts(ShortcutsMsg::Edit(action))));
    line.append(&keys);
    let reset =
        gtk::Button::builder().css_classes(["cluer-icon", "cluer-reset"]).sensitive(!row.is_default).build();
    icons::set(&reset, Icon::Reset, 16);
    let original = HotkeyBinding { action: row.action, keys: row.action.default_keys().into() }.label(MACOS);
    reset.set_tooltip_text(Some(&format!("Volver al de fábrica ({original})")));
    let s = sender.clone();
    reset.connect_clicked(move |_| s.input(AppMsg::Shortcuts(ShortcutsMsg::Reset(action))));
    line.append(&reset);
    line
}

/// Rehace la lista entera (solo cambia cuando la persona toca algo).
pub(crate) fn fill(
    into: &gtk::Box,
    rows: &[Row],
    editing: Option<HotkeyAction>,
    available: bool,
    sender: &ComponentSender<AppModel>,
) {
    while let Some(child) = into.first_child() {
        into.remove(&child);
    }
    if !available {
        into.append(
            &gtk::Label::builder()
                .label("Este sistema no admite atajos globales (por ejemplo, Wayland sin el portal GlobalShortcuts).")
                .wrap(true)
                .xalign(0.0)
                .css_classes(["cluer-notice"])
                .build(),
        );
    }
    let head = gtk::Box::builder().spacing(12).css_classes(["cluer-shortcut-head"]).build();
    head.append(&gtk::Label::builder().label("Acción").xalign(0.0).hexpand(true).build());
    head.append(&gtk::Label::builder().label("Atajo").build());
    into.append(&head);
    for row in rows {
        into.append(&row_widget(row, editing == Some(row.action), sender));
    }
    into.append(
        &gtk::Label::builder()
            .label(shortcuts::HINT)
            .wrap(true)
            .xalign(0.0)
            .css_classes(["cluer-hint"])
            .build(),
    );
}

/// Escucha el teclado de la ventana; solo actúa (y se queda la tecla) mientras se cambia un atajo.
pub(crate) fn install_capture(
    window: &gtk::Window,
    active: Rc<Cell<bool>>,
    sender: &ComponentSender<AppModel>,
) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (s, win) = (sender.clone(), window.clone());
    keys.connect_key_pressed(move |c, keyval, keycode, state| {
        if !active.get() {
            return glib::Propagation::Proceed;
        }
        // La tecla sin modificadores aplicados: ⇧1 es "1" y no "!", ⌥E es "e".
        let base = WidgetExt::display(&win)
            .translate_key(keycode, gdk::ModifierType::empty(), i32::try_from(c.group()).unwrap_or(0))
            .map_or(keyval, |(k, ..)| k);
        let name = base.name().or_else(|| keyval.name()).map(|n| n.to_string()).unwrap_or_default();
        let command = if MACOS { gdk::ModifierType::META_MASK } else { gdk::ModifierType::SUPER_MASK };
        let press = KeyPress {
            key: name,
            command: state.contains(command),
            control: state.contains(gdk::ModifierType::CONTROL_MASK),
            alt: state.contains(gdk::ModifierType::ALT_MASK),
            shift: state.contains(gdk::ModifierType::SHIFT_MASK),
        };
        s.input(AppMsg::Shortcuts(ShortcutsMsg::Key(press)));
        glib::Propagation::Stop
    });
    window.add_controller(keys);
}
