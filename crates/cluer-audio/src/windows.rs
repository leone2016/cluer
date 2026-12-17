//! Windows (pendiente, etapa 2).
//! - Audio del sistema: WASAPI en modo loopback (`AUDCLNT_STREAMFLAGS_LOOPBACK`) sobre el
//!   dispositivo de render por defecto. Crates candidatas: `wasapi` o `cpal` (soporta loopback
//!   abriendo un dispositivo de salida como entrada).
//! - Micrófono: `cpal` con el dispositivo de entrada por defecto + remuestreo a 16 kHz (`rubato`).

use cluer_domain::{
    AdapterError,
    model::AudioChannel,
    ports::{AudioSource, AudioStream},
};

#[derive(Debug)]
pub(crate) struct WasapiLoopback;
#[derive(Debug)]
pub(crate) struct CpalMic;

impl AudioSource for WasapiLoopback {
    fn channel(&self) -> AudioChannel {
        AudioChannel::Them
    }
    fn backend_name(&self) -> &'static str {
        "windows-wasapi-loopback"
    }
    fn start(&self, _rate: u32) -> Result<AudioStream, AdapterError> {
        Err(AdapterError::NotImplemented("WASAPI loopback (etapa 2)"))
    }
}

impl AudioSource for CpalMic {
    fn channel(&self) -> AudioChannel {
        AudioChannel::Me
    }
    fn backend_name(&self) -> &'static str {
        "windows-cpal-mic"
    }
    fn start(&self, _rate: u32) -> Result<AudioStream, AdapterError> {
        Err(AdapterError::NotImplemented("micrófono con cpal (etapa 2)"))
    }
}
