//! Construcción pura (sin I/O) del prompt para el LLM. Fácil de testear.

use std::{fmt::Write as _, time::Duration};

use cluer_domain::model::{Mode, Transcript};

/// Ventana de transcripción que se envía al LLM.
pub const TRANSCRIPT_WINDOW: Duration = Duration::from_secs(180);

pub fn system_prompt(mode: &Mode) -> String {
    let mut s = mode.system_prompt.clone();
    for (name, body) in &mode.context_docs {
        let _ = write!(s, "\n\n<documento nombre=\"{name}\">\n{body}\n</documento>");
    }
    s
}

pub fn user_prompt(transcript: &Transcript, question: Option<&str>, has_screenshot: bool) -> String {
    let mut s = String::new();
    let recent = transcript.recent(TRANSCRIPT_WINDOW);
    if !recent.is_empty() {
        s.push_str("<transcripcion>\n");
        s.push_str(&Transcript::render(recent));
        s.push_str("\n</transcripcion>\n\n");
    }
    if has_screenshot {
        s.push_str("Se adjunta captura de la pantalla actual.\n\n");
    }
    match question {
        Some(q) if !q.trim().is_empty() => s.push_str(q.trim()),
        _ => s.push_str("¿Qué debería responder o hacer ahora? Sé breve y directo."),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::model::{AudioChannel, Utterance};

    #[test]
    fn includes_docs_in_system() {
        let mut m = Mode::builtins().remove(0);
        m.context_docs.push(("cv".into(), "Rust 5 años".into()));
        assert!(system_prompt(&m).contains("<documento nombre=\"cv\">"));
    }

    #[test]
    fn user_prompt_has_transcript_and_default_question() {
        let mut t = Transcript::default();
        t.push(Utterance {
            speaker: AudioChannel::Them,
            text: "¿Cuál es tu experiencia?".into(),
            start: Duration::ZERO,
            end: Duration::from_secs(2),
        });
        let p = user_prompt(&t, None, true);
        assert!(p.contains("Ellos: ¿Cuál es tu experiencia?"));
        assert!(p.contains("captura"));
        assert!(p.ends_with("Sé breve y directo."));
    }
}
