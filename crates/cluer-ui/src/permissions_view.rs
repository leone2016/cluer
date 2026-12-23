//! Página "Permisos": una fila por permiso con su estado y el botón que corresponde.

use cluer_application::use_cases::permissions::{PermissionAction, PermissionRow};
use cluer_domain::ports::PermissionStatus;
use relm4::{
    ComponentSender,
    gtk::{self, prelude::*},
};

use crate::app::{AppModel, AppMsg};

fn state_class(s: PermissionStatus) -> &'static str {
    match s {
        PermissionStatus::Granted | PermissionStatus::NotApplicable => "cluer-ok",
        PermissionStatus::Denied => "cluer-bad",
        PermissionStatus::NotDetermined | PermissionStatus::Unknown => "cluer-warn",
    }
}

fn row(r: &PermissionRow, sender: &ComponentSender<AppModel>) -> gtk::Box {
    let title = gtk::Label::builder().label(r.label).xalign(0.0).css_classes(["cluer-perm-title"]).build();
    let state = gtk::Label::builder().label(r.state).xalign(0.0).css_classes([state_class(r.status)]).build();
    let why = gtk::Label::builder()
        .label(r.why)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes(["cluer-status"])
        .build();
    let head = gtk::Box::builder().spacing(10).build();
    head.append(&title);
    head.append(&state);
    let text = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).build();
    text.append(&head);
    text.append(&why);

    let line = gtk::Box::builder().spacing(12).css_classes(["cluer-perm-row"]).build();
    line.append(&text);
    if let Some(action) = r.action {
        let (label, msg): (&str, fn(_) -> AppMsg) = match action {
            PermissionAction::Request => ("Pedir", AppMsg::RequestPermission),
            PermissionAction::OpenSettings => ("Abrir Ajustes", AppMsg::OpenPermissionSettings),
        };
        let b = gtk::Button::builder()
            .label(label)
            .valign(gtk::Align::Center)
            .css_classes(["cluer-pill"])
            .build();
        let (s, p) = (sender.clone(), r.permission);
        b.connect_clicked(move |_| s.input(msg(p)));
        line.append(&b);
    }
    line
}

/// Rehace la lista de permisos.
pub(crate) fn fill(into: &gtk::Box, rows: &[PermissionRow], sender: &ComponentSender<AppModel>) {
    while let Some(c) = into.first_child() {
        into.remove(&c);
    }
    if rows.is_empty() {
        into.append(&gtk::Label::builder().label("Este sistema no necesita permisos.").xalign(0.0).build());
    }
    for r in rows {
        into.append(&row(r, sender));
    }
    let note = gtk::Label::builder()
        .label(
            "Si ya diste un permiso en Ajustes y sigue sin funcionar, cierra y vuelve a abrir Cluer. \
             En desarrollo el permiso queda a nombre de la terminal desde la que lo abres.",
        )
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(1)
        .hexpand(true)
        .css_classes(["cluer-status"])
        .build();
    let recheck = gtk::Button::builder()
        .label("Volver a comprobar")
        .halign(gtk::Align::Start)
        .css_classes(["cluer-pill"])
        .build();
    let s = sender.clone();
    recheck.connect_clicked(move |_| s.input(AppMsg::RefreshPermissions));
    into.append(&note);
    into.append(&recheck);
}
