//! # cluer-stt (etapa 4)
//!
//! Backends previstos, cada uno en su módulo:
//! - `deepgram`: WebSocket (`tokio-tungstenite`), PCM 16 kHz, resultados parciales y finales.
//! - `whisper_local`: `whisper-rs` (whisper.cpp) para modo offline/privado.
//!
//! Se abre **un stream por canal** (Me / Them): así no hace falta diarizar.

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::AudioChannel,
    ports::{SpeechToText, SttStream},
};

/// Marcador de posición hasta la etapa 4.
#[derive(Debug, Default)]
pub struct UnconfiguredStt;

#[async_trait]
impl SpeechToText for UnconfiguredStt {
    fn backend_name(&self) -> &'static str {
        "unconfigured"
    }
    async fn open(&self, _: AudioChannel, _: u32) -> Result<Box<dyn SttStream>, AdapterError> {
        Err(AdapterError::NotImplemented("STT en streaming (etapa 4)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_reports_not_implemented() {
        let stt = UnconfiguredStt;
        assert_eq!(stt.backend_name(), "unconfigured");
        let r = futures::executor::block_on(stt.open(AudioChannel::Me, 16_000));
        assert!(matches!(r, Err(AdapterError::NotImplemented(_))));
    }
}
