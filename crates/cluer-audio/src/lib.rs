//! # cluer-audio
//!
//! | Plataforma | Audio del sistema (Them) | Micrófono (Me) |
//! |---|---|---|
//! | macOS   | `cpal` loopback nativo (Core Audio Process Taps, macOS 14.6+) | `cpal` (Core Audio) |
//! | Windows | `cpal` WASAPI loopback (salida por defecto abierta como entrada) | `cpal` (WASAPI) |
//! | Linux   | `parec` sobre `@DEFAULT_MONITOR@` (`PulseAudio` / `PipeWire`) | `parec` sobre `@DEFAULT_SOURCE@` |
//!
//! Todas las fuentes entregan PCM s16le mono a la frecuencia pedida (16 kHz para STT).

use std::sync::Arc;

use cluer_domain::ports::AudioSource;

#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))] // lo usan macOS y Windows (cpal)
mod framer;
mod pcm_process;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

pub use pcm_process::PcmProcessSource;

/// Fuente del audio del sistema (lo que dice el interlocutor).
pub fn system_audio_source() -> Arc<dyn AudioSource> {
    #[cfg(target_os = "macos")]
    return Arc::new(macos::system_audio());
    #[cfg(windows)]
    return Arc::new(windows::system_audio());
    #[cfg(target_os = "linux")]
    return Arc::new(linux::system_audio());
}

/// Fuente del micrófono (lo que dice el usuario).
pub fn microphone_source() -> Arc<dyn AudioSource> {
    #[cfg(target_os = "macos")]
    return Arc::new(macos::microphone());
    #[cfg(windows)]
    return Arc::new(windows::microphone());
    #[cfg(target_os = "linux")]
    return Arc::new(linux::microphone());
}

#[cfg(test)]
mod tests {
    use cluer_domain::model::AudioChannel;

    #[test]
    fn factories_assign_channels() {
        assert_eq!(super::microphone_source().channel(), AudioChannel::Me);
        assert_eq!(super::system_audio_source().channel(), AudioChannel::Them);
        assert_ne!(super::system_audio_source().backend_name(), "");
    }
}
