//! Widgets del chat: burbuja de la pregunta (a la derecha) y respuesta en bloques
//! (texto con formato y recuadros de código con números de línea y botón de copiar).

use cluer_domain::ports::{ChatMessage, ChatRole};
use relm4::{
    ComponentSender,
    gtk::{self, gdk, prelude::*},
};

use crate::{
    app::AppModel,
    captures_view,
    icons::{self, Icon},
    markdown::{self, Block},
};

/// Un turno del chat.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Turn {
    /// Vacía = botón "Preguntar" (¿qué digo ahora?).
    pub(crate) question: String,
    pub(crate) answer: String,
    pub(crate) with_screen: bool,
    /// Captura que se mandó con esta pregunta (solo para mostrarla; no se reenvía).
    pub(crate) capture: Option<gdk::Texture>,
    /// Archivo donde se guardó, si se guardó (para enlazarla a la sesión).
    pub(crate) capture_file: Option<String>,
}

impl Turn {
    pub(crate) fn new(question: impl Into<String>, answer: impl Into<String>, with_screen: bool) -> Self {
        Self { question: question.into(), answer: answer.into(), with_screen, ..Self::default() }
    }
}

/// Pone la miniatura de la captura bajo la pregunta (en lugar de la etiqueta «Con captura»).
pub(crate) fn add_capture(col: &gtk::Box, texture: &gdk::Texture, sender: &ComponentSender<AppModel>) {
    let mut child = col.first_child();
    while let Some(c) = child {
        child = c.next_sibling();
        if c.has_css_class("cluer-tag") {
            col.remove(&c);
        }
    }
    col.append(&captures_view::thumbnail(texture, sender));
}

/// Turnos ya respondidos, como historial para el modelo.
pub(crate) fn history(chat: &[Turn]) -> Vec<ChatMessage> {
    chat.iter()
        .filter(|t| !t.answer.is_empty())
        .flat_map(|t| {
            let question = if t.question.is_empty() { DEFAULT_QUESTION } else { &t.question };
            [
                ChatMessage { role: ChatRole::User, text: question.to_owned() },
                ChatMessage { role: ChatRole::Assistant, text: t.answer.clone() },
            ]
        })
        .collect()
}

/// Texto de la burbuja cuando no se escribió nada.
pub(crate) const DEFAULT_QUESTION: &str = "¿Qué digo ahora?";

/// Burbuja de la pregunta, alineada a la derecha, con la marca de captura debajo.
pub(crate) fn question(turn: &Turn) -> gtk::Box {
    let text = if turn.question.is_empty() { DEFAULT_QUESTION } else { &turn.question };
    let bubble = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(40)
        .css_classes(["cluer-bubble"])
        .build();
    let col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .halign(gtk::Align::End)
        .build();
    col.append(&bubble);
    if turn.with_screen {
        let tag = gtk::Box::builder().spacing(6).halign(gtk::Align::End).css_classes(["cluer-tag"]).build();
        tag.append(&icons::image(Icon::Screen, 14));
        tag.append(&gtk::Label::new(Some("Con captura de pantalla")));
        col.append(&tag);
    }
    col
}

/// Rellena `into` con la respuesta ya formateada (se llama de nuevo con cada token).
pub(crate) fn fill_answer(into: &gtk::Box, answer: &str, thinking: bool) {
    while let Some(c) = into.first_child() {
        into.remove(&c);
    }
    if answer.is_empty() {
        let label = if thinking { "Pensando…" } else { "Sin respuesta." };
        into.append(&gtk::Label::builder().label(label).xalign(0.0).css_classes(["cluer-muted"]).build());
        return;
    }
    for block in markdown::parse(answer) {
        match block {
            Block::Text(markup) => into.append(&text_label(&markup)),
            Block::Code { lang, code } => into.append(&code_box(&lang, &code)),
        }
    }
}

fn text_label(markup: &str) -> gtk::Label {
    let l = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        // Ancho natural mínimo: el texto se ajusta al ancho de la tarjeta en vez de ensancharla.
        .width_chars(1)
        .max_width_chars(1)
        .hexpand(true)
        .selectable(true)
        .css_classes(["cluer-answer"])
        .build();
    l.set_markup(markup);
    l
}

fn code_box(lang: &str, code: &str) -> gtk::Box {
    let header = gtk::Box::builder().spacing(8).build();
    header.append(
        &gtk::Label::builder().label(lang).hexpand(true).xalign(0.0).css_classes(["cluer-code-lang"]).build(),
    );
    let copy = gtk::Button::builder()
        .css_classes(["cluer-icon", "cluer-copy"])
        .tooltip_text("Copiar código")
        .build();
    icons::set(&copy, Icon::Copy, 16);
    let text = code.to_owned();
    copy.connect_clicked(move |b| {
        b.clipboard().set_text(&text);
        b.set_tooltip_text(Some("¡Copiado!"));
    });
    header.append(&copy);

    let body = gtk::Label::builder().xalign(0.0).selectable(true).css_classes(["cluer-code"]).build();
    body.set_markup(&markdown::numbered_code(code));
    // Las líneas largas de código hacen scroll horizontal dentro del recuadro.
    let scroll = gtk::ScrolledWindow::builder()
        .vscrollbar_policy(gtk::PolicyType::Never)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(false)
        .propagate_natural_height(true)
        .child(&body)
        .build();

    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .css_classes(["cluer-code-box"])
        .build();
    b.append(&header);
    b.append(&scroll);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_skips_unanswered_turns() {
        let chat = [Turn::new("", "di hola", true), Turn::new("y en python?", "", false)];
        let h = history(&chat);
        assert_eq!(h.len(), 2);
        assert_eq!(h[0], ChatMessage { role: ChatRole::User, text: DEFAULT_QUESTION.into() });
        assert_eq!(h[1].role, ChatRole::Assistant);
    }
}
