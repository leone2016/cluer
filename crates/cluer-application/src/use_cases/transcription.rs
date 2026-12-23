//! Une una fuente de audio con una sesión de transcripción.
//! El audio se reenvía desde un hilo propio, así que no depende de ningún runtime async.

use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame},
    ports::{SpeechToText, TranscriptStream},
};

/// Deja pasar el audio tal cual y llama a `on_level` (volumen 0–100) con cada bloque.
/// Sirve para mostrar el medidor y transcribir el mismo audio a la vez.
pub fn metered(
    frames: Receiver<AudioFrame>,
    on_level: impl Fn(u8) + Send + 'static,
) -> Result<Receiver<AudioFrame>, AdapterError> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("audio-meter".into())
        .spawn(move || {
            for frame in frames {
                on_level(frame.level_percent());
                if tx.send(frame).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| AdapterError::Backend(e.to_string()))?;
    Ok(rx)
}

/// Abre una sesión, reenvía todos los bloques de `frames` y devuelve los eventos.
/// Cuando la fuente de audio se cierra, la sesión se finaliza y los eventos terminan.
pub async fn start_transcription(
    stt: &Arc<dyn SpeechToText>,
    channel: AudioChannel,
    sample_rate: u32,
    frames: Receiver<AudioFrame>,
) -> Result<TranscriptStream, AdapterError> {
    let session = stt.open(channel, sample_rate).await?;
    let audio = session.audio;
    thread::Builder::new()
        .name(format!("stt-{channel:?}"))
        .spawn(move || {
            for frame in frames {
                if let Err(e) = audio.send(&frame) {
                    tracing::warn!(?channel, error = %e, "no se pudo enviar audio al STT");
                    break;
                }
            }
            audio.finish();
        })
        .map_err(|e| AdapterError::Backend(e.to_string()))?;
    Ok(session.events)
}

#[cfg(test)]
mod tests {
    use std::{sync::Mutex, time::Duration};

    use async_trait::async_trait;
    use cluer_domain::{
        model::{TranscriptEvent, Utterance},
        ports::{AudioSink, SttSession},
    };
    use futures::{StreamExt, channel::mpsc as fmpsc, executor::block_on};

    use super::*;

    /// Cuenta muestras recibidas y, al terminar, emite un único evento final.
    #[derive(Debug)]
    struct CountingSink {
        total: Mutex<usize>,
        fail: bool,
        tx: Mutex<Option<fmpsc::UnboundedSender<Result<TranscriptEvent, AdapterError>>>>,
    }

    impl AudioSink for CountingSink {
        fn send(&self, f: &AudioFrame) -> Result<(), AdapterError> {
            if self.fail {
                return Err(AdapterError::Backend("caído".into()));
            }
            *self.total.lock().unwrap() += f.samples.len();
            Ok(())
        }
        fn finish(&self) {
            let text = self.total.lock().unwrap().to_string();
            if let Some(tx) = self.tx.lock().unwrap().take() {
                let u =
                    Utterance { speaker: AudioChannel::Me, text, start: Duration::ZERO, end: Duration::ZERO };
                let _ = tx.unbounded_send(Ok(TranscriptEvent::Final(u)));
            }
        }
    }

    #[derive(Debug)]
    struct FakeStt {
        fail: bool,
    }

    #[async_trait]
    impl SpeechToText for FakeStt {
        fn provider_id(&self) -> &'static str {
            "fake"
        }
        async fn open(&self, _: AudioChannel, _: u32) -> Result<SttSession, AdapterError> {
            let (tx, rx) = fmpsc::unbounded();
            let sink = CountingSink { total: Mutex::new(0), fail: self.fail, tx: Mutex::new(Some(tx)) };
            Ok(SttSession { audio: Box::new(sink), events: Box::pin(rx) })
        }
    }

    fn frames(n: usize) -> Receiver<AudioFrame> {
        let (tx, rx) = mpsc::channel();
        for _ in 0..n {
            let f = AudioFrame {
                channel: AudioChannel::Me,
                sample_rate: 16_000,
                samples: vec![0; 100],
                offset: Duration::ZERO,
            };
            tx.send(f).unwrap();
        }
        rx
    }

    fn run(fail: bool) -> Vec<TranscriptEvent> {
        let stt: Arc<dyn SpeechToText> = Arc::new(FakeStt { fail });
        block_on(async {
            let events = start_transcription(&stt, AudioChannel::Me, 16_000, frames(3)).await.unwrap();
            events.map(Result::unwrap).collect().await
        })
    }

    #[test]
    fn forwards_all_audio_then_finishes() {
        let evs = run(false);
        assert!(matches!(&evs[..], [TranscriptEvent::Final(u)] if u.text == "300"));
    }

    #[test]
    fn metered_reports_levels_and_forwards_audio() {
        let levels = Arc::new(Mutex::new(vec![]));
        let l = levels.clone();
        let out = metered(frames(3), move |v| l.lock().unwrap().push(v)).unwrap();
        assert_eq!(out.iter().count(), 3);
        assert_eq!(*levels.lock().unwrap(), [0, 0, 0]);

        // Si nadie escucha la salida, el medidor termina sin bloquearse.
        let (tx, rx) = mpsc::channel();
        let out = metered(rx, |_| {}).unwrap();
        drop(out);
        tx.send(AudioFrame {
            channel: AudioChannel::Me,
            sample_rate: 1,
            samples: vec![],
            offset: Duration::ZERO,
        })
        .unwrap();
        drop(tx);
    }

    #[test]
    fn finishes_even_if_sending_fails() {
        let evs = run(true);
        assert!(matches!(&evs[..], [TranscriptEvent::Final(u)] if u.text == "0"));
    }
}
