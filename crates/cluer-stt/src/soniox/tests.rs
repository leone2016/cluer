//! Pruebas del cliente contra un servidor WebSocket falso en 127.0.0.1 (sin red ni API key).

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame, Secret, TranscriptEvent},
    ports::{Provider, SttProvider, SttSettings},
};
use futures::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{Request, Response},
    },
};

use super::SonioxProvider;

/// Lo que el servidor falso vio llegar.
#[derive(Debug, Default)]
struct Seen {
    auth: Option<String>,
    start: Option<serde_json::Value>,
    audio_bytes: usize,
    keepalives: usize,
    finished: bool,
}

/// Qué responde el servidor falso después de recibir el fin del audio.
#[derive(Clone, Copy)]
enum Script {
    Transcribe,
    RejectKey,
    Garbage,
    DropConnection,
}

async fn fake_soniox(script: Script) -> (String, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Seen::default()));
    let s = seen.clone();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let s2 = s.clone();
        let mut ws = accept_hdr_async(tcp, move |req: &Request, resp: Response| {
            s2.lock().unwrap().auth =
                req.headers().get("authorization").map(|v| v.to_str().unwrap().to_string());
            Ok(resp)
        })
        .await
        .unwrap();
        if let Some(Ok(Message::Text(t))) = ws.next().await {
            s.lock().unwrap().start = serde_json::from_str(&t).ok();
        }
        if let Script::RejectKey = script {
            let err =
                r#"{"tokens":[],"error_code":401,"error_type":"unauthenticated","error_message":"bad key"}"#;
            ws.send(Message::text(err)).await.unwrap();
            return;
        }
        while let Some(Ok(msg)) = ws.next().await {
            match msg {
                Message::Binary(b) => s.lock().unwrap().audio_bytes += b.len(),
                Message::Text(t) if t.is_empty() => {
                    s.lock().unwrap().finished = true;
                    break;
                }
                Message::Text(t) if t.contains("keepalive") => s.lock().unwrap().keepalives += 1,
                _ => {}
            }
        }
        match script {
            Script::Transcribe => {
                for r in [
                    r#"{"tokens":[{"text":"Hola","is_final":true,"start_ms":0,"end_ms":300},{"text":" qué","is_final":false}]}"#,
                    r#"{"tokens":[{"text":" tal","is_final":true,"start_ms":300,"end_ms":600},{"text":"<end>","is_final":true}]}"#,
                    r#"{"tokens":[{"text":"Adiós","is_final":true,"start_ms":700,"end_ms":900}]}"#,
                    r#"{"tokens":[],"finished":true}"#,
                ] {
                    ws.send(Message::text(r)).await.unwrap();
                }
                let _ = ws.close(None).await;
            }
            Script::Garbage => ws.send(Message::text("{oops")).await.unwrap(),
            Script::DropConnection | Script::RejectKey => {}
        }
    });
    (url, seen)
}

fn provider(url: &str, keepalive: Duration) -> SonioxProvider {
    SonioxProvider { url: url.into(), api: "http://127.0.0.1:9/v1".into(), keepalive }
}

fn frame(n: usize) -> AudioFrame {
    AudioFrame {
        channel: AudioChannel::Them,
        sample_rate: 16_000,
        samples: vec![7; n],
        offset: Duration::ZERO,
    }
}

async fn run(
    script: Script,
    keepalive: Duration,
    pause: Duration,
) -> (Vec<Result<TranscriptEvent, AdapterError>>, Arc<Mutex<Seen>>) {
    let (url, seen) = fake_soniox(script).await;
    let settings = SttSettings { provider: "soniox".into(), model: None, language_hints: vec!["es".into()] };
    let stt = provider(&url, keepalive).create(&settings, Some(Secret::new("sk-test"))).unwrap();
    assert_eq!(stt.provider_id(), "soniox");
    let session = stt.open(AudioChannel::Them, 16_000).await.unwrap();
    session.audio.send(&frame(1600)).unwrap();
    tokio::time::sleep(pause).await;
    session.audio.send(&frame(800)).unwrap();
    session.audio.finish();
    let events =
        tokio::time::timeout(Duration::from_secs(5), session.events.collect::<Vec<_>>()).await.unwrap();
    (events, seen)
}

#[tokio::test]
async fn transcribes_and_sends_key_in_header_only() {
    let (events, seen) = run(Script::Transcribe, Duration::from_secs(15), Duration::ZERO).await;
    let seen = seen.lock().unwrap();
    assert_eq!(seen.auth.as_deref(), Some("Bearer sk-test"));
    let start = seen.start.as_ref().unwrap();
    assert!(start.get("api_key").is_none());
    assert_eq!(start["language_hints"][0], "es");
    assert_eq!(seen.audio_bytes, (1600 + 800) * 2);
    assert!(seen.finished);

    let finals: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Ok(TranscriptEvent::Final(u)) => Some(u.text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(finals, ["Hola tal", "Adiós"]);
    assert!(
        events.iter().any(|e| matches!(e, Ok(TranscriptEvent::Partial { text, .. }) if text == "Hola qué"))
    );
}

#[tokio::test]
async fn sends_keepalive_while_silent() {
    let (_, seen) = run(Script::Transcribe, Duration::from_millis(30), Duration::from_millis(150)).await;
    assert!(seen.lock().unwrap().keepalives >= 2);
}

#[tokio::test]
async fn invalid_key_becomes_permission_error() {
    let (events, _) = run(Script::RejectKey, Duration::from_secs(15), Duration::ZERO).await;
    assert!(matches!(&events[..], [Err(AdapterError::PermissionDenied(m))] if m.contains("unauthenticated")));
}

#[tokio::test]
async fn malformed_response_is_reported() {
    let (events, _) = run(Script::Garbage, Duration::from_secs(15), Duration::ZERO).await;
    assert!(matches!(events.last(), Some(Err(AdapterError::Backend(_)))));
}

#[tokio::test]
async fn dropped_connection_ends_events() {
    let (events, _) = run(Script::DropConnection, Duration::from_secs(15), Duration::ZERO).await;
    assert!(events.iter().all(|e| !matches!(e, Ok(TranscriptEvent::Final(_)))));
}

#[tokio::test]
async fn unreachable_server_fails_on_open() {
    let stt = provider("ws://127.0.0.1:9", Duration::from_secs(1))
        .create(&SttSettings::default(), Some(Secret::new("k")))
        .unwrap();
    assert!(matches!(stt.open(AudioChannel::Me, 16_000).await, Err(AdapterError::Backend(_))));
}

#[test]
fn factory_requires_key_and_describes_itself() {
    let p = SonioxProvider::default();
    let info = p.info();
    assert!(info.available && info.needs_api_key);
    assert_eq!(info.id, "soniox");
    assert!(matches!(p.create(&SttSettings::default(), None), Err(AdapterError::PermissionDenied(_))));
}

#[tokio::test]
async fn bad_characters_in_key_are_rejected() {
    let stt = SonioxProvider::default().create(&SttSettings::default(), Some(Secret::new("a\nb"))).unwrap();
    assert!(matches!(stt.open(AudioChannel::Me, 16_000).await, Err(AdapterError::PermissionDenied(_))));
}

#[tokio::test]
async fn sending_after_close_fails() {
    let (url, _) = fake_soniox(Script::DropConnection).await;
    let stt = provider(&url, Duration::from_secs(15))
        .create(&SttSettings::default(), Some(Secret::new("k")))
        .unwrap();
    let session = stt.open(AudioChannel::Me, 16_000).await.unwrap();
    session.audio.finish();
    let _ = session.events.collect::<Vec<_>>().await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(session.audio.send(&frame(10)).is_err());
}

#[test]
fn tls_is_ready_for_wss() {
    super::client::ensure_tls_provider();
    super::client::ensure_tls_provider();
    // Sin motor criptográfico esto hace panic (el fallo que tuvo la primera prueba real).
    let provider = rustls::crypto::CryptoProvider::get_default().unwrap().clone();
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    assert!(!config.alpn_protocols.iter().any(Vec::is_empty));
}

#[tokio::test]
async fn wss_handshake_reaches_tls_without_panic() {
    // Servidor que acepta TCP y cierra: el cliente llega a TLS y debe fallar con error, no con panic.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { drop(listener.accept().await) });
    let stt = provider(&format!("wss://{addr}"), Duration::from_secs(1))
        .create(&SttSettings::default(), Some(Secret::new("k")))
        .unwrap();
    assert!(matches!(stt.open(AudioChannel::Me, 16_000).await, Err(AdapterError::Backend(_))));
}

/// Servidor HTTP falso: responde una vez y devuelve la línea de la petición.
async fn http_once(status: &'static str, body: &'static str) -> (String, tokio::task::JoinHandle<String>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 8192];
        let n = sock.read(&mut buf).await.unwrap();
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let resp =
            format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
        sock.write_all(resp.as_bytes()).await.unwrap();
        req
    });
    (url, task)
}

#[tokio::test]
async fn lists_models_and_monthly_usage() {
    let key = Secret::new("soniox-falsa");
    let (api, req) =
        http_once("200 OK", r#"{"models":[{"id":"stt-rt-v6","transcription_mode":"real_time"}]}"#).await;
    let p = SonioxProvider { url: String::new(), api, keepalive: super::KEEPALIVE };
    assert_eq!(p.models(Some(&key)).await.unwrap()[0].id, "stt-rt-v6");
    let req = req.await.unwrap();
    assert!(req.starts_with("GET /v1/models ") && req.to_lowercase().contains("bearer soniox-falsa"));

    let (api, req) =
        http_once("200 OK", r#"{"total":{"total_cost_usd":"1.5","total_duration_ms":120000}}"#).await;
    let p = SonioxProvider { url: String::new(), api, keepalive: super::KEEPALIVE };
    assert_eq!(p.account(Some(&key)).await.unwrap().lines[0], "Gastado este mes: USD 1.50 (2 min de audio)");
    assert!(req.await.unwrap().starts_with("GET /v1/usage/summary?start_time="));

    let (api, _) = http_once("401 Unauthorized", r#"{"error_type":"unauthenticated","message":"bad"}"#).await;
    let p = SonioxProvider { url: String::new(), api, keepalive: super::KEEPALIVE };
    assert!(matches!(p.models(Some(&key)).await, Err(AdapterError::PermissionDenied(_))));
    assert!(matches!(p.models(None).await, Err(AdapterError::PermissionDenied(_))));
    let (api, _) = http_once("200 OK", "no es json").await;
    let p = SonioxProvider { url: String::new(), api, keepalive: super::KEEPALIVE };
    assert!(p.account(Some(&key)).await.is_err());
    let p = SonioxProvider {
        url: String::new(),
        api: "http://127.0.0.1:9/v1".into(),
        keepalive: super::KEEPALIVE,
    };
    assert!(p.models(Some(&key)).await.is_err());
}
