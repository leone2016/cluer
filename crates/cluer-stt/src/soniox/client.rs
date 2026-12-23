//! Transporte WebSocket con Soniox. Dos tareas tokio: una escribe (audio, keepalive, fin)
//! y otra lee (tokens → eventos). La interfaz hacia fuera es síncrona para el audio.

use std::time::Duration;

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame, Secret, TranscriptEvent},
    ports::{AudioSink, SttSession},
};
use futures::{SinkExt, Stream, StreamExt, stream};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{
        Message,
        client::IntoClientRequest,
        http::{HeaderValue, header::AUTHORIZATION},
    },
};

use super::protocol::{self, Accumulator};

type Event = Result<TranscriptEvent, AdapterError>;

#[derive(Debug)]
enum Command {
    Audio(Vec<u8>),
    Finish,
}

fn backend(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("Soniox: {e}"))
}

/// Fija el motor criptográfico de TLS una sola vez. Explícito para no depender de qué
/// features de `rustls` activen otras dependencias (si hubiera dos, rustls haría panic).
pub(super) fn ensure_tls_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

pub(super) async fn connect(
    url: &str,
    api_key: &Secret,
    start: String,
    channel: AudioChannel,
    keepalive: Duration,
) -> Result<SttSession, AdapterError> {
    ensure_tls_provider();
    let mut request = url.into_client_request().map_err(backend)?;
    let mut auth = HeaderValue::from_str(&format!("Bearer {}", api_key.expose()))
        .map_err(|_| AdapterError::PermissionDenied("la API key contiene caracteres no válidos".into()))?;
    auth.set_sensitive(true);
    request.headers_mut().insert(AUTHORIZATION, auth);

    let (socket, _) = connect_async(request).await.map_err(backend)?;
    let (mut write, read) = socket.split();
    write.send(Message::text(start)).await.map_err(backend)?;

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    tokio::spawn(writer(write, cmd_rx, keepalive));
    tokio::spawn(reader(read, ev_tx, Accumulator::new(channel)));
    Ok(SttSession { audio: Box::new(SonioxSink { tx: cmd_tx }), events: Box::pin(events(ev_rx)) })
}

fn events(rx: UnboundedReceiver<Event>) -> impl Stream<Item = Event> + Send {
    stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) })
}

async fn writer<S>(mut write: S, mut rx: UnboundedReceiver<Command>, keepalive: Duration)
where
    S: futures::Sink<Message> + Unpin,
{
    loop {
        let msg = match tokio::time::timeout(keepalive, rx.recv()).await {
            Ok(Some(Command::Audio(bytes))) => Message::binary(bytes),
            Ok(Some(Command::Finish) | None) => {
                let _ = write.send(Message::text(protocol::FINISH)).await;
                return;
            }
            Err(_) => Message::text(protocol::KEEPALIVE_MSG),
        };
        if write.send(msg).await.is_err() {
            return;
        }
    }
}

async fn reader<R>(mut read: R, tx: UnboundedSender<Event>, mut acc: Accumulator)
where
    R: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    while let Some(msg) = read.next().await {
        let text = match msg {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) => break,
            Ok(_) => continue,
            Err(e) => {
                let _ = tx.send(Err(backend(e)));
                break;
            }
        };
        match protocol::parse(&text) {
            Ok(parsed) => {
                for ev in acc.push(&parsed.tokens) {
                    let _ = tx.send(Ok(ev));
                }
                if parsed.finished {
                    break;
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e));
                return;
            }
        }
    }
    if let Some(ev) = acc.flush() {
        let _ = tx.send(Ok(ev));
    }
}

#[derive(Debug)]
struct SonioxSink {
    tx: UnboundedSender<Command>,
}

impl AudioSink for SonioxSink {
    fn send(&self, frame: &AudioFrame) -> Result<(), AdapterError> {
        self.tx
            .send(Command::Audio(protocol::pcm_bytes(&frame.samples)))
            .map_err(|_| AdapterError::Backend("la sesión de Soniox ya está cerrada".into()))
    }

    fn finish(&self) {
        let _ = self.tx.send(Command::Finish);
    }
}
