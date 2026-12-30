//! Construcción de los widgets del overlay: barra tipo píldora + panel de respuesta/transcripción.
//! Aquí no hay estado ni lógica: solo se crean widgets y se conectan señales a `AppMsg`.

use cluer_application::{QuickAction, use_cases::permissions::PermissionRow};

use crate::{
    captures_view,
    history_view::HistoryMsg,
    modes_view::ModesMsg,
    settings_view::{self, SettingsWidgets},
    shortcuts_view::{self, ShortcutsMsg},
};
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};
use std::{cell::Cell, rc::Rc};

use crate::{
    app::{AppModel, AppMsg},
    icons::{self, Icon},
};

/// Ancho de la tarjeta en puntos.
/// El menú inferior necesita ~700 puntos; con menos, la tarjeta se ensancha y se corta.
const BAR_WIDTH: i32 = 720;
/// Tamaño fijo de la ventana: la tarjeta más el contorno punteado y margen de sobra
/// (si la tarjeta pide algo más de ancho, no se corta el borde derecho).
pub(crate) const WINDOW_WIDTH: i32 = BAR_WIDTH + 60;
pub(crate) const WINDOW_HEIGHT: i32 = 640;
/// Alto máximo de la zona del chat antes de hacer scroll.
pub(crate) const CONTENT_MAX_HEIGHT: i32 = 360;
/// Tamaño de los íconos en puntos.
pub(crate) const ICON: i32 = 20;

#[derive(Debug)]
pub struct AppWidgets {
    pub(crate) frame: gtk::Box,
    pub(crate) back_btn: gtk::Button,
    pub(crate) send_btn: gtk::Button,
    pub(crate) screen_btn: gtk::Button,
    pub(crate) cloak_btn: gtk::Button,
    pub(crate) logo_btn: gtk::Button,
    pub(crate) modes_btn: gtk::MenuButton,
    pub(crate) session_btn: gtk::Button,
    pub(crate) view_btn: gtk::Button,
    pub(crate) new_chat_btn: gtk::Button,
    /// Zona central (chat o transcripción) entre el campo de texto y el menú.
    pub(crate) content: gtk::Box,
    pub(crate) header: gtk::Box,
    pub(crate) panel_title: gtk::Label,
    pub(crate) perm_box: gtk::Box,
    /// Filas de permisos ya dibujadas.
    pub(crate) perm_drawn: Vec<PermissionRow>,
    pub(crate) settings: SettingsWidgets,
    pub(crate) welcome: crate::welcome_view::WelcomeWidgets,
    pub(crate) history_bar: gtk::Box,
    /// Visor de capturas en grande.
    pub(crate) image_pic: gtk::Picture,
    pub(crate) history_box: gtk::Box,
    pub(crate) history_drawn: u64,
    pub(crate) shortcuts_box: gtk::Box,
    pub(crate) modes_box: gtk::Box,
    pub(crate) modes_drawn: u64,
    pub(crate) modes_menu_drawn: u64,
    pub(crate) shortcuts_drawn: u64,
    /// Ayudas con atajo ya puestas (revisión de atajos, sesión en marcha).
    pub(crate) tips_drawn: Option<(u64, bool)>,
    pub(crate) levels: gtk::Label,
    pub(crate) stack: gtk::Stack,
    pub(crate) chat_box: gtk::Box,
    pub(crate) chat_scroll: gtk::ScrolledWindow,
    pub(crate) transcript_box: gtk::Box,
    /// Líneas ya dibujadas como burbujas.
    pub(crate) transcript_drawn: Vec<cluer_application::TranscriptLine>,
    pub(crate) transcript_scroll: gtk::ScrolledWindow,
    pub(crate) notice: gtk::Label,
    pub(crate) status: gtk::Label,
    /// «Actualizar a …», solo si hay una versión nueva.
    pub(crate) update_btn: gtk::Button,
    /// Últimos íconos puestos, para no recrear texturas en cada actualización.
    pub(crate) drawn: Drawn,
    /// Contenedor de la última respuesta y qué se dibujó en él.
    pub(crate) chat: ChatDrawn,
}

/// Lo que ya se dibujó del chat (para no reconstruirlo entero con cada token).
#[derive(Debug, Default)]
pub(crate) struct ChatDrawn {
    pub(crate) turns: usize,
    pub(crate) answer_len: usize,
    pub(crate) thinking: bool,
    pub(crate) last_answer: Option<gtk::Box>,
    /// Columna de la última pregunta (la miniatura de su captura llega después).
    pub(crate) last_question: Option<gtk::Box>,
    pub(crate) capture_shown: bool,
}

/// Estado visual ya aplicado a los botones con ícono variable.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Drawn {
    pub(crate) invisible: Option<bool>,
    pub(crate) running: Option<bool>,
    pub(crate) with_screen: Option<bool>,
    pub(crate) transcript: Option<bool>,
    pub(crate) fold: Option<cluer_application::use_cases::overlay::FoldButton>,
}

fn icon_button(icon: Icon, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["cluer-icon"]).tooltip_text(tooltip).build();
    icons::set(&b, icon, ICON);
    b
}

fn key(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).css_classes(["cluer-key"]).build()
}

/// Contenido del botón de vista: "Transcripción ↓" o "Respuesta ↑".
pub(crate) fn set_view_button(b: &gtk::Button, showing_transcript: bool) {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let (text, icon, tip) = if showing_transcript {
        ("Respuesta", Icon::ArrowUp, "Volver a la respuesta de la IA")
    } else {
        ("Transcripción", Icon::ArrowDown, "Ver la transcripción de la conversación")
    };
    content.append(&gtk::Label::builder().label(text).css_classes(["cluer-view-text"]).build());
    let arrow = gtk::Box::builder().css_classes(["cluer-view-arrow"]).build();
    arrow.append(&icons::image(icon, 16));
    content.append(&arrow);
    b.set_child(Some(&content));
    b.set_tooltip_text(Some(tip));
}

fn modes_menu(names: &[String], selected: usize, sender: &ComponentSender<AppModel>) -> gtk::MenuButton {
    let b = gtk::MenuButton::builder().css_classes(["cluer-icon"]).build();
    b.set_child(Some(&icons::image(Icon::Grid, ICON)));
    fill_grid_menu(&b, names, selected, sender);
    b
}

/// Contenido del menú ▦ (se rehace cuando cambia la lista de modos).
pub(crate) fn fill_grid_menu(
    button: &gtk::MenuButton,
    names: &[String],
    selected: usize,
    sender: &ComponentSender<AppModel>,
) {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let popover = gtk::Popover::builder().child(&list).css_classes(["cluer-menu"]).build();
    list.append(
        &gtk::Label::builder()
            .label("ACCIONES RÁPIDAS")
            .xalign(0.0)
            .css_classes(["cluer-panel-title"])
            .build(),
    );
    for action in QuickAction::ALL {
        let b = gtk::Button::builder().label(action.label()).css_classes(["cluer-menu-item"]).build();
        let (s, p) = (sender.clone(), popover.clone());
        b.connect_clicked(move |_| {
            p.popdown();
            s.input(AppMsg::Quick(action));
        });
        list.append(&b);
    }
    list.append(
        &gtk::Label::builder()
            .label("MODO")
            .xalign(0.0)
            .css_classes(["cluer-panel-title", "cluer-menu-gap"])
            .build(),
    );
    let mut first: Option<gtk::CheckButton> = None;
    for (i, name) in names.iter().enumerate() {
        let check = gtk::CheckButton::with_label(name);
        if let Some(f) = &first {
            check.set_group(Some(f));
        } else {
            first = Some(check.clone());
        }
        check.set_active(i == selected);
        let s = sender.clone();
        let idx = u32::try_from(i).unwrap_or(0);
        check.connect_toggled(move |c| {
            if c.is_active() {
                s.input(AppMsg::ModeChanged(idx));
            }
        });
        list.append(&check);
    }
    let edit = gtk::Button::builder().label("Editar modos…").css_classes(["cluer-menu-item"]).build();
    let (s, p) = (sender.clone(), popover.clone());
    edit.connect_clicked(move |_| {
        p.popdown();
        s.input(AppMsg::Modes(ModesMsg::Show));
    });
    list.append(&edit);
    list.append(
        &gtk::Label::builder()
            .label("AJUSTES")
            .xalign(0.0)
            .css_classes(["cluer-panel-title", "cluer-menu-gap"])
            .build(),
    );
    let perms = gtk::Button::builder().label("Permisos…").css_classes(["cluer-menu-item"]).build();
    let (s, p) = (sender.clone(), popover.clone());
    perms.connect_clicked(move |_| {
        p.popdown();
        s.input(AppMsg::ShowPermissions);
    });
    list.append(&perms);
    let settings = gtk::Button::builder().label("Ajustes…").css_classes(["cluer-menu-item"]).build();
    let (s, p) = (sender.clone(), popover.clone());
    settings.connect_clicked(move |_| {
        p.popdown();
        s.input(AppMsg::ShowSettings);
    });
    list.append(&settings);
    let history = gtk::Button::builder().label("Historial…").css_classes(["cluer-menu-item"]).build();
    let (s, p) = (sender.clone(), popover.clone());
    history.connect_clicked(move |_| {
        p.popdown();
        s.input(AppMsg::History(HistoryMsg::Show));
    });
    list.append(&history);
    let keys = gtk::Button::builder().label("Atajos de teclado…").css_classes(["cluer-menu-item"]).build();
    let (s, p) = (sender.clone(), popover.clone());
    keys.connect_clicked(move |_| {
        p.popdown();
        s.input(AppMsg::Shortcuts(ShortcutsMsg::Show));
    });
    list.append(&keys);
    button.set_popover(Some(&popover));
}

fn on_click(b: &gtk::Button, sender: &ComponentSender<AppModel>, msg: fn() -> AppMsg) {
    let s = sender.clone();
    b.connect_clicked(move |_| s.input(msg()));
}

fn panel_label(classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .xalign(0.0)
        .yalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .width_chars(1)
        .max_width_chars(1)
        .hexpand(true)
        .selectable(true)
        .css_classes(classes)
        .build()
}

fn scroller(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(CONTENT_MAX_HEIGHT)
        .css_classes(["cluer-scroll"])
        .child(child)
        .build()
}

/// Botón "Nuevo chat ⌘ R".
fn new_chat_button() -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.append(&gtk::Label::new(Some("Nuevo chat")));
    content.append(&key(if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" }));
    content.append(&key("R"));
    gtk::Button::builder()
        .child(&content)
        .css_classes(["cluer-view"])
        .tooltip_text("Empezar una conversación nueva")
        .build()
}

struct Bottom {
    row: gtk::Box,
    logo_btn: gtk::Button,
    screen_btn: gtk::Button,
    cloak_btn: gtk::Button,
    modes_btn: gtk::MenuButton,
    session_btn: gtk::Button,
    view_btn: gtk::Button,
    new_chat_btn: gtk::Button,
}

/// Menú inferior: logo | íconos | Transcripción, Nuevo chat.
fn bottom_row(mode_names: &[String], mode: usize, sender: &ComponentSender<AppModel>) -> Bottom {
    let logo_btn = icon_button(Icon::Logo, "Cluer");
    let screen_btn = gtk::Button::builder().css_classes(["cluer-icon"]).build();
    let cloak_btn = gtk::Button::builder().css_classes(["cluer-icon"]).build();
    let modes_btn = modes_menu(mode_names, mode, sender);
    let session_btn = gtk::Button::builder().css_classes(["cluer-icon"]).build();
    let view_btn = gtk::Button::builder().css_classes(["cluer-view"]).build();
    let new_chat_btn = new_chat_button();

    let left = gtk::Box::builder().spacing(12).hexpand(true).build();
    left.append(&logo_btn);
    let center = gtk::Box::builder().spacing(6).build();
    center.append(&screen_btn);
    center.append(&cloak_btn);
    center.append(&modes_btn);
    center.append(&gtk::Separator::builder().css_classes(["cluer-sep"]).build());
    center.append(&session_btn);
    let right = gtk::Box::builder().spacing(4).hexpand(true).halign(gtk::Align::End).build();
    right.append(&view_btn);
    right.append(&new_chat_btn);

    let row = gtk::Box::builder().css_classes(["cluer-bar-bottom"]).build();
    row.append(&left);
    row.append(&center);
    row.append(&right);
    Bottom { row, logo_btn, screen_btn, cloak_btn, modes_btn, session_btn, view_btn, new_chat_btn }
}

/// Crea todo el árbol de widgets, lo pone en la ventana y conecta las señales.
pub(crate) fn build(
    window: &gtk::Window,
    mode_names: &[String],
    mode: usize,
    capturing: &Rc<Cell<bool>>,
    sender: &ComponentSender<AppModel>,
) -> AppWidgets {
    // Arriba: plegar, campo de pregunta y enviar.
    let back_btn = icon_button(Icon::ArrowLeft, "Plegar");
    let entry = gtk::Entry::builder()
        .placeholder_text("Pregunta lo que sea sobre tu pantalla")
        .hexpand(true)
        .css_classes(["cluer-input"])
        .build();
    let send_btn = icon_button(Icon::Send, "Enviar pregunta");
    send_btn.add_css_class("cluer-send");
    let top = gtk::Box::builder().spacing(8).css_classes(["cluer-bar-top"]).build();
    top.append(&back_btn);
    top.append(&entry);
    top.append(&send_btn);

    // En medio: chat o transcripción.
    let levels = gtk::Label::builder().hexpand(true).xalign(1.0).css_classes(["cluer-level"]).build();
    let header = gtk::Box::builder().spacing(8).build();
    let panel_title = gtk::Label::builder().css_classes(["cluer-panel-title"]).build();
    header.append(&panel_title);
    header.append(&levels);

    let chat_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(14).build();
    let chat_scroll = scroller(&chat_box);
    let transcript_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    let transcript_scroll = scroller(&transcript_box);
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(120)
        .vhomogeneous(false)
        .interpolate_size(true)
        .build();
    stack.add_named(&chat_scroll, Some("chat"));
    stack.add_named(&transcript_scroll, Some("transcript"));
    let perm_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    stack.add_named(&scroller(&perm_box), Some("permissions"));
    let settings_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    let settings = settings_view::build(&settings_box, sender);
    stack.add_named(&scroller(&settings_box), Some("settings"));
    // Historial: segunda barra fija (solo en el detalle) + contenido con su propio scroll.
    let history_bar = gtk::Box::builder().spacing(6).css_classes(["cluer-subbar"]).visible(false).build();
    let history_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    let history_page = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
    history_page.append(&history_bar);
    history_page.append(&scroller(&history_box));
    stack.add_named(&history_page, Some("history"));
    let shortcuts_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
    stack.add_named(&scroller(&shortcuts_box), Some("shortcuts"));
    let modes_box = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    stack.add_named(&scroller(&modes_box), Some("modes"));
    let (image_page, image_pic) = captures_view::viewer(sender);
    stack.add_named(&image_page, Some("image"));
    let welcome = crate::welcome_view::build_window(sender);

    let notice = panel_label(&["cluer-notice"]);
    let status = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes(["cluer-status"])
        .build();
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .css_classes(["cluer-content"])
        .build();
    content.append(&header);
    content.append(&stack);
    content.append(&notice);
    let update_btn = gtk::Button::builder()
        .css_classes(["cluer-update"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    {
        let s = sender.clone();
        update_btn.connect_clicked(move |_| s.input(AppMsg::Update(crate::app::UpdateMsg::Open)));
    }
    let footer = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(8).build();
    footer.append(&status);
    footer.append(&update_btn);
    content.append(&footer);

    let bottom = bottom_row(mode_names, mode, sender);

    let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["cluer-bar"]).build();
    card.append(&top);
    card.append(&content);
    card.append(&bottom.row);
    let frame = gtk::Box::builder()
        .width_request(BAR_WIDTH)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .css_classes(["cluer-frame"])
        .build();
    frame.append(&card);
    // Arrastrar desde cualquier zona libre de la tarjeta mueve la ventana.
    let handle = gtk::WindowHandle::builder().child(&frame).valign(gtk::Align::Start).build();
    window.set_child(Some(&handle));
    keep_overlay_size(window);

    // Señales → mensajes.
    let submit = {
        let s = sender.clone();
        move |e: &gtk::Entry| {
            let text = e.text().to_string();
            e.set_text("");
            s.input(AppMsg::Ask(Some(text)));
        }
    };
    {
        let submit = submit.clone();
        entry.connect_activate(move |e| submit(e));
    }
    {
        let e = entry.clone();
        send_btn.connect_clicked(move |_| submit(&e));
    }
    on_click(&back_btn, sender, || AppMsg::TogglePanel);
    {
        // Clic en el campo de texto: despliega el panel si estaba plegado.
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let s = sender.clone();
        click.connect_pressed(move |_, _, _, _| s.input(AppMsg::OpenPanel));
        entry.add_controller(click);
    }
    on_click(&bottom.screen_btn, sender, || AppMsg::ToggleScreen);
    on_click(&bottom.cloak_btn, sender, || AppMsg::ToggleVisibility);
    on_click(&bottom.session_btn, sender, || AppMsg::ToggleSession);
    on_click(&bottom.view_btn, sender, || AppMsg::ToggleView);
    on_click(&bottom.new_chat_btn, sender, || AppMsg::NewChat);
    add_shortcuts(window, capturing, sender);
    shortcuts_view::install_capture(window, capturing.clone(), sender);

    AppWidgets {
        frame,
        back_btn,
        send_btn,
        screen_btn: bottom.screen_btn,
        cloak_btn: bottom.cloak_btn,
        logo_btn: bottom.logo_btn,
        modes_btn: bottom.modes_btn,
        session_btn: bottom.session_btn,
        view_btn: bottom.view_btn,
        new_chat_btn: bottom.new_chat_btn,
        content,
        header,
        panel_title,
        perm_box,
        perm_drawn: vec![],
        settings,
        welcome,
        history_bar,
        image_pic,
        history_box,
        history_drawn: u64::MAX,
        shortcuts_box,
        modes_box,
        modes_drawn: 0,
        modes_menu_drawn: 0,
        shortcuts_drawn: 0,
        tips_drawn: None,
        levels,
        stack,
        chat_box,
        chat_scroll,
        transcript_box,
        // Distinto de cualquier estado real: el primer dibujo siempre ocurre.
        transcript_drawn: vec![cluer_application::TranscriptLine {
            speaker: cluer_domain::model::AudioChannel::Me,
            text: String::new(),
            partial: true,
        }],
        transcript_scroll,
        notice,
        status,
        update_btn,
        drawn: Drawn::default(),
        chat: ChatDrawn::default(),
    }
}

/// Teclas (formato GTK) y el mensaje que envían.
type Shortcut = (&'static str, fn() -> AppMsg);

/// Atajos dentro de la ventana: ⌘↵ / Ctrl+↵ = "Preguntar", ⌘R / Ctrl+R = "Nuevo chat".
/// Los atajos globales (con la app en segundo plano) llegan en la etapa 6.
/// Mientras se cambia un atajo global (`capturing`), estos no se disparan.
fn add_shortcuts(window: &gtk::Window, capturing: &Rc<Cell<bool>>, sender: &ComponentSender<AppModel>) {
    let controller = gtk::ShortcutController::new();
    controller.set_scope(gtk::ShortcutScope::Global);
    // En captura, para que el campo de texto no se quede con las teclas.
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let shortcuts: [Shortcut; 2] =
        [("<Meta>Return|<Control>Return", || AppMsg::Ask(None)), ("<Meta>r|<Control>r", || AppMsg::NewChat)];
    for (keys, msg) in shortcuts {
        let (s, capturing) = (sender.clone(), capturing.clone());
        let action = gtk::CallbackAction::new(move |_, _| {
            if capturing.get() {
                return gtk::glib::Propagation::Proceed;
            }
            s.input(msg());
            gtk::glib::Propagation::Stop
        });
        if let Some(trigger) = gtk::ShortcutTrigger::parse_string(keys) {
            controller.add_shortcut(gtk::Shortcut::new(Some(trigger), Some(action)));
        }
    }
    window.add_controller(controller);
}

/// Pone o quita una clase CSS.
pub(crate) fn set_class(w: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        w.add_css_class(class);
    } else {
        w.remove_css_class(class);
    }
}

/// El overlay nunca se maximiza ni pasa a pantalla completa. Un `WindowHandle` actúa como
/// barra de título: un doble clic maximizaba la ventana transparente, que se dibujaba
/// cortada y tapaba toda la pantalla (se comía los clics de las demás apps).
fn keep_overlay_size(window: &gtk::Window) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_titlebar_double_click(Some("none"));
        settings.set_gtk_titlebar_middle_click(Some("none"));
    }
    // Por si llega por otra vía (atajo del sistema, menú Ventana de macOS…).
    window.connect_maximized_notify(|w| {
        if w.is_maximized() {
            w.unmaximize();
        }
    });
    window.connect_fullscreened_notify(|w| {
        if w.is_fullscreen() {
            w.unfullscreen();
        }
    });
}
