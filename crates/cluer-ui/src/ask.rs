//! Botón "Preguntar": captura (en un hilo, porque bloquea) → petición → respuesta en streaming.

use std::{sync::Arc, thread};

use cluer_application::AskAssistant;
use cluer_domain::{
    model::{Mode, Transcript},
    ports::{ChatMessage, LlmClient, ScreenCapturer},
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
        if let Some(e) = warn {
            s.input(AppMsg::Notice(format!(
                "Sin captura de pantalla: {e}. Revisa Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla."
            )));
        }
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
    });
}
