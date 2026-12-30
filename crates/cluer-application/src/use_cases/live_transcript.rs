//! Estado de la transcripción en vivo de una sesión: frases finales + el parcial en curso de cada canal.
//! Incluye el filtro de eco (ver `echo.rs`): lo que "Yo" repite de "Ellos" no se guarda.

use cluer_domain::model::{AudioChannel, Transcript, TranscriptEvent, Utterance};

use super::echo::is_echo;

/// Cuántas frases recientes del otro canal se comparan para detectar eco.
const ECHO_LOOKBACK: usize = 6;

/// Una línea lista para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriptLine {
    pub speaker: AudioChannel,
    pub text: String,
    /// `true` mientras el proveedor aún puede corregirla.
    pub partial: bool,
}

#[derive(Debug)]
pub struct LiveTranscript {
    transcript: Transcript,
    partial_me: Option<String>,
    partial_them: Option<String>,
    echo_filter: bool,
    echoes_dropped: usize,
}

impl Default for LiveTranscript {
    fn default() -> Self {
        Self::new(true)
    }
}

impl LiveTranscript {
    /// `echo_filter = false` si se usan auriculares (no hay eco que quitar).
    pub fn new(echo_filter: bool) -> Self {
        Self {
            transcript: Transcript::default(),
            partial_me: None,
            partial_them: None,
            echo_filter,
            echoes_dropped: 0,
        }
    }

    pub fn apply(&mut self, event: TranscriptEvent) {
        match event {
            TranscriptEvent::Partial { speaker, text } => *self.partial_mut(speaker) = Some(text),
            TranscriptEvent::Final(u) => {
                *self.partial_mut(u.speaker) = None;
                self.push_final(u);
            }
        }
    }

    /// Frases de "Yo" descartadas por ser eco de "Ellos".
    pub fn echoes_dropped(&self) -> usize {
        self.echoes_dropped
    }

    fn push_final(&mut self, u: Utterance) {
        if !self.echo_filter {
            return self.transcript.push(u);
        }
        match u.speaker {
            // El eco puede llegar después de la frase original…
            AudioChannel::Me if self.recent(AudioChannel::Them).any(|t| is_echo(&t.text, &u.text)) => {
                self.echoes_dropped += 1;
            }
            // …o antes, si el STT del micrófono fue más rápido.
            AudioChannel::Them => {
                let before = self.transcript.utterances().len();
                let start = before.saturating_sub(ECHO_LOOKBACK);
                let mut idx = 0;
                self.transcript.retain(|old| {
                    let keep = idx < start || old.speaker != AudioChannel::Me || !is_echo(&old.text, &u.text);
                    idx += 1;
                    keep
                });
                self.echoes_dropped += before - self.transcript.utterances().len();
                self.transcript.push(u);
            }
            AudioChannel::Me => self.transcript.push(u),
        }
    }

    fn recent(&self, speaker: AudioChannel) -> impl Iterator<Item = &Utterance> {
        self.transcript.utterances().iter().rev().filter(move |u| u.speaker == speaker).take(ECHO_LOOKBACK)
    }

    /// Parcial de "Yo" que es eco de lo que suena: no se muestra.
    fn partial_me_is_echo(&self, text: &str) -> bool {
        self.echo_filter
            && (self.partial_them.as_deref().is_some_and(|t| is_echo(t, text))
                || self.recent(AudioChannel::Them).any(|t| is_echo(&t.text, text)))
    }

    fn partial_mut(&mut self, speaker: AudioChannel) -> &mut Option<String> {
        match speaker {
            AudioChannel::Me => &mut self.partial_me,
            AudioChannel::Them => &mut self.partial_them,
        }
    }

    pub fn transcript(&self) -> &Transcript {
        &self.transcript
    }

    /// Últimas `max` líneas: las finales en orden y, al final, los parciales en curso.
    pub fn lines(&self, max: usize) -> Vec<TranscriptLine> {
        let finals = self.transcript.utterances().iter().map(|u| TranscriptLine {
            speaker: u.speaker,
            text: u.text.clone(),
            partial: false,
        });
        let me = self.partial_me.as_ref().filter(|t| !self.partial_me_is_echo(t));
        let partials = [(AudioChannel::Them, self.partial_them.as_ref()), (AudioChannel::Me, me)]
            .into_iter()
            .filter_map(|(speaker, p)| {
                p.map(|text| TranscriptLine { speaker, text: text.clone(), partial: true })
            });
        let all: Vec<_> = finals.chain(partials).collect();
        let skip = all.len().saturating_sub(max);
        all.into_iter().skip(skip).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cluer_domain::model::Utterance;

    use super::*;

    fn fin(speaker: AudioChannel, text: &str) -> TranscriptEvent {
        TranscriptEvent::Final(Utterance {
            speaker,
            text: text.into(),
            start: Duration::ZERO,
            end: Duration::ZERO,
        })
    }

    fn part(speaker: AudioChannel, text: &str) -> TranscriptEvent {
        TranscriptEvent::Partial { speaker, text: text.into() }
    }

    #[test]
    fn partial_is_replaced_then_finalized() {
        let mut t = LiveTranscript::default();
        t.apply(part(AudioChannel::Them, "Hol"));
        t.apply(part(AudioChannel::Them, "Hola qué"));
        t.apply(part(AudioChannel::Me, "Bien"));
        let lines = t.lines(10);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.partial));
        assert_eq!(lines[0].text, "Hola qué");

        t.apply(fin(AudioChannel::Them, "Hola, ¿qué tal?"));
        let lines = t.lines(10);
        assert_eq!(
            lines[0],
            TranscriptLine { speaker: AudioChannel::Them, text: "Hola, ¿qué tal?".into(), partial: false }
        );
        assert_eq!(lines[1].speaker, AudioChannel::Me);
        assert!(lines[1].partial);
        t.apply(fin(AudioChannel::Me, "Bien"));
        assert_eq!(t.transcript().utterances().len(), 2);
    }

    #[test]
    fn echo_of_them_on_my_mic_is_dropped_in_any_order() {
        let mut t = LiveTranscript::default();
        // El eco llega después.
        t.apply(fin(AudioChannel::Them, "¿Te acuerdas de Yuri? Lo vimos en Cancún."));
        t.apply(part(AudioChannel::Me, "Te acuerdas de Yuri"));
        assert_eq!(t.lines(10).len(), 1, "el parcial de eco no se muestra");
        t.apply(fin(AudioChannel::Me, "¿Te acuerdas de Yuri? Lo vimos en Cancún"));
        // El eco llega antes.
        t.apply(fin(AudioChannel::Me, "Era el FlutterConf LATAM."));
        t.apply(part(AudioChannel::Them, "Era el Flutter"));
        t.apply(part(AudioChannel::Me, "Era el FlutterCon"));
        assert_eq!(t.lines(10).iter().filter(|l| l.partial).count(), 1);
        t.apply(fin(AudioChannel::Them, "Era el FlutterConf LATAM."));
        // Lo que digo yo de verdad se mantiene.
        t.apply(fin(AudioChannel::Me, "Perfecto, cuéntame más"));
        let who: Vec<_> = t.lines(10).into_iter().map(|l| l.speaker).collect();
        assert_eq!(who, [AudioChannel::Them, AudioChannel::Them, AudioChannel::Me]);
        assert_eq!(t.echoes_dropped(), 2);
    }

    #[test]
    fn echo_filter_can_be_disabled_for_headphones() {
        let mut t = LiveTranscript::new(false);
        t.apply(fin(AudioChannel::Them, "Hola"));
        t.apply(part(AudioChannel::Me, "Hola"));
        assert_eq!(t.lines(10).len(), 2);
        t.apply(fin(AudioChannel::Me, "Hola"));
        assert_eq!(t.transcript().utterances().len(), 2);
        assert_eq!(t.echoes_dropped(), 0);
    }

    #[test]
    fn keeps_only_the_last_lines() {
        let mut t = LiveTranscript::default();
        for i in 0..5 {
            t.apply(fin(AudioChannel::Me, &i.to_string()));
        }
        let texts: Vec<_> = t.lines(2).into_iter().map(|l| l.text).collect();
        assert_eq!(texts, ["3", "4"]);
        assert_eq!(t.lines(0).len(), 0);
    }
}
