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
        }
    }
}
