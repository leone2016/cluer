//! Botón "Preguntar": captura (en un hilo, porque bloquea) → petición → respuesta en streaming.

use std::{sync::Arc, thread};

use cluer_application::AskAssistant;
use cluer_domain::{
    model::{Mode, Transcript},
    ports::{ChatMessage, LlmClient, LlmRequest, ScreenCapturer},
};
use futures::StreamExt;
use relm4::ComponentSender;

use crate::app::{AppModel, AppMsg};

/// Lo que se pregunta: modo, conversación, pregunta escrita y chat anterior.
#[derive(Debug)]
pub(crate) struct Question {
    pub(crate) mode: Mode,
    pub(crate) transcript: Transcript,
    pub(crate) text: Option<String>,
    pub(crate) history: Vec<ChatMessage>,
}

pub(crate) fn spawn(
    screen: Arc<dyn ScreenCapturer>,
    llm: Arc<dyn LlmClient>,
    q: Question,
    sender: &ComponentSender<AppModel>,
) {
    let s = sender.clone();
    thread::spawn(move || {
        let assistant = AskAssistant::new(screen, llm.clone());
        let (req, warn) = assistant.build_request(&q.mode, &q.transcript, q.text.as_deref(), &q.history);
        // Para mostrarla (y guardarla) en el chat: no se vuelve a mandar al asistente.
        if let Some(shot) = req.images.first() {
            s.input(AppMsg::Captured(shot.clone()));
        }
        if let Some(e) = warn {
            s.input(AppMsg::Notice(format!(
                "Sin captura de pantalla: {e}. Revisa Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla."
            )));
        }
        stream(llm, req, &s);
    });
}

/// Manda la petición y entrega la respuesta token a token (`AnswerToken` → `AnswerDone`/`AnswerFailed`).
pub(crate) fn stream(llm: Arc<dyn LlmClient>, req: LlmRequest, sender: &ComponentSender<AppModel>) {
    let s = sender.clone();
    relm4::spawn(async move {
        match llm.stream(req).await {
            Ok(mut tokens) => {
                while let Some(t) = tokens.next().await {
                    match t {
                        Ok(t) => s.input(AppMsg::AnswerToken(t)),
                        Err(e) => return s.input(AppMsg::AnswerFailed(e.to_string())),
                    }
                }
                s.input(AppMsg::AnswerDone);
            }
            Err(e) => s.input(AppMsg::AnswerFailed(e.to_string())),
        }
    });
}
