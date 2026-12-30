//! Ventana «Bienvenida a Cluer»: la introducción de la primera vez, en una ventana normal (sin
//! las barras del overlay ni ocultación). Dentro: los pasos o, al pulsar «Configurar», unos
//! Ajustes propios. Solo widgets: qué paso toca y qué dice cada uno lo decide
//! `cluer_application::use_cases::onboarding`.

use cluer_application::use_cases::onboarding::DataLine;
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};

use crate::{
    app::{AppModel, AppMsg},
    settings_view::{self, SettingsWidgets, clear, small},
};

/// Scroll que ocupa toda la ventana (el del overlay tiene altura máxima).
fn scroller(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(child)
        .build()
}

/// Acciones de la introducción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeMsg {
    /// Abrirla (al arrancar la primera vez o desde Ajustes).
    Start,
    Forward,
    Back,
    Skip,
    /// Ir a Ajustes a configurar algo, con un botón para volver aquí.
    Configure,
    /// Volver a los pasos desde Ajustes (o mostrar la ventana al arrancar).
    Resume,
    /// Se cerró la ventana: como «Saltar».
    Close,
}

#[derive(Debug)]
pub(crate) struct WelcomeWidgets {
    pub(crate) window: gtk::Window,
    /// «steps» o «settings».
    pub(crate) stack: gtk::Stack,
    pub(crate) settings: SettingsWidgets,
    pub(crate) position: gtk::Label,
    pub(crate) title: gtk::Label,
    pub(crate) body: gtk::Box,
    pub(crate) back: gtk::Button,
    pub(crate) skip: gtk::Button,
    pub(crate) next: gtk::Button,
    /// Revisión dibujada (paso y datos) y permisos que se mostraron.
    pub(crate) drawn: u64,
    pub(crate) perms: Vec<cluer_application::use_cases::permissions::PermissionRow>,
}

fn button(label: &str, class: &str, msg: WelcomeMsg, sender: &ComponentSender<AppModel>) -> gtk::Button {
    let b = gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .css_classes(["cluer-pill", class])
        .build();
    let s = sender.clone();
    b.connect_clicked(move |_| s.input(AppMsg::Welcome(msg)));
    b
}

/// La ventana (oculta hasta que haga falta) con los pasos y unos Ajustes.
pub(crate) fn build_window(sender: &ComponentSender<AppModel>) -> WelcomeWidgets {
    let window = gtk::Window::builder()
        .title("Bienvenida a Cluer")
        .default_width(640)
        .default_height(720)
        .css_classes(["cluer-welcome"])
        .build();
    relm4::main_application().add_window(&window);
    {
        // Cerrar = saltar: la app decide si se cierra (o si antes enseña «Tus datos»).
        let s = sender.clone();
        window.connect_close_request(move |_| {
            s.input(AppMsg::Welcome(WelcomeMsg::Close));
            gtk::glib::Propagation::Stop
        });
    }
    {
        // Al volver de Ajustes del Sistema se releen los permisos.
        let s = sender.clone();
        window.connect_is_active_notify(move |w| {
            if w.is_active() {
                s.input(AppMsg::RefreshPermissions);
            }
        });
    }
    let steps = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["cluer-welcome-page"])
        .build();
    let settings_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["cluer-welcome-page"])
        .build();
    let settings = settings_view::build(&settings_box, sender);
    let stack =
        gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).vexpand(true).build();
    let mut w = build(&steps, sender, window.clone(), stack.clone(), settings);
    stack.add_named(&scroller(&steps), Some("steps"));
    stack.add_named(&scroller(&settings_box), Some("settings"));
    window.set_child(Some(&stack));
    w.drawn = u64::MAX;
    w
}

fn build(
    into: &gtk::Box,
    sender: &ComponentSender<AppModel>,
    window: gtk::Window,
    stack: gtk::Stack,
    settings: SettingsWidgets,
) -> WelcomeWidgets {
    let position = small("", "cluer-status");
    let title = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .css_classes(["cluer-welcome-title"])
        .build();
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
    let buttons = gtk::Box::builder().spacing(8).css_classes(["cluer-menu-gap"]).build();
    let back = button("Atrás", "cluer-quiet", WelcomeMsg::Back, sender);
    let skip = button("Saltar", "cluer-quiet", WelcomeMsg::Skip, sender);
    let next = button("Siguiente", "cluer-primary", WelcomeMsg::Forward, sender);
    let spacer = gtk::Box::builder().hexpand(true).build();
    buttons.append(&back);
    buttons.append(&spacer);
    buttons.append(&skip);
    buttons.append(&next);
    into.append(&position);
    into.append(&title);
    into.append(&body);
    into.append(&buttons);
    WelcomeWidgets {
        window,
        stack,
        settings,
        position,
        title,
        body,
        back,
        skip,
        next,
        drawn: u64::MAX,
        perms: vec![],
    }
}

pub(crate) fn clear_body(w: &WelcomeWidgets) {
    clear(&w.body);
}

/// Un párrafo.
pub(crate) fn text(w: &WelcomeWidgets, t: &str) {
    w.body.append(&small(t, "cluer-welcome-text"));
}

/// Un punto con título en negrita.
pub(crate) fn point(w: &WelcomeWidgets, title: &str, t: &str) {
    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .css_classes(["cluer-perm-row"])
        .build();
    b.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["cluer-perm-title"]).build());
    b.append(&small(t, "cluer-status"));
    w.body.append(&b);
}

/// Un apartado de «Tus datos», con la marca de si sale o no del equipo.
pub(crate) fn data_line(w: &WelcomeWidgets, line: &DataLine) {
    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .css_classes(["cluer-perm-row"])
        .build();
    let head = gtk::Box::builder().spacing(10).build();
    head.append(
        &gtk::Label::builder().label(line.title).xalign(0.0).css_classes(["cluer-perm-title"]).build(),
    );
    let (tag, class) = if line.stays_here {
        ("se queda en este equipo", "cluer-ok")
    } else {
        ("sale del equipo", "cluer-warn")
    };
    head.append(&gtk::Label::builder().label(tag).xalign(0.0).css_classes([class]).build());
    b.append(&head);
    b.append(&small(&line.text, "cluer-status"));
    w.body.append(&b);
}

/// Estado actual de un proveedor y el botón para configurarlo en Ajustes.
pub(crate) fn status(
    w: &WelcomeWidgets,
    t: &str,
    ready: bool,
    action: &str,
    sender: &ComponentSender<AppModel>,
) {
    let row = gtk::Box::builder().spacing(10).css_classes(["cluer-menu-gap"]).build();
    row.append(&small(t, if ready { "cluer-ok" } else { "cluer-warn" }));
    row.append(&button(action, "cluer-quiet", WelcomeMsg::Configure, sender));
    w.body.append(&row);
}

/// Una caja vacía dentro del cuerpo (para meter las filas de permisos).
pub(crate) fn slot(w: &WelcomeWidgets) -> gtk::Box {
    let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    w.body.append(&b);
    b
}
