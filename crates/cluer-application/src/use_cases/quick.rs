//! Acciones rápidas ("¿Qué digo?", "Preguntas de seguimiento", "Resumen") y la sugerencia
//! automática cuando el interlocutor hace una pregunta.

use std::time::Duration;

use cluer_domain::model::{AudioChannel, Mode, TranscriptEvent};

use crate::question::looks_like_question;

/// Atajos de pregunta con un texto preparado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    WhatToSay,
    FollowUps,
    Summary,
}

impl QuickAction {
    pub const ALL: [QuickAction; 3] = [QuickAction::WhatToSay, QuickAction::FollowUps, QuickAction::Summary];

    /// Texto del botón y de la burbuja del chat.
    pub fn label(self) -> &'static str {
        match self {
            QuickAction::WhatToSay => "¿Qué digo?",
            QuickAction::FollowUps => "Preguntas de seguimiento",
            QuickAction::Summary => "Resumen",
        }
    }

    /// Pregunta que se envía al modelo. `None` = la pregunta por defecto ("¿qué debería responder?").
    pub fn prompt(self) -> Option<&'static str> {
        match self {
            QuickAction::WhatToSay => None,
            QuickAction::FollowUps => Some(
                "Propón 3 preguntas de seguimiento breves e inteligentes que yo podría hacer ahora, \
                 según la conversación y lo que hay en pantalla. Solo la lista numerada.",
            ),
            QuickAction::Summary => Some(
                "Resume la conversación hasta ahora en viñetas breves: temas tratados, decisiones \
                 y pendientes (con responsable si se mencionó).",
            ),
        }
    }
}

/// Tiempo mínimo entre dos sugerencias automáticas (en tiempo de la conversación).
pub const AUTO_SUGGEST_COOLDOWN: Duration = Duration::from_secs(10);

/// Decide cuándo sugerir solo: frase final de "Ellos" que parece pregunta, en un modo con
/// `auto_suggest`, sin otra respuesta en curso y sin repetirse en pocos segundos.
#[derive(Debug, Default)]
pub struct AutoSuggest {
    last: Option<Duration>,
}

impl AutoSuggest {
    pub fn should_suggest(&mut self, mode: &Mode, event: &TranscriptEvent, busy: bool) -> bool {
        let TranscriptEvent::Final(u) = event else { return false };
        if !mode.auto_suggest || busy || u.speaker != AudioChannel::Them || !looks_like_question(&u.text) {
            return false;
        }
        if self.last.is_some_and(|last| u.end.saturating_sub(last) < AUTO_SUGGEST_COOLDOWN) {
            return false;
        }
        self.last = Some(u.end);
        true
    }

    /// Nueva sesión: el reloj de la transcripción vuelve a cero.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::model::Utterance;

    fn fin(speaker: AudioChannel, text: &str, end_s: u64) -> TranscriptEvent {
        TranscriptEvent::Final(Utterance {
            speaker,
            text: text.into(),
            start: Duration::ZERO,
            end: Duration::from_secs(end_s),
        })
    }

    fn mode(auto: bool) -> Mode {
        let mut m = Mode::builtins().remove(0);
        m.auto_suggest = auto;
        m
    }

    #[test]
    fn labels_and_prompts() {
        assert_eq!(
            QuickAction::ALL.map(QuickAction::label),
            ["¿Qué digo?", "Preguntas de seguimiento", "Resumen"]
        );
        assert!(QuickAction::WhatToSay.prompt().is_none());
        assert!(QuickAction::FollowUps.prompt().is_some_and(|p| p.contains("3 preguntas")));
        assert!(QuickAction::Summary.prompt().is_some_and(|p| p.contains("Resume")));
    }

    #[test]
    fn suggests_on_their_questions_with_cooldown() {
        let mut a = AutoSuggest::default();
        let q = "¿Cuál es tu experiencia con Rust?";
        assert!(!a.should_suggest(&mode(false), &fin(AudioChannel::Them, q, 5), false));
        assert!(!a.should_suggest(&mode(true), &fin(AudioChannel::Me, q, 5), false));
        assert!(!a.should_suggest(&mode(true), &fin(AudioChannel::Them, "Vale, perfecto.", 5), false));
        assert!(!a.should_suggest(&mode(true), &fin(AudioChannel::Them, q, 5), true));
        let partial = TranscriptEvent::Partial { speaker: AudioChannel::Them, text: q.into() };
        assert!(!a.should_suggest(&mode(true), &partial, false));

        assert!(a.should_suggest(&mode(true), &fin(AudioChannel::Them, q, 5), false));
        assert!(!a.should_suggest(&mode(true), &fin(AudioChannel::Them, q, 12), false));
        assert!(a.should_suggest(&mode(true), &fin(AudioChannel::Them, q, 15), false));
        a.reset();
        assert!(a.should_suggest(&mode(true), &fin(AudioChannel::Them, q, 1), false));
    }
}
