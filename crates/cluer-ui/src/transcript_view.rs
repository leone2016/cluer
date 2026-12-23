//! Convierte las líneas de la transcripción en vivo en Pango markup.

use cluer_application::TranscriptLine;
use cluer_domain::model::AudioChannel;
use relm4::gtk::glib;

/// Líneas que se muestran a la vez en el panel.
pub(crate) const VISIBLE_LINES: usize = 12;

pub(crate) fn markup(lines: &[TranscriptLine]) -> String {
    if lines.is_empty() {
        return "<span foreground=\"#8a8a96\">La transcripción aparecerá aquí.</span>".into();
    }
    lines
        .iter()
        .map(|l| {
            let (who, color) = match l.speaker {
                AudioChannel::Me => ("Yo", "#7cc4ff"),
                AudioChannel::Them => ("Ellos", "#ffb86b"),
            };
            let text = glib::markup_escape_text(&l.text);
            let body = if l.partial {
                format!("<span foreground=\"#9a9aa6\">{text}…</span>")
            } else {
                text.to_string()
            };
            format!("<span foreground=\"{color}\"><b>{who}:</b></span> {body}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_styles_lines() {
        assert!(markup(&[]).contains("aparecerá"));
        let lines = [
            TranscriptLine { speaker: AudioChannel::Them, text: "a < b & c".into(), partial: false },
            TranscriptLine { speaker: AudioChannel::Me, text: "hola".into(), partial: true },
        ];
        let m = markup(&lines);
        assert!(m.contains("Ellos:</b></span> a &lt; b &amp; c"));
        assert!(m.contains("#9a9aa6\">hola…"));
    }
}
