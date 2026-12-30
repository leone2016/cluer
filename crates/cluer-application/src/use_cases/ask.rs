//! Caso de uso "Ask": captura (según el modo) + transcripción + modo → LLM en streaming.

use std::sync::Arc;

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, Mode, ScreenshotPolicy, Transcript},
    ports::{ChatMessage, ChatRole, LlmClient, LlmRequest, ScreenCapturer, TokenStream},
};

use crate::prompt;

/// Mensajes anteriores que se reenvían (3 preguntas con su respuesta): suficiente para
/// seguir el hilo sin disparar el coste ni la latencia.
pub const MAX_HISTORY_MESSAGES: usize = 6;

/// Los últimos mensajes del chat, empezando siempre por una pregunta.
fn recent_history(history: &[ChatMessage]) -> Vec<ChatMessage> {
    let mut start = history.len().saturating_sub(MAX_HISTORY_MESSAGES);
    while history.get(start).is_some_and(|m| m.role != ChatRole::User) {
        start += 1;
    }
    history.get(start..).map(<[ChatMessage]>::to_vec).unwrap_or_default()
}

#[derive(Debug)]
pub struct AskAssistant {
    screen: Arc<dyn ScreenCapturer>,
    llm: Arc<dyn LlmClient>,
}

/// Aviso cuando la pregunta sale sin captura. Solo en macOS el motivo habitual es un permiso;
/// si el sistema aún no tiene captura, se dice tal cual (sin mandar a ajustes que no existen).
pub fn capture_warning(os: &str, e: &AdapterError) -> String {
    match (os, e) {
        (_, AdapterError::NotImplemented(_)) => {
            "Sin captura de pantalla: todavía no está disponible en este sistema. La pregunta va sin imagen."
                .into()
        }
        ("macos", _) => format!(
            "Sin captura de pantalla: {e}. Revisa Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla."
        ),
        _ => format!("Sin captura de pantalla: {e}. La pregunta va sin imagen."),
    }
}

impl AskAssistant {
    pub fn new(screen: Arc<dyn ScreenCapturer>, llm: Arc<dyn LlmClient>) -> Self {
        Self { screen, llm }
    }

    /// Construye la petición. Si la captura falla, sigue sin imagen (no bloquea la respuesta).
    pub fn build_request(
        &self,
        mode: &Mode,
        transcript: &Transcript,
        question: Option<&str>,
        history: &[ChatMessage],
    ) -> (LlmRequest, Option<AdapterError>) {
        let mut images = vec![];
        let mut warn = None;
        if mode.screenshot != ScreenshotPolicy::Never {
            match self.screen.capture(&CaptureTarget::ActiveDisplay) {
                Ok(s) => images.push(s),
                Err(e) => warn = Some(e),
            }
        }
        let req = LlmRequest {
            system: prompt::system_prompt(mode),
            history: recent_history(history),
            user: prompt::user_prompt(transcript, question, !images.is_empty()),
            images,
            max_tokens: 1024,
        };
        (req, warn)
    }

    pub async fn execute(
        &self,
        mode: &Mode,
        transcript: &Transcript,
        question: Option<&str>,
        history: &[ChatMessage],
    ) -> Result<TokenStream, AdapterError> {
        let (req, _warn) = self.build_request(mode, transcript, question, history);
        self.llm.stream(req).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use cluer_domain::model::{ImageFormat, Screenshot};
    use futures::{StreamExt, executor::block_on, stream};
    use std::time::SystemTime;

    #[derive(Debug)]
    struct FakeScreen(bool);
    impl ScreenCapturer for FakeScreen {
        fn backend_name(&self) -> &'static str {
            "fake"
        }
        fn capture(&self, _: &CaptureTarget) -> Result<Screenshot, AdapterError> {
            if self.0 {
                Ok(Screenshot {
                    format: ImageFormat::Jpeg,
                    width: 1,
                    height: 1,
                    bytes: vec![0],
                    taken_at: SystemTime::now(),
                })
            } else {
                Err(AdapterError::PermissionDenied("screen".into()))
            }
        }
    }

    #[derive(Debug)]
    struct EchoLlm;
    #[async_trait]
    impl LlmClient for EchoLlm {
        fn backend_name(&self) -> &'static str {
            "echo"
        }
        fn model(&self) -> &'static str {
            "eco-1"
        }
        async fn stream(&self, req: LlmRequest) -> Result<TokenStream, AdapterError> {
            let n = req.images.len();
            Ok(Box::pin(stream::iter(vec![Ok("img=".to_string()), Ok(n.to_string())])))
        }
    }

    #[test]
    fn attaches_screenshot_when_mode_allows() {
        let uc = AskAssistant::new(Arc::new(FakeScreen(true)), Arc::new(EchoLlm));
        let mode = Mode::builtins().remove(0); // OnAsk
        let out: Vec<String> = block_on(async {
            uc.execute(&mode, &Transcript::default(), None, &[])
                .await
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
                .await
        });
        assert_eq!(out.concat(), "img=1");
    }

    #[test]
    fn never_policy_skips_capture() {
        let uc = AskAssistant::new(Arc::new(FakeScreen(false)), Arc::new(EchoLlm));
        let mode = Mode::builtins().into_iter().find(|m| m.screenshot == ScreenshotPolicy::Never).unwrap();
        let (req, warn) = uc.build_request(&mode, &Transcript::default(), None, &[]);
        assert!(req.images.is_empty() && warn.is_none());
        assert!(format!("{uc:?}").contains("AskAssistant"));
        assert_eq!(FakeScreen(true).backend_name(), "fake");
        assert_eq!((EchoLlm.backend_name(), EchoLlm.model()), ("echo", "eco-1"));
    }

    #[test]
    fn continues_without_screenshot_on_error() {
        let uc = AskAssistant::new(Arc::new(FakeScreen(false)), Arc::new(EchoLlm));
        let mode = Mode::builtins().remove(0);
        let (req, warn) = uc.build_request(&mode, &Transcript::default(), Some("hola"), &[]);
        assert_eq!(req.images.len(), 0);
        assert!(matches!(warn, Some(AdapterError::PermissionDenied(_))));
    }

    fn msg(role: ChatRole, text: &str) -> ChatMessage {
        ChatMessage { role, text: text.into() }
    }

    #[test]
    fn sends_only_recent_history_starting_with_a_question() {
        let mut h = vec![];
        for i in 0..5 {
            h.push(msg(ChatRole::User, &format!("p{i}")));
            h.push(msg(ChatRole::Assistant, &format!("r{i}")));
        }
        let recent = recent_history(&h);
        assert_eq!(recent.len(), MAX_HISTORY_MESSAGES);
        assert_eq!(recent.first(), Some(&msg(ChatRole::User, "p2")));
        // Si el corte cae en una respuesta, se salta hasta la siguiente pregunta.
        let odd = &h[1..8];
        let recent = recent_history(odd);
        assert_eq!(recent.first(), Some(&msg(ChatRole::User, "p1")));
        assert_eq!(recent_history(&[]).len(), 0);

        let uc = AskAssistant::new(Arc::new(FakeScreen(false)), Arc::new(EchoLlm));
        let mode = Mode::builtins().remove(0);
        let (req, _) = uc.build_request(&mode, &Transcript::default(), Some("y en python?"), &h);
        assert_eq!(req.history.len(), MAX_HISTORY_MESSAGES);
    }

    /// Las capturas de preguntas anteriores (o de una sesión reanudada) son solo para la
    /// persona: el historial viaja como texto y la única imagen es la captura de ahora.
    #[test]
    fn old_captures_never_go_back_to_the_assistant() {
        let h = vec![msg(ChatRole::User, "¿qué ves?"), msg(ChatRole::Assistant, "un gráfico")];
        let uc = AskAssistant::new(Arc::new(FakeScreen(true)), Arc::new(EchoLlm));
        let with_screen = Mode::builtins().remove(0);
        let (req, _) = uc.build_request(&with_screen, &Transcript::default(), Some("¿y ahora?"), &h);
        assert_eq!(req.images.len(), 1, "solo la captura nueva");
        let never = Mode::builtins().into_iter().find(|m| m.screenshot == ScreenshotPolicy::Never).unwrap();
        let (req, _) = uc.build_request(&never, &Transcript::default(), Some("¿y ahora?"), &h);
        assert!(req.images.is_empty(), "sin captura nueva no va ninguna imagen");
        assert_eq!(req.history.len(), 2);
    }

    #[test]
    fn capture_warnings_depend_on_the_system() {
        let pending = AdapterError::NotImplemented("captura en Linux (etapa 3)");
        let denied = AdapterError::PermissionDenied("pantalla".into());
        for os in ["macos", "windows", "linux"] {
            let w = capture_warning(os, &pending);
            assert!(w.contains("todavía no está disponible") && !w.contains("Ajustes"), "{w}");
        }
        assert!(capture_warning("macos", &denied).contains("Grabación de pantalla"));
        let win = capture_warning("windows", &AdapterError::Backend("falló BitBlt".into()));
        assert!(win.contains("BitBlt") && !win.contains("Privacidad"), "{win}");
    }
}
