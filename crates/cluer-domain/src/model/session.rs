use std::time::SystemTime;

use super::{mode::ModeId, transcript::Transcript};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SessionId(pub String);

impl SessionId {
    /// Id basado en timestamp; suficiente para almacenamiento local.
    pub fn new_now() -> Self {
        let ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or_default();
        SessionId(format!("s-{ms}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    Running,
    Stopped,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: SessionId,
    pub mode: ModeId,
    pub state: SessionState,
    pub started_at: Option<SystemTime>,
    pub ended_at: Option<SystemTime>,
    pub transcript: Transcript,
    /// Pares (pregunta, respuesta) generados por el LLM.
    pub ai_turns: Vec<(String, String)>,
    /// Resumen y acciones que hace el LLM al terminar.
    pub summary: Option<String>,
    /// Capturas guardadas (solo para la persona; no se reenvían al asistente).
    pub captures: Vec<SessionCapture>,
}

/// Captura de pantalla que acompañó a una pregunta de la sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCapture {
    /// Índice de la pregunta en [`Session::ai_turns`].
    pub turn: usize,
    /// Nombre del archivo dentro de la carpeta de capturas de la sesión.
    pub file: String,
}

/// Lo que muestra la lista del historial (sin cargar la sesión entera).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub id: SessionId,
    pub mode: ModeId,
    pub started_at: Option<SystemTime>,
    pub ended_at: Option<SystemTime>,
    /// Primera línea del resumen, la primera pregunta o lo primero que se dijo.
    pub preview: String,
}

/// Largo máximo de [`SessionEntry::preview`], en caracteres.
pub const PREVIEW_CHARS: usize = 90;

fn shorten(text: &str) -> String {
    // Sin títulos de Markdown ni negritas: la vista previa es texto plano.
    let line = text
        .lines()
        .map(|l| l.replace("**", ""))
        .map(|l| l.trim().trim_start_matches(['-', '*', ' ']).to_owned())
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or_default();
    let line = line.as_str();
    if line.chars().count() <= PREVIEW_CHARS {
        return line.to_owned();
    }
    let cut: String = line.chars().take(PREVIEW_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

impl Session {
    pub fn new(mode: ModeId) -> Self {
        Self {
            id: SessionId::new_now(),
            mode,
            state: SessionState::Idle,
            started_at: None,
            ended_at: None,
            transcript: Transcript::default(),
            ai_turns: vec![],
            summary: None,
            captures: vec![],
        }
    }

    /// Capturas de la pregunta `turn`.
    pub fn captures_of(&self, turn: usize) -> impl Iterator<Item = &SessionCapture> {
        self.captures.iter().filter(move |c| c.turn == turn)
    }

    /// No vale la pena guardar una sesión en la que no se dijo ni preguntó nada.
    pub fn is_empty(&self) -> bool {
        self.transcript.is_empty() && self.ai_turns.is_empty()
    }

    pub fn preview(&self) -> String {
        let source = self
            .summary
            .as_deref()
            .or_else(|| self.ai_turns.first().map(|(q, _)| q.as_str()))
            .or_else(|| self.transcript.utterances().first().map(|u| u.text.as_str()))
            .unwrap_or("Sesión sin contenido");
        shorten(source)
    }

    pub fn entry(&self) -> SessionEntry {
        SessionEntry {
            id: self.id.clone(),
            mode: self.mode.clone(),
            started_at: self.started_at,
            ended_at: self.ended_at,
            preview: self.preview(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::model::{AudioChannel, Utterance};

    #[test]
    fn preview_prefers_summary_then_question_then_speech() {
        let mut s = Session::new(ModeId("general".into()));
        assert!(s.is_empty());
        assert_eq!(s.preview(), "Sesión sin contenido");
        s.transcript.push(Utterance {
            speaker: AudioChannel::Them,
            text: "Hola, ¿empezamos?".into(),
            start: Duration::ZERO,
            end: Duration::from_secs(1),
        });
        assert!(!s.is_empty());
        assert_eq!(s.preview(), "Hola, ¿empezamos?");
        s.ai_turns.push(("¿Qué respondo?".into(), "Di que sí".into()));
        assert_eq!(s.preview(), "¿Qué respondo?");
        s.summary = Some("\n## **Resumen**\nReunión de ventas".into());
        assert_eq!(s.preview(), "Reunión de ventas");
        s.captures.push(SessionCapture { turn: 0, file: "c-1.webp".into() });
        s.captures.push(SessionCapture { turn: 2, file: "c-2.webp".into() });
        assert_eq!(s.captures_of(0).count(), 1);
        assert_eq!(s.captures_of(1).count(), 0);
        let long = "a".repeat(200);
        s.summary = Some(long);
        let p = s.entry().preview;
        assert_eq!(p.chars().count(), PREVIEW_CHARS);
        assert!(p.ends_with('…'));
    }
}
