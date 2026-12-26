//! Página "Historial": lista de sesiones guardadas y detalle de una (resumen, transcripción
//! y preguntas al asistente). Los datos y las reglas están en `cluer-application::history`.

use std::time::{SystemTime, UNIX_EPOCH};

use cluer_application::use_cases::history::duration_label;
use cluer_domain::model::{Session, SessionEntry, SessionId};
use relm4::{
    ComponentSender,
    gtk::{self, gdk, glib, prelude::*},
};

use crate::{
    app::{AppModel, AppMsg},
    captures_view, chat_view,
    settings_view::{clear, small},
    transcript_view,
};

/// Acciones de la página de historial.
#[derive(Debug)]
pub enum HistoryMsg {
    Show,
    Open(SessionId),
    Back,
    Tab(DetailTab),
    /// Seguir la sesión: carga su chat y empieza a escuchar; al detener se suma a ella.
    Resume(SessionId),
    /// Primer clic pide confirmación; el segundo borra.
    Delete(SessionId),
}

fn send(sender: &ComponentSender<AppModel>, msg: HistoryMsg) {
    sender.input(AppMsg::History(msg));
}

/// Fecha local legible: «mar 23 dic · 14:05».
pub(crate) fn when(t: Option<SystemTime>) -> String {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .and_then(|secs| glib::DateTime::from_unix_local(secs).ok())
        .and_then(|d| d.format("%a %d %b · %H:%M").ok())
        .map_or_else(|| "sin fecha".into(), |s| s.to_string())
}

fn title(text: &str) -> gtk::Label {
    gtk::Label::builder().label(text).xalign(0.0).css_classes(["cluer-perm-title"]).build()
}

/// Lista de sesiones (o el aviso de que no hay / del error).
pub(crate) fn fill_list(
    into: &gtk::Box,
    entries: &Result<Vec<SessionEntry>, String>,
    mode_name: &dyn Fn(&str) -> String,
    sender: &ComponentSender<AppModel>,
) {
    clear(into);
    let entries = match entries {
        Ok(e) if e.is_empty() => {
            into.append(&small(
                "Aún no hay sesiones guardadas. Se guardan solas al detener una sesión en la que se habló.",
                "cluer-status",
            ));
            return;
        }
        Ok(e) => e,
        Err(e) => {
            into.append(&small(e, "cluer-warn"));
            return;
        }
    };
    for e in entries {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        let dur = duration_label(e.started_at, e.ended_at);
        let head = [when(e.started_at), dur, mode_name(&e.mode.0)]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        col.append(&title(&head));
        col.append(&small(&e.preview, "cluer-status"));
        let row = gtk::Button::builder().child(&col).css_classes(["cluer-history-row"]).build();
        let (s, id) = (sender.clone(), e.id.clone());
        row.connect_clicked(move |_| send(&s, HistoryMsg::Open(id.clone())));
        into.append(&row);
    }
}

/// Pestañas del detalle de una sesión (solo se dibuja la elegida).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetailTab {
    #[default]
    Summary,
    Transcript,
    Questions,
}

fn pill(label: &str, active: bool) -> gtk::Button {
    let b = gtk::Button::builder().label(label).css_classes(["cluer-pill"]).build();
    if active {
        b.add_css_class("active");
    }
    b
}

/// Segunda barra (solo en el detalle): atrás, pestañas, reanudar y borrar.
/// Es parte de la página de historial: no toca la barra principal ni su navegación.
pub(crate) fn fill_bar(
    bar: &gtk::Box,
    s: &Session,
    tab: DetailTab,
    confirm_delete: bool,
    sender: &ComponentSender<AppModel>,
) {
    clear(bar);
    let back = pill("← Atrás", false);
    let sc = sender.clone();
    back.connect_clicked(move |_| send(&sc, HistoryMsg::Back));
    bar.append(&back);
    // Textos cortos: la barra cabe en el ancho de la tarjeta sin ensancharla.
    let questions = format!("Preguntas ({})", s.ai_turns.len());
    for (label, t) in [
        ("Resumen", DetailTab::Summary),
        ("Transcripción", DetailTab::Transcript),
        (questions.as_str(), DetailTab::Questions),
    ] {
        let b = pill(label, t == tab);
        if t == DetailTab::Questions {
            b.set_tooltip_text(Some("Preguntas al asistente y sus respuestas"));
        }
        let sc = sender.clone();
        b.connect_clicked(move |_| send(&sc, HistoryMsg::Tab(t)));
        bar.append(&b);
    }
    let spacer = gtk::Box::builder().hexpand(true).build();
    bar.append(&spacer);
    let resume = pill("Reanudar", false);
    resume.set_tooltip_text(Some("Sigue esta sesión: lo nuevo se suma a ella y se rehace el resumen"));
    let (sc, id) = (sender.clone(), s.id.clone());
    resume.connect_clicked(move |_| send(&sc, HistoryMsg::Resume(id.clone())));
    bar.append(&resume);
    let delete = pill(if confirm_delete { "¿Seguro? Borrar" } else { "Borrar" }, false);
    if confirm_delete {
        delete.add_css_class("cluer-danger");
    }
    let (sc, id) = (sender.clone(), s.id.clone());
    delete.connect_clicked(move |_| send(&sc, HistoryMsg::Delete(id.clone())));
    bar.append(&delete);
}

/// Detalle de una sesión: cabecera y la pestaña elegida.
pub(crate) fn fill_detail(
    into: &gtk::Box,
    s: &Session,
    mode_name: &str,
    tab: DetailTab,
    captures: &dyn Fn(usize) -> Vec<gdk::Texture>,
    sender: &ComponentSender<AppModel>,
) {
    clear(into);
    let head = [when(s.started_at), duration_label(s.started_at, s.ended_at), mode_name.to_owned()]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    into.append(&title(&head));
    let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
    match tab {
        DetailTab::Summary => match &s.summary {
            Some(text) => chat_view::fill_answer(&body, text, false),
            None => body.append(&small(
                "Sin resumen (no se pudo hacer o la sesión no tenía conversación).",
                "cluer-status",
            )),
        },
        DetailTab::Questions if s.ai_turns.is_empty() => {
            body.append(&small("En esta sesión no se le preguntó nada al asistente.", "cluer-status"));
        }
        DetailTab::Questions => {
            for (i, (q, a)) in s.ai_turns.iter().enumerate() {
                let question = small(q, "cluer-perm-title");
                question.add_css_class("cluer-menu-gap");
                body.append(&question);
                // Solo para verlas: las capturas guardadas no vuelven al asistente.
                for texture in captures(i) {
                    let thumb = captures_view::thumbnail(&texture, sender);
                    thumb.set_halign(gtk::Align::Start);
                    body.append(&thumb);
                }
                let answer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
                chat_view::fill_answer(&answer, a, false);
                body.append(&answer);
            }
        }
        DetailTab::Transcript => {
            let lines = transcript_view::lines_of(s.transcript.utterances());
            transcript_view::fill(&body, &lines, "Sin transcripción.");
        }
    }
    into.append(&body);
}
