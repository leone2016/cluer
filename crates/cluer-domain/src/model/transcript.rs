use std::time::Duration;

use super::audio::AudioChannel;

/// Fragmento de habla transcrito.
#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    pub speaker: AudioChannel,
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// Evento que emite un stream de STT.
#[derive(Debug, Clone, PartialEq)]
pub enum TranscriptEvent {
    /// Hipótesis provisional (se reemplaza por la siguiente).
    Partial { speaker: AudioChannel, text: String },
    /// Fragmento definitivo.
    Final(Utterance),
}

/// Transcripción acumulada de una sesión.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Transcript {
    utterances: Vec<Utterance>,
}

impl Transcript {
    pub fn push(&mut self, u: Utterance) {
        self.utterances.push(u);
    }

    /// Conserva solo los fragmentos para los que `keep` devuelve `true` (en orden).
    pub fn retain(&mut self, keep: impl FnMut(&Utterance) -> bool) {
        self.utterances.retain(keep);
    }

    pub fn utterances(&self) -> &[Utterance] {
        &self.utterances
    }

    pub fn is_empty(&self) -> bool {
        self.utterances.is_empty()
    }

    /// Fragmentos cuyo final cae dentro de los últimos `window` respecto al último fragmento.
    /// Se usa para no mandar toda la sesión al LLM.
    pub fn recent(&self, window: Duration) -> &[Utterance] {
        let Some(last) = self.utterances.last() else {
            return &[];
        };
        let from = last.end.saturating_sub(window);
        let idx = self.utterances.partition_point(|u| u.end < from);
        self.utterances.get(idx..).unwrap_or_default()
    }

    /// Representación en texto plano: `Yo: ...` / `Ellos: ...`.
    pub fn render(utterances: &[Utterance]) -> String {
        utterances
            .iter()
            .map(|u| {
                let who = match u.speaker {
                    AudioChannel::Me => "Yo",
                    AudioChannel::Them => "Ellos",
                };
                format!("{who}: {}", u.text)
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(speaker: AudioChannel, s: u64, e: u64, t: &str) -> Utterance {
        Utterance { speaker, text: t.into(), start: Duration::from_secs(s), end: Duration::from_secs(e) }
    }

    #[test]
    fn recent_returns_only_window() {
        let mut t = Transcript::default();
        t.push(u(AudioChannel::Them, 0, 5, "viejo"));
        t.push(u(AudioChannel::Me, 100, 110, "medio"));
        t.push(u(AudioChannel::Them, 170, 180, "nuevo"));
        let r = t.recent(Duration::from_secs(120));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].text, "medio");
    }

    #[test]
    fn empty_transcript() {
        let t = Transcript::default();
        assert!(t.is_empty());
        assert!(t.recent(Duration::from_secs(60)).is_empty());
        assert!(t.utterances().is_empty());
    }

    #[test]
    fn render_labels_speakers() {
        let s =
            Transcript::render(&[u(AudioChannel::Me, 0, 1, "hola"), u(AudioChannel::Them, 1, 2, "qué tal")]);
        assert_eq!(s, "Yo: hola\nEllos: qué tal");
    }
}
