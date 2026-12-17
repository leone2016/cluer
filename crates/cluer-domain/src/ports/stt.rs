use async_trait::async_trait;

use crate::{
    error::AdapterResult,
    model::{AudioChannel, AudioFrame, TranscriptEvent},
};

/// Stream bidireccional: se envía audio, se reciben eventos de transcripción.
#[async_trait]
pub trait SttStream: std::fmt::Debug + Send {
    async fn send(&mut self, frame: AudioFrame) -> AdapterResult<()>;
    /// `None` cuando el stream se cerró.
    async fn next_event(&mut self) -> Option<AdapterResult<TranscriptEvent>>;
    async fn close(&mut self) -> AdapterResult<()>;
}

/// Speech-to-text en streaming. Implementaciones en `cluer-stt` (nube o whisper local).
#[async_trait]
pub trait SpeechToText: std::fmt::Debug + Send + Sync {
    fn backend_name(&self) -> &'static str;
    async fn open(&self, channel: AudioChannel, sample_rate: u32) -> AdapterResult<Box<dyn SttStream>>;
}
