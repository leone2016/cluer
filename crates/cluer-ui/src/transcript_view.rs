//! Transcripción como un chat: «Ellos» a la izquierda, «Yo» a la derecha. La usan el panel
//! en vivo y el historial (pestaña Transcripción).

use cluer_application::TranscriptLine;
use cluer_domain::model::{AudioChannel, Utterance};
use relm4::gtk::{self, prelude::*};

/// Frases que se muestran a la vez en el panel en vivo (con scroll hasta el final).
pub(crate) const VISIBLE_LINES: usize = 40;

/// Ancho máximo de una burbuja, en caracteres: deja ver de qué lado está cada una.
const BUBBLE_CHARS: i32 = 46;

/// Líneas de una transcripción guardada (todas finales).
pub(crate) fn lines_of(utterances: &[Utterance]) -> Vec<TranscriptLine> {
    utterances
        .iter()
        .map(|u| TranscriptLine { speaker: u.speaker, text: u.text.clone(), partial: false })
        .collect()
}

/// El nombre va solo cuando cambia quien habla, como en un chat.
fn shows_name(prev: Option<&TranscriptLine>, line: &TranscriptLine) -> bool {
    prev.is_none_or(|p| p.speaker != line.speaker)
}

fn side(speaker: AudioChannel) -> (&'static str, &'static str, gtk::Align) {
    match speaker {
        AudioChannel::Me => ("Yo", "me", gtk::Align::End),
        AudioChannel::Them => ("Ellos", "them", gtk::Align::Start),
    }
}

fn bubble(line: &TranscriptLine, with_name: bool) -> gtk::Box {
    let (name, class, align) = side(line.speaker);
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).halign(align).build();
    if with_name {
        let label =
            gtk::Label::builder().label(name).halign(align).css_classes(["cluer-tname", class]).build();
        col.append(&label);
    }
    let text = if line.partial { format!("{}…", line.text) } else { line.text.clone() };
    let body = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(BUBBLE_CHARS)
        .xalign(0.0)
        .halign(align)
        .selectable(!line.partial)
        .css_classes(["cluer-tbubble", class])
        .build();
    if line.partial {
        body.add_css_class("partial");
    }
    col.append(&body);
    col
}

/// Vuelve a dibujar las burbujas en `into`.
pub(crate) fn fill(into: &gtk::Box, lines: &[TranscriptLine], empty: &str) {
    while let Some(c) = into.first_child() {
        into.remove(&c);
    }
    if lines.is_empty() {
        into.append(&gtk::Label::builder().label(empty).xalign(0.0).css_classes(["cluer-muted"]).build());
        return;
    }
    let mut prev = None;
    for line in lines {
        into.append(&bubble(line, shows_name(prev, line)));
        prev = Some(line);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn line(speaker: AudioChannel) -> TranscriptLine {
        TranscriptLine { speaker, text: "x".into(), partial: false }
    }

    #[test]
    fn name_only_when_the_speaker_changes() {
        let them = line(AudioChannel::Them);
        let me = line(AudioChannel::Me);
        assert!(shows_name(None, &them));
        assert!(!shows_name(Some(&them), &them));
        assert!(shows_name(Some(&them), &me));
    }

    #[test]
    fn sides_and_saved_lines() {
        assert_eq!(side(AudioChannel::Me).2, gtk::Align::End);
        assert_eq!(side(AudioChannel::Them).0, "Ellos");
        let u = Utterance {
            speaker: AudioChannel::Me,
            text: "hola".into(),
            start: Duration::ZERO,
            end: Duration::ZERO,
        };
        assert_eq!(
            lines_of(&[u]),
            [TranscriptLine { speaker: AudioChannel::Me, text: "hola".into(), partial: false }]
        );
    }
}
