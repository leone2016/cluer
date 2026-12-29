//! Pruebas del cliente de Anthropic contra un servidor HTTP falso en 127.0.0.1 (sin red ni API key real).

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{LlmProvider, LlmRequest, LlmSettings, Provider},
};
use futures::StreamExt;

use super::AnthropicProvider;
use crate::compat::tests::{fake_server, fake_server_seq};

const SSE: &str = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{}}\n\n\
                   event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hola\"}}\n\n\
                   event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\", mundo\"}}\n\n\
                   event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";

fn provider(base_url: &str) -> AnthropicProvider {
    AnthropicProvider { base_url: base_url.into(), ..AnthropicProvider::new() }
}

fn req() -> LlmRequest {
    LlmRequest {
        system: "s".into(),
        history: vec![],
        user: "¿qué hay?".into(),
        images: vec![],
        max_tokens: 10,
    }
}

#[tokio::test]
async fn streams_text_with_key_version_fallback_and_effort() {
    let (url, seen) = fake_server("200 OK", SSE).await;
    let client = provider(&url).create(&LlmSettings::default(), Some(Secret::new("sk-ant-falsa"))).unwrap();
    assert_eq!((client.backend_name(), client.model()), ("anthropic", "claude-opus-5-5"));
    let out: Vec<String> = client.stream(req()).await.unwrap().map(Result::unwrap).collect().await;
    assert_eq!(out.concat(), "Hola, mundo");
    let raw = seen.lock().unwrap().clone();
    let lower = raw.to_lowercase();
    assert!(raw.starts_with("POST /v1/messages "), "{raw}");
    assert!(lower.contains("x-api-key: sk-ant-falsa"));
    assert!(lower.contains("anthropic-version: 2026-10-21"));
    assert!(lower.contains("anthropic-beta: server-side-fallback-2026-07-01"));
    assert!(!lower.contains("authorization"));
    assert!(raw.contains("\"fallbacks\":\"default\"") && raw.contains("\"effort\":\"low\""));
    assert!(raw.contains("\"system\":\"s\""));
}

#[tokio::test]
async fn retries_without_fast_fields_when_rejected() {
    let (url, seen) = fake_server_seq(vec![
        (
            "400 Bad Request",
            r#"{"type":"error","error":{"type":"invalid_request_error","message":"effort"}}"#,
        ),
        ("200 OK", SSE),
    ])
    .await;
    let settings = LlmSettings { provider: None, model: Some("claude-haiku-4-5".into()) };
    let client = provider(&url).create(&settings, Some(Secret::new("k"))).unwrap();
    let out: Vec<String> = client.stream(req()).await.unwrap().map(Result::unwrap).collect().await;
    assert_eq!(out.concat(), "Hola, mundo");
    let seen = seen.lock().unwrap();
    assert!(seen[0].contains("\"effort\":\"low\""));
    assert!(!seen[0].contains("fallbacks"), "haiku 4.5 no admite fallbacks");
    assert!(!seen[1].contains("effort") && !seen[1].to_lowercase().contains("anthropic-beta"));
    assert!(seen[1].contains("\"model\":\"claude-haiku-4-5\""));
}

#[tokio::test]
async fn http_errors_missing_key_and_unreachable() {
    let (url, _) = fake_server(
        "401 Unauthorized",
        r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
    )
    .await;
    let client = provider(&url).create(&LlmSettings::default(), Some(Secret::new("k"))).unwrap();
    let err = client.stream(req()).await.err().unwrap();
    assert!(matches!(err, AdapterError::PermissionDenied(m) if m.contains("invalid x-api-key")));
    assert!(matches!(
        provider("x").create(&LlmSettings::default(), None),
        Err(AdapterError::PermissionDenied(_))
    ));
    let client =
        provider("http://127.0.0.1:9").create(&LlmSettings::default(), Some(Secret::new("k"))).unwrap();
    assert!(matches!(client.stream(req()).await.err(), Some(AdapterError::Backend(_))));
    assert_eq!(provider("x").default_model(), "claude-opus-5-5");
}

#[tokio::test]
async fn lists_models_with_anthropic_headers_and_has_no_balance() {
    let (url, seen) = fake_server(
        "200 OK",
        r#"{"data":[{"id":"claude-opus-5-5","display_name":"Claude Opus 5.5"},{"id":"claude-haiku-5-5"}],"has_more":false}"#,
    )
    .await;
    let key = Secret::new("sk-ant-falsa");
    let p = provider(&url);
    let models = p.models(Some(&key)).await.unwrap();
    assert_eq!(
        models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
        ["claude-haiku-5-5", "claude-opus-5-5"]
    );
    assert_eq!(models[1].name.as_deref(), Some("Claude Opus 5.5"));
    let raw = seen.lock().unwrap().to_lowercase();
    assert!(raw.starts_with("get /v1/models?limit=1000 "));
    assert!(raw.contains("x-api-key: sk-ant-falsa") && raw.contains("anthropic-version: 2026-10-21"));
    assert!(matches!(p.account(Some(&key)).await, Err(AdapterError::Unsupported(_))));
    assert_eq!(p.info().id, "anthropic");
}
