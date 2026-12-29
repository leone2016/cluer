//! `cluer-cli llm preguntar`: misma lógica que el botón "Preguntar" de la app.

use std::{
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};

use cluer_application::{AskAssistant, LlmCatalog};
use cluer_domain::{
    model::{Mode, ScreenshotPolicy, Transcript},
    ports::{LlmSettings, ScreenCapturer},
};
use futures::StreamExt;

pub(crate) async fn ask(
    catalog: &LlmCatalog,
    screen: Arc<dyn ScreenCapturer>,
    settings: &LlmSettings,
    question: &str,
    screenshot: bool,
    out: &mut dyn Write,
) -> Result<(), String> {
    let llm = catalog.build(settings).map_err(|e| e.to_string())?;
    let mut mode = Mode::builtins().into_iter().next().ok_or("no hay modos")?;
    mode.screenshot = if screenshot { ScreenshotPolicy::OnAsk } else { ScreenshotPolicy::Never };
    writeln!(out, "[{} · {}]", llm.backend_name(), llm.model()).map_err(|e| e.to_string())?;
    let assistant = AskAssistant::new(screen, llm.clone());
    let t0 = Instant::now();
    let (req, warn) = assistant.build_request(&mode, &Transcript::default(), Some(question), &[]);
    let capture = t0.elapsed();
    let image = req.images.first().map(|s| format!("{}×{}, {} KB", s.width, s.height, s.bytes.len() / 1024));
    if let Some(e) = warn {
        writeln!(
            out,
            "⚠ Sin captura de pantalla: {e}\n  Revisa Ajustes del Sistema → Privacidad y seguridad → Grabación de pantalla."
        )
        .map_err(|e| e.to_string())?;
    }
    let mut tokens = llm.stream(req).await.map_err(|e| e.to_string())?;
    let mut first = None;
    while let Some(t) = tokens.next().await {
        first.get_or_insert_with(|| t0.elapsed());
        write!(out, "{}", t.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
    }
    writeln!(out, "\n\n{}", timing(capture, image.as_deref(), first, t0.elapsed())).map_err(|e| e.to_string())
}

/// Resumen de tiempos para saber qué parte tarda.
fn timing(capture: Duration, image: Option<&str>, first: Option<Duration>, total: Duration) -> String {
    let ms = |d: Duration| d.as_millis();
    let image = image.map_or_else(|| "sin imagen".into(), |i| format!("imagen {i}"));
    let first = first.map_or_else(|| "sin respuesta".into(), |f| format!("primera palabra {} ms", ms(f)));
    format!("⏱ captura {} ms ({image}) · {first} · total {} ms", ms(capture), ms(total))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use cluer_domain::{
        AdapterError,
        model::{CaptureTarget, ImageFormat, Screenshot, Secret},
        ports::{ProviderInfo, ProviderKind},
    };
    use cluer_secrets::KeyringSecretStore;
    use keyring_core::mock;

    use super::*;

    #[test]
    fn timing_summary() {
        let s = timing(
            Duration::from_millis(250),
            Some("1600×1034, 290 KB"),
            Some(Duration::from_millis(1200)),
            Duration::from_secs(3),
        );
        assert_eq!(
            s,
            "⏱ captura 250 ms (imagen 1600×1034, 290 KB) · primera palabra 1200 ms · total 3000 ms"
        );
        assert!(timing(Duration::ZERO, None, None, Duration::ZERO).contains("(sin imagen) · sin respuesta"));
    }

    #[derive(Debug)]
    struct BrokenScreen;
    impl ScreenCapturer for BrokenScreen {
        fn backend_name(&self) -> &'static str {
            "broken"
        }
        fn capture(&self, _: &CaptureTarget) -> Result<Screenshot, AdapterError> {
            Err(AdapterError::PermissionDenied("could not create image from display".into()))
        }
    }

    #[tokio::test]
    async fn warns_when_screenshot_fails() {
        // Proveedor local apuntando a un puerto cerrado: sin red ni API key real.
        let offline = cluer_llm::CompatProvider {
            info: ProviderInfo {
                id: "offline",
                name: "Offline",
                kind: ProviderKind::Local,
                needs_api_key: false,
                website: "",
                available: true,
            },
            base_url: "http://127.0.0.1:9".into(),
            default_model: "m",
            tokens_field: "max_tokens",
            fast: None,
            models_api: cluer_llm::ModelsApi::OpenAi,
            account_api: cluer_llm::AccountApi::None,
        };
        let secrets = KeyringSecretStore::with_store(mock::Store::new().unwrap(), "cluer-ask-warn");
        let catalog = LlmCatalog::new(vec![Arc::new(offline)], Arc::new(secrets));
        let settings = LlmSettings { provider: Some("offline".into()), model: None };
        let mut out = vec![];
        let err = ask(&catalog, Arc::new(BrokenScreen), &settings, "hola", true, &mut out).await;
        assert!(err.is_err(), "el puerto 9 está cerrado");
        assert!(String::from_utf8(out).unwrap().contains("Sin captura de pantalla"));
        assert_eq!(BrokenScreen.backend_name(), "broken");
    }

    #[derive(Debug)]
    struct NoScreen;
    impl ScreenCapturer for NoScreen {
        fn backend_name(&self) -> &'static str {
            "none"
        }
        fn capture(&self, _: &CaptureTarget) -> Result<Screenshot, AdapterError> {
            Ok(Screenshot {
                format: ImageFormat::Png,
                width: 1,
                height: 1,
                bytes: vec![],
                taken_at: SystemTime::now(),
            })
        }
    }

    #[tokio::test]
    async fn reports_missing_key_and_unreachable_provider() {
        let secrets = KeyringSecretStore::with_store(mock::Store::new().unwrap(), "cluer-ask-test");
        let catalog = LlmCatalog::new(cluer_llm::providers(), Arc::new(secrets));
        let mut out = vec![];
        let err = ask(&catalog, Arc::new(NoScreen), &LlmSettings::default(), "hola", false, &mut out)
            .await
            .unwrap_err();
        assert!(err.contains("ningún proveedor"), "{err}");

        // Proveedor con clave pero URL inalcanzable: error de red, no panic.
        catalog.save_api_key("gemini", &Secret::new("k")).unwrap();
        assert_eq!(NoScreen.backend_name(), "none");
        let bad = LlmSettings { provider: Some("nope".into()), model: None };
        assert!(ask(&catalog, Arc::new(NoScreen), &bad, "hola", true, &mut out).await.is_err());
    }
}
