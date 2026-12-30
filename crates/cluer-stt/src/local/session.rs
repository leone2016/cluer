//! Sesión de transcripción local: un hilo por canal corta el audio en frases ([`Segmenter`])
//! y las pasa al reconocedor (compartido entre canales; uno a la vez).
//! El reconocedor es un trait para poder probar todo esto sin el modelo.

use std::{
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame, TranscriptEvent, Utterance},
    ports::{AudioSink, SttSession},
};
use futures::{Stream, stream};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::segmenter::{Cut, Segmenter, SegmenterConfig};

/// Frecuencia que esperan los modelos locales.
pub(crate) const MODEL_RATE: u32 = 16_000;

/// Convierte audio de 16 kHz mono en texto. Bloquea: se llama desde el hilo de la sesión.
pub(crate) trait Recognizer: Send {
    fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError>;
}

/// Reconocedor compartido por las sesiones (Yo / Ellos): el modelo se carga una vez.
pub(crate) type SharedRecognizer = Arc<Mutex<Box<dyn Recognizer>>>;

type Event = Result<TranscriptEvent, AdapterError>;

enum Command {
    Audio { samples: Vec<i16>, offset: Duration },
    Finish,
}

#[derive(Debug)]
struct LocalSink {
    tx: Mutex<mpsc::Sender<Command>>,
}

impl AudioSink for LocalSink {
    fn send(&self, frame: &AudioFrame) -> Result<(), AdapterError> {
        let samples = resample(&frame.samples, frame.sample_rate.max(1), MODEL_RATE);
        self.tx
            .lock()
            .map_err(|_| AdapterError::Backend("transcripción local: estado roto".into()))?
            .send(Command::Audio { samples, offset: frame.offset })
            .map_err(|_| AdapterError::Backend("transcripción local: la sesión ya terminó".into()))
    }

    fn finish(&self) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(Command::Finish);
        }
    }
}

impl std::fmt::Debug for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Audio { .. } => "Audio",
            Self::Finish => "Finish",
        })
    }
}

/// Abre una sesión. El audio se convierte a 16 kHz si llega a otra frecuencia.
/// Abre una sesión. `partials`: cada cuánto re-transcribir la frase en curso (`None`: nunca).
pub(crate) fn open(
    recognizer: SharedRecognizer,
    channel: AudioChannel,
    partials: Option<Duration>,
) -> Result<SttSession, AdapterError> {
    let (tx, rx) = mpsc::channel();
    let (ev_tx, ev_rx) = unbounded_channel();
    std::thread::Builder::new()
        .name(format!("cluer-stt-local-{channel:?}"))
        .spawn(move || {
            let worker = Worker::new(recognizer, channel, ev_tx, partials);
            worker.run(rx);
        })
        .map_err(|e| AdapterError::Backend(format!("transcripción local: {e}")))?;
    Ok(SttSession { audio: Box::new(LocalSink { tx: Mutex::new(tx) }), events: Box::pin(events(ev_rx)) })
}

fn events(rx: UnboundedReceiver<Event>) -> impl Stream<Item = Event> + Send {
    stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) })
}

struct Worker {
    recognizer: SharedRecognizer,
    channel: AudioChannel,
    events: UnboundedSender<Event>,
    segmenter: Segmenter,
    /// Momento de la captura del primer audio: los tiempos del segmentador cuentan desde aquí.
    base: Option<Duration>,
    last_partial: String,
}

impl Worker {
    fn new(
        recognizer: SharedRecognizer,
        channel: AudioChannel,
        events: UnboundedSender<Event>,
        partials: Option<Duration>,
    ) -> Self {
        Self {
            recognizer,
            channel,
            events,
            segmenter: Segmenter::new(SegmenterConfig {
                partial_every: partials,
                ..SegmenterConfig::new(MODEL_RATE)
            }),
            base: None,
            last_partial: String::new(),
        }
    }

    /// Cierra primero la entrada (enviar audio falla) y después los eventos (el stream termina).
    fn run(mut self, rx: mpsc::Receiver<Command>) {
        self.work(&rx);
        drop(rx);
    }

    /// Hasta que llegue `Finish` o se cierre la entrada, o falle el reconocedor.
    fn work(&mut self, rx: &mpsc::Receiver<Command>) {
        while let Ok(first) = rx.recv() {
            // Si el reconocedor va atrasado, se junta todo lo que espera de una vez.
            let mut finish = false;
            let mut cuts = vec![];
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                match cmd {
                    Command::Audio { samples, offset } => {
                        self.base.get_or_insert(offset);
                        cuts.extend(self.segmenter.push(&samples));
                    }
                    Command::Finish => {
                        finish = true;
                        break;
                    }
                }
            }
            if finish {
                cuts.extend(self.segmenter.finish());
            }
            if self.handle(latest(cuts)).is_err() || finish {
                return;
            }
        }
        if let Some(cut) = self.segmenter.finish() {
            let _ = self.handle(vec![cut]);
        }
    }

    fn handle(&mut self, cuts: Vec<Cut>) -> Result<(), ()> {
        for cut in cuts {
            let event = match cut {
                Cut::Partial(samples) => {
                    let text = self.transcribe(&samples)?;
                    if text.is_empty() || text == self.last_partial {
                        continue;
                    }
                    self.last_partial.clone_from(&text);
                    TranscriptEvent::Partial { speaker: self.channel, text }
                }
                Cut::Final { samples, start, end } => {
                    self.last_partial.clear();
                    let text = self.transcribe(&samples)?;
                    if text.is_empty() {
                        continue;
                    }
                    let base = self.base.unwrap_or_default();
                    TranscriptEvent::Final(Utterance {
                        speaker: self.channel,
                        text,
                        start: base + start,
                        end: base + end,
                    })
                }
            };
            self.events.send(Ok(event)).map_err(|_| ())?;
        }
        Ok(())
    }

    fn transcribe(&mut self, samples: &[i16]) -> Result<String, ()> {
        let result = match self.recognizer.lock() {
            Ok(mut r) => r.transcribe(samples),
            Err(_) => Err(AdapterError::Backend("transcripción local: el modelo quedó en mal estado".into())),
        };
        match result {
            Ok(text) => Ok(text.trim().to_owned()),
            Err(e) => {
                let _ = self.events.send(Err(e));
                Err(())
            }
        }
    }
}

/// De los cortes pendientes solo vale la pena el último parcial, y solo si no hay un final después.
fn latest(cuts: Vec<Cut>) -> Vec<Cut> {
    let last_final = cuts.iter().rposition(|c| matches!(c, Cut::Final { .. }));
    let mut out: Vec<Cut> = vec![];
    let mut partial = None;
    for (i, cut) in cuts.into_iter().enumerate() {
        match cut {
            Cut::Final { .. } => out.push(cut),
            Cut::Partial(_) if last_final.is_none_or(|f| i > f) => partial = Some(cut),
            Cut::Partial(_) => {}
        }
    }
    out.extend(partial);
    out
}

/// Cambia la frecuencia de muestreo por interpolación lineal (la captura ya da 16 kHz; esto es por si acaso).
pub(crate) fn resample(samples: &[i16], from: u32, to: u32) -> Vec<i16> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let out_len = usize::try_from(samples.len() as u64 * u64::from(to) / u64::from(from)).unwrap_or(0);
    let step = f64::from(from) / f64::from(to);
    (0..out_len)
        .map(|i| {
            #[expect(clippy::cast_precision_loss, reason = "índices de un bloque de audio: caben en f64")]
            let pos = i as f64 * step;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "pos ≥ 0: se toma la muestra anterior"
            )]
            let idx = pos as usize;
            let a = f64::from(samples.get(idx).copied().unwrap_or(0));
            let b = f64::from(samples.get(idx + 1).or(samples.get(idx)).copied().unwrap_or(0));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "interpolar entre dos i16 da un valor dentro de i16"
            )]
            let v = (a + (b - a) * pos.fract()).round() as i16;
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use futures::StreamExt;

    use super::*;

    /// Devuelve «N muestras» y anota cuántas veces se llamó; falla si se le pide.
    struct Fake {
        calls: Arc<Mutex<Vec<usize>>>,
        fail: bool,
    }

    impl Recognizer for Fake {
        fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError> {
            self.calls.lock().unwrap().push(samples.len());
            if self.fail {
                return Err(AdapterError::Backend("modelo roto".into()));
            }
            Ok(format!(" {} muestras ", samples.len()))
        }
    }

    fn shared(fail: bool) -> (SharedRecognizer, Arc<Mutex<Vec<usize>>>) {
        let calls = Arc::new(Mutex::new(vec![]));
        (Arc::new(Mutex::new(Box::new(Fake { calls: calls.clone(), fail }) as Box<dyn Recognizer>)), calls)
    }

    fn frame(ms: u64, voice: bool, offset_ms: u64) -> AudioFrame {
        let n = usize::try_from(16 * ms).unwrap();
        let samples =
            (0..n).map(|i| if voice { if (i / 8) % 2 == 0 { 6_000 } else { -6_000 } } else { 0 }).collect();
        AudioFrame {
            channel: AudioChannel::Them,
            sample_rate: MODEL_RATE,
            samples,
            offset: Duration::from_millis(offset_ms),
        }
    }

    #[tokio::test]
    async fn speech_becomes_partials_and_a_final_with_capture_times() {
        let (rec, _) = shared(false);
        let session = open(rec, AudioChannel::Them, Some(Duration::from_secs(1))).unwrap();
        assert!(format!("{:?}", session.audio).contains("LocalSink"));
        // 2 s de voz en bloques de 100 ms (como la captura): llega un parcial.
        let mut at = 5_000;
        for _ in 0..20 {
            session.audio.send(&frame(100, true, at)).unwrap();
            at += 100;
        }
        let mut events = session.events;
        let first = events.next().await.unwrap().unwrap();
        assert!(
            matches!(&first, TranscriptEvent::Partial { speaker: AudioChannel::Them, text } if text == "16320 muestras")
        );
        // Pausa: la frase se cierra con los tiempos de la captura.
        for _ in 0..10 {
            session.audio.send(&frame(100, false, at)).unwrap();
            at += 100;
        }
        session.audio.finish();
        let rest: Vec<_> = events.map(Result::unwrap).collect().await;
        assert!(matches!(&rest[..], [TranscriptEvent::Final(u)]
            if u.speaker == AudioChannel::Them && u.text == "32160 muestras"
            && u.start == Duration::from_secs(5) && u.end == Duration::from_millis(7_010)));
    }

    #[tokio::test]
    async fn recognizer_errors_end_the_session_and_sending_after_fails() {
        let (rec, calls) = shared(true);
        let session = open(rec, AudioChannel::Me, Some(Duration::from_secs(1))).unwrap();
        session.audio.send(&frame(1_500, true, 0)).unwrap();
        let mut events = session.events;
        assert!(matches!(events.next().await, Some(Err(AdapterError::Backend(m))) if m == "modelo roto"));
        assert!(events.next().await.is_none());
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert!(session.audio.send(&frame(10, true, 0)).is_err());
        session.audio.finish(); // no pasa nada
    }

    #[tokio::test]
    async fn closing_the_input_flushes_the_open_phrase() {
        let (rec, calls) = shared(false);
        let session = open(rec, AudioChannel::Me, Some(Duration::from_secs(1))).unwrap();
        let mut f = frame(500, true, 0);
        f.sample_rate = 8_000; // 8000 muestras a 8 kHz = 1 s → 16 000 muestras a 16 kHz
        session.audio.send(&f).unwrap();
        drop(session.audio);
        let events: Vec<_> = session.events.map(Result::unwrap).collect().await;
        assert!(matches!(&events[..], [TranscriptEvent::Final(u)] if u.text == "16000 muestras"));
        assert_eq!(*calls.lock().unwrap(), [16_000]);
    }

    #[test]
    fn only_the_newest_partial_after_the_last_final_is_kept() {
        let p = |n: usize| Cut::Partial(vec![0; n]);
        let f = |n: usize| Cut::Final { samples: vec![0; n], start: Duration::ZERO, end: Duration::ZERO };
        let kept = latest(vec![p(1), p(2), f(3), p(4), p(5)]);
        assert_eq!(kept, [f(3), p(5)]);
        assert_eq!(latest(vec![p(1), f(2)]), [f(2)]);
        assert_eq!(latest(vec![]).len(), 0);
    }

    #[test]
    fn resampling_keeps_the_shape() {
        assert_eq!(resample(&[1, 2, 3], 16_000, 16_000), [1, 2, 3]);
        assert_eq!(resample(&[], 8_000, 16_000).len(), 0);
        assert_eq!(resample(&[0, 100], 8_000, 16_000), [0, 50, 100, 100]);
        assert_eq!(resample(&[0, 10, 20, 30], 32_000, 16_000), [0, 20]);
    }
}
