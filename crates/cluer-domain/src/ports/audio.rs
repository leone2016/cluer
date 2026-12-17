use std::sync::mpsc::Receiver;

use crate::{error::AdapterResult, model::AudioChannel, model::AudioFrame};

/// Flujo de audio activo. Al hacer `drop` (o `stop`) la captura se detiene.
pub struct AudioStream {
    frames: Option<Receiver<AudioFrame>>,
    stopper: Option<Box<dyn FnOnce() + Send>>,
}

impl AudioStream {
    pub fn new(frames: Receiver<AudioFrame>, stopper: impl FnOnce() + Send + 'static) -> Self {
        Self { frames: Some(frames), stopper: Some(Box::new(stopper)) }
    }

    /// Extrae el receptor de bloques (sólo una vez). El `AudioStream` conserva la
    /// capacidad de detener la captura; al detenerla, el receptor deja de recibir.
    pub fn take_frames(&mut self) -> Option<Receiver<AudioFrame>> {
        self.frames.take()
    }

    pub fn stop(mut self) {
        if let Some(s) = self.stopper.take() {
            s();
        }
    }
}

impl std::fmt::Debug for AudioStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioStream")
            .field("frames_taken", &self.frames.is_none())
            .field("stopped", &self.stopper.is_none())
            .finish()
    }
}

impl Drop for AudioStream {
    fn drop(&mut self) {
        if let Some(s) = self.stopper.take() {
            s();
        }
    }
}

/// Fuente de audio (micrófono o audio del sistema).
/// Implementaciones: `cluer-audio::{macos, windows, linux}`.
pub trait AudioSource: std::fmt::Debug + Send + Sync {
    fn channel(&self) -> AudioChannel;
    /// Nombre legible del backend (para logs y diagnóstico).
    fn backend_name(&self) -> &'static str;
    /// Arranca la captura. `target_rate` = frecuencia deseada (16 kHz para STT).
    fn start(&self, target_rate: u32) -> AdapterResult<AudioStream>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    };

    fn stream(counter: &Arc<AtomicUsize>) -> AudioStream {
        let (_tx, rx) = mpsc::channel();
        let c = counter.clone();
        AudioStream::new(rx, move || {
            c.fetch_add(1, Ordering::SeqCst);
        })
    }

    #[test]
    fn stopper_runs_once_on_stop() {
        let n = Arc::new(AtomicUsize::new(0));
        let s = stream(&n);
        assert!(format!("{s:?}").contains("frames_taken: false"));
        s.stop();
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn stopper_runs_on_drop_and_frames_taken_once() {
        let n = Arc::new(AtomicUsize::new(0));
        {
            let mut s = stream(&n);
            assert!(s.take_frames().is_some());
            assert!(s.take_frames().is_none());
        }
        assert_eq!(n.load(Ordering::SeqCst), 1);
    }
}
