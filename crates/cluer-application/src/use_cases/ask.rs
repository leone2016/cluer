//! Caso de uso "Ask": captura (según el modo) + transcripción + modo → LLM en streaming.

use std::sync::Arc;

use cluer_domain::{
    AdapterError,
    model::{CaptureTarget, Mode, ScreenshotPolicy, Transcript},
    ports::{LlmClient, LlmRequest, ScreenCapturer, TokenStream},
};

use crate::prompt;

#[derive(Debug)]
pub struct AskAssistant {
    screen: Arc<dyn ScreenCapturer>,
    llm: Arc<dyn LlmClient>,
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
    ) -> Result<TokenStream, AdapterError> {
        let (req, _warn) = self.build_request(mode, transcript, question);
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
            uc.execute(&mode, &Transcript::default(), None).await.unwrap().map(|r| r.unwrap()).collect().await
        });
        assert_eq!(out.concat(), "img=1");
    }

    #[test]
    fn never_policy_skips_capture() {
        let uc = AskAssistant::new(Arc::new(FakeScreen(false)), Arc::new(EchoLlm));
        let mode = Mode::builtins().into_iter().find(|m| m.screenshot == ScreenshotPolicy::Never).unwrap();
        let (req, warn) = uc.build_request(&mode, &Transcript::default(), None);
        assert!(req.images.is_empty() && warn.is_none());
        assert!(format!("{uc:?}").contains("AskAssistant"));
        assert_eq!(FakeScreen(true).backend_name(), "fake");
        assert_eq!((EchoLlm.backend_name(), EchoLlm.model()), ("echo", "eco-1"));
    }

    #[test]
    fn continues_without_screenshot_on_error() {
        let uc = AskAssistant::new(Arc::new(FakeScreen(false)), Arc::new(EchoLlm));
        let mode = Mode::builtins().remove(0);
        let (req, warn) = uc.build_request(&mode, &Transcript::default(), Some("hola"));
        assert!(req.images.is_empty());
        assert!(matches!(warn, Some(AdapterError::PermissionDenied(_))));
    }
}
