//! Pruebas del cliente contra un servidor HTTP falso en 127.0.0.1 (sin red ni API key).

use std::sync::{Arc, Mutex};

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{LlmProvider, LlmRequest, LlmSettings, Provider, ProviderInfo, ProviderKind},
};
use futures::{StreamExt, executor::block_on, stream};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::{CompatProvider, SseDecoder, tokens};

/// Responde una vez con `status` y `body`, y guarda la petición recibida.
pub(crate) async fn fake_server(status: &'static str, body: &'static str) -> (String, Arc<Mutex<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(String::new()));
    let s = seen.clone();
    tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut req = Vec::new();
        let mut buf = vec![0u8; 65536];
        // Leer cabeceras + cuerpo (Content-Length).
        loop {
            let n = sock.read(&mut buf).await.unwrap();
            req.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&req).to_string();
            if let Some(head_end) = text.find("\r\n\r\n") {
                let len = text
                    .lines()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if req.len() >= head_end + 4 + len {
                    break;
                }
            }
        }
        *s.lock().unwrap() = String::from_utf8_lossy(&req).to_string();
        let resp = format!(
            "HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(resp.as_bytes()).await.unwrap();
    });
    (url, seen)
}

fn provider(base_url: &str, needs_key: bool) -> CompatProvider {
    CompatProvider {
        info: ProviderInfo {
            id: "fake",
            name: "Fake",
            kind: if needs_key { ProviderKind::Cloud } else { ProviderKind::Local },
            needs_api_key: needs_key,
            website: "",
            available: true,
        },
        base_url: base_url.into(),
        default_model: "modelo-x",
        tokens_field: "max_tokens",
        fast: Some(serde_json::json!({ "reasoning_effort": "minimal" })),
        models_api: super::ModelsApi::OpenAi,
        account_api: super::AccountApi::DeepSeek,
    }
}

fn req() -> LlmRequest {
    LlmRequest {
        system: "s".into(),
        history: vec![],
        user: "¿qué hay en pantalla?".into(),
        images: vec![],
        max_tokens: 10,
    }
}

const SSE: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"Hola\"}}]}\n\n\
                   data: {\"choices\":[{\"delta\":{\"content\":\", mundo\"}}]}\n\n\
                   data: [DONE]\n\n";

#[tokio::test]
async fn streams_tokens_and_sends_key_model_and_path() {
    let (url, seen) = fake_server("200 OK", SSE).await;
    let client = provider(&url, true).create(&LlmSettings::default(), Some(Secret::new("sk-9"))).unwrap();
    assert_eq!((client.backend_name(), client.model()), ("fake", "modelo-x"));
    let out: Vec<String> = client.stream(req()).await.unwrap().map(Result::unwrap).collect().await;
    assert_eq!(out.concat(), "Hola, mundo");
    let raw = seen.lock().unwrap().clone();
    assert!(raw.starts_with("POST /v1/chat/completions "), "{raw}");
    assert!(raw.to_lowercase().contains("authorization: bearer sk-9"));
    assert!(raw.contains("\"model\":\"modelo-x\""));
    assert!(raw.contains("¿qué hay en pantalla?"));
}

#[tokio::test]
async fn chosen_model_and_no_key_for_local() {
    let (url, seen) = fake_server("200 OK", SSE).await;
    let settings = LlmSettings { provider: None, model: Some("otro".into()) };
    let client = provider(&url, false).create(&settings, None).unwrap();
    let _ = client.stream(req()).await.unwrap().collect::<Vec<_>>().await;
    let raw = seen.lock().unwrap().clone();
    assert!(raw.contains("\"model\":\"otro\""));
    assert!(!raw.to_lowercase().contains("authorization"));
}

/// Dos respuestas seguidas: la primera con `first`, la segunda con 200 + SSE.
async fn fake_server_twice(
    first: &'static str,
    first_body: &'static str,
) -> (String, Arc<Mutex<Vec<String>>>) {
    fake_server_seq(vec![(first, first_body), ("200 OK", SSE)]).await
}

/// Una respuesta por conexión, en orden; guarda cada petición recibida.
pub(crate) async fn fake_server_seq(
    replies: Vec<(&'static str, &'static str)>,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(vec![]));
    let s = seen.clone();
    tokio::spawn(async move {
        for (status, body) in replies {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 65536];
            let n = sock.read(&mut buf).await.unwrap();
            s.lock().unwrap().push(String::from_utf8_lossy(&buf[..n]).to_string());
            let resp = format!(
                "HTTP/1.1 {status}\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        }
    });
    (url, seen)
}

#[tokio::test]
async fn sends_fast_mode_and_retries_without_it_if_rejected() {
    let (url, seen) =
        fake_server_twice("400 Bad Request", r#"{"error":{"message":"minimal not supported"}}"#).await;
    let client = provider(&url, true).create(&LlmSettings::default(), Some(Secret::new("k"))).unwrap();
    let out: Vec<String> = client.stream(req()).await.unwrap().map(Result::unwrap).collect().await;
    assert_eq!(out.concat(), "Hola, mundo");
    let seen = seen.lock().unwrap();
    assert!(seen[0].contains("\"reasoning_effort\":\"minimal\""));
    assert!(!seen[1].contains("reasoning_effort"));
}

#[tokio::test]
async fn http_error_is_translated() {
    let (url, _) = fake_server("401 Unauthorized", r#"{"error":{"message":"Invalid API key"}}"#).await;
    let client = provider(&url, true).create(&LlmSettings::default(), Some(Secret::new("k"))).unwrap();
    let err = client.stream(req()).await.err().unwrap();
    assert!(matches!(err, AdapterError::PermissionDenied(m) if m.contains("Invalid API key")));
}

#[tokio::test]
async fn unreachable_server_and_missing_key() {
    let client =
        provider("http://127.0.0.1:9", true).create(&LlmSettings::default(), Some(Secret::new("k"))).unwrap();
    assert!(matches!(client.stream(req()).await.err(), Some(AdapterError::Backend(_))));
    assert!(matches!(
        provider("x", true).create(&LlmSettings::default(), None),
        Err(AdapterError::PermissionDenied(_))
    ));
    assert_eq!(provider("x", true).info().id, "fake");
    assert_eq!(provider("x", true).default_model(), "modelo-x");
}

#[test]
fn token_stream_stops_on_error_and_on_close() {
    let chunks: Vec<Result<&[u8], &str>> = vec![
        Ok(b"data: {\"choices\":[{\"delta\":{\"content\":\"a\"}}]}\n"),
        Ok(b"data: {\"error\":{\"message\":\"x\"}}\n"),
        Ok(b"data: {\"choices\":[{\"delta\":{\"content\":\"nunca\"}}]}\n"),
    ];
    let out: Vec<_> = block_on(tokens::<SseDecoder, _, _, _>(stream::iter(chunks)).collect());
    assert!(matches!(&out[..], [Ok(a), Err(_)] if a == "a"));

    let cut: Vec<Result<&[u8], &str>> =
        vec![Ok(b"data: {\"choices\":[{\"delta\":{\"content\":\"b\"}}]}\n"), Err("reset")];
    let out: Vec<_> = block_on(tokens::<SseDecoder, _, _, _>(stream::iter(cut)).collect());
    assert!(matches!(&out[..], [Ok(_), Err(AdapterError::Backend(m))] if m.contains("reset")));

    let closed: Vec<Result<&[u8], &str>> =
        vec![Ok(b"data: {\"choices\":[{\"delta\":{\"content\":\"c\"}}]}\n")];
    assert_eq!(block_on(tokens::<SseDecoder, _, _, _>(stream::iter(closed)).collect::<Vec<_>>()).len(), 1);
}

#[tokio::test]
async fn lists_models_and_reads_balance_from_the_web() {
    let key = Secret::new("sk-falsa");
    let (url, seen) =
        fake_server("200 OK", r#"{"data":[{"id":"deepseek-flash"},{"id":"deepseek-pro"}]}"#).await;
    let models = provider(&url, true).models(Some(&key)).await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["deepseek-flash", "deepseek-pro"]);
    let req = seen.lock().unwrap().clone();
    assert!(
        req.starts_with("GET /v1/models ") && req.to_lowercase().contains("authorization: bearer sk-falsa")
    );

    let (url, seen) = fake_server(
        "200 OK",
        r#"{"is_available":true,"balance_infos":[{"currency":"USD","total_balance":"2.00","granted_balance":"0","topped_up_balance":"2.00"}]}"#,
    )
    .await;
    let acc = provider(&url, true).account(Some(&key)).await.unwrap();
    assert_eq!(acc.lines, ["Saldo: USD 2.00 (recargado 2.00, regalado 0)"]);
    assert!(seen.lock().unwrap().starts_with("GET /v1/user/balance "));

    let (url, _) = fake_server("401 Unauthorized", r#"{"error":{"message":"bad key"}}"#).await;
    assert!(matches!(provider(&url, true).models(Some(&key)).await, Err(AdapterError::PermissionDenied(_))));
}

#[tokio::test]
async fn gemini_models_use_google_key_header_and_no_account() {
    let (url, seen) = fake_server(
        "200 OK",
        r#"{"models":[{"name":"models/gemini-x","supportedGenerationMethods":["generateContent"]}]}"#,
    )
    .await;
    let mut p = provider("http://127.0.0.1:9", true);
    p.models_api = super::ModelsApi::Gemini { url: format!("{url}models") };
    p.account_api = super::AccountApi::None;
    let key = Secret::new("g-falsa");
    assert_eq!(p.models(Some(&key)).await.unwrap()[0].id, "gemini-x");
    assert!(seen.lock().unwrap().to_lowercase().contains("x-goog-api-key: g-falsa"));
    assert!(matches!(p.account(Some(&key)).await, Err(AdapterError::Unsupported(_))));

    let (url, _) = fake_server("200 OK", r#"{"data":{"usage":1.5,"limit":null}}"#).await;
    let mut p = provider(&url, true);
    p.account_api = super::AccountApi::OpenRouter;
    assert_eq!(p.account(Some(&key)).await.unwrap().lines[0], "Gastado con esta clave: USD 1.50");
    let (url, _) = fake_server("200 OK", "no es json").await;
    assert!(
        matches!(provider(&url, true).models(None).await, Err(AdapterError::Backend(m)) if m.contains("no válida"))
    );
    assert!(provider("http://127.0.0.1:9", true).models(None).await.is_err());
}

#[tokio::test]
async fn model_without_vision_answers_without_the_screenshot_and_says_so() {
    let no_vision = r#"{"error":{"message":"Multimodal data provided, but model does not support multimodal requests."}}"#;
    let (url, seen) =
        fake_server_seq(vec![("400 Bad Request", no_vision), ("400 Bad Request", "{}"), ("200 OK", SSE)])
            .await;
    let client = provider(&url, false).create(&LlmSettings::default(), None).unwrap();
    let mut r = req();
    r.images = vec![cluer_domain::model::Screenshot {
        format: cluer_domain::model::ImageFormat::Png,
        width: 1,
        height: 1,
        bytes: vec![1],
        taken_at: std::time::SystemTime::now(),
    }];
    let out: Vec<String> = client.stream(r).await.unwrap().map(Result::unwrap).collect().await;
    assert!(out[0].contains("no ve imágenes"));
    assert_eq!(out[1..].concat(), "Hola, mundo");
    let seen = seen.lock().unwrap();
    assert!(seen[0].contains("image_url") && seen[0].contains("reasoning_effort"));
    assert!(!seen[1].contains("image_url") && seen[1].contains("reasoning_effort"));
    assert!(!seen[2].contains("image_url") && !seen[2].contains("reasoning_effort"));
}

#[tokio::test]
async fn bad_request_without_retries_left_is_an_error() {
    let (url, _) =
        fake_server_seq(vec![("400 Bad Request", "{}"), ("400 Bad Request", r#"{"error":"mal"}"#)]).await;
    let client = provider(&url, false).create(&LlmSettings::default(), None).unwrap();
    assert!(matches!(client.stream(req()).await.err(), Some(AdapterError::Backend(m)) if m.contains("mal")));
}

#[tokio::test]
async fn lists_local_ollama_models_and_explains_when_it_is_closed() {
    let (url, seen) = fake_server(
        "200 OK",
        r#"{"models":[{"name":"llama3.2:latest","capabilities":["completion"]},{"name":"nomic-embed-text:latest","capabilities":["embedding"]}]}"#,
    )
    .await;
    let mut p = provider("http://127.0.0.1:9", false);
    p.models_api = super::ModelsApi::Ollama { url: format!("{url}api/tags") };
    let ids: Vec<_> = p.models(None).await.unwrap().into_iter().map(|m| m.id).collect();
    assert_eq!(ids, ["llama3.2:latest"]);
    assert!(seen.lock().unwrap().starts_with("GET /v1/api/tags "));

    p.models_api = super::ModelsApi::Ollama { url: "http://127.0.0.1:9/api/tags".into() };
    assert!(matches!(p.models(None).await, Err(AdapterError::Backend(m)) if m.contains("¿Está abierto?")));
    let client = p.create(&LlmSettings::default(), None).unwrap();
    assert!(
        matches!(client.stream(req()).await.err(), Some(AdapterError::Backend(m)) if m.contains("¿Está abierto?"))
    );
}
