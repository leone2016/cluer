//! Transcripción en tiempo real.
//!
//! - **Strategy:** cada proveedor (Soniox, Deepgram, modelo local…) implementa [`SpeechToText`].
//! - **Factory:** cada proveedor expone un [`SttProvider`] que sabe describirse y crear su
//!   [`SpeechToText`] a partir de la configuración y la API key. Añadir un proveedor no
//!   cambia el dominio, los casos de uso ni la UI.

use std::{pin::Pin, sync::Arc};

use async_trait::async_trait;
use futures_core::Stream;

use super::provider::Provider;
use crate::{
    error::AdapterResult,
    model::{AudioChannel, AudioFrame, Secret, TranscriptEvent},
};

/// Eventos de transcripción. Termina cuando el proveedor cierra la sesión.
pub type TranscriptStream = Pin<Box<dyn Stream<Item = AdapterResult<TranscriptEvent>> + Send>>;

/// Entrada de audio de una sesión. Síncrona y sin bloqueo: se puede llamar desde el hilo de captura.
pub trait AudioSink: std::fmt::Debug + Send + Sync {
    fn send(&self, frame: &AudioFrame) -> AdapterResult<()>;
    /// No llegará más audio: el proveedor termina de transcribir y cierra los eventos.
    fn finish(&self);
}

/// Una sesión abierta: se escribe audio en `audio` y se leen eventos de `events`.
pub struct SttSession {
    pub audio: Box<dyn AudioSink>,
    pub events: TranscriptStream,
}

impl std::fmt::Debug for SttSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SttSession").field("audio", &self.audio).finish_non_exhaustive()
    }
}

/// Strategy: un motor de transcripción ya configurado.
#[async_trait]
pub trait SpeechToText: std::fmt::Debug + Send + Sync {
    fn provider_id(&self) -> &'static str;
    /// Abre una sesión para un canal (Yo / Ellos). PCM s16le mono a `sample_rate`.
    async fn open(&self, channel: AudioChannel, sample_rate: u32) -> AdapterResult<SttSession>;
}

/// Configuración elegida por la persona usuaria (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SttSettings {
    pub provider: String,
    /// Modelo; `None` = el recomendado por el proveedor.
    pub model: Option<String>,
    /// Idiomas esperados, en códigos ISO 639-1 (`es`, `en`…).
    pub language_hints: Vec<String>,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self { provider: "soniox".into(), model: None, language_hints: vec!["es".into(), "en".into()] }
    }
}

/// Factory: crea el [`SpeechToText`] de un proveedor (se describe con [`Provider::info`]).
pub trait SttProvider: Provider {
    /// Modelo que se usa si la persona no elige otro.
    fn default_model(&self) -> &'static str;
    fn create(&self, settings: &SttSettings, api_key: Option<Secret>)
    -> AdapterResult<Arc<dyn SpeechToText>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Sink;
    impl AudioSink for Sink {
        fn send(&self, _: &AudioFrame) -> AdapterResult<()> {
            Ok(())
        }
        fn finish(&self) {}
    }

    #[test]
    fn defaults_and_debug() {
        let s = SttSettings::default();
        assert_eq!(s.provider, "soniox");
        assert_eq!(s.language_hints, ["es", "en"]);
        let session = SttSession { audio: Box::new(Sink), events: Box::pin(futures_core_empty()) };
        assert!(format!("{session:?}").contains("SttSession"));
        session.audio.finish();
        assert!(
            session
                .audio
                .send(&AudioFrame {
                    channel: AudioChannel::Me,
                    sample_rate: 16_000,
                    samples: vec![],
                    offset: std::time::Duration::ZERO
                })
                .is_ok()
        );
    }

    /// Stream vacío sin depender de `futures` en el dominio.
    fn futures_core_empty() -> impl Stream<Item = AdapterResult<TranscriptEvent>> + Send {
        struct Empty;
        impl Stream for Empty {
            type Item = AdapterResult<TranscriptEvent>;
            fn poll_next(
                self: Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<Option<Self::Item>> {
                std::task::Poll::Ready(None)
            }
        }
        Empty
    }
}
