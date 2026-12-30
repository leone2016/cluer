//! Corta el audio en frases para un modelo que no transcribe en streaming (Parakeet).
//!
//! - Detecta voz por energía (RMS de ventanas de 30 ms) con un umbral que sigue al ruido de fondo.
//! - Guarda un poco de audio previo para no comerse el inicio de la palabra.
//! - Mientras se habla, pide un **parcial** (re-transcribir lo dicho hasta ahora) cada `partial_every`.
//! - Tras `silence_end` de silencio (o al llegar a `max_utterance`) entrega la frase **final**.
//!
//! Sin E/S ni modelos: todo se prueba aquí.

use std::{collections::VecDeque, time::Duration};

/// Ajustes del corte. Los valores por defecto siguen a Freefall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SegmenterConfig {
    pub sample_rate: u32,
    /// Audio que se conserva antes de detectar voz.
    pub pre_roll: Duration,
    /// Silencio que cierra una frase.
    pub silence_end: Duration,
    /// Cada cuánto audio nuevo se pide un parcial; `None`: solo frases terminadas.
    pub partial_every: Option<Duration>,
    /// Más largo que esto se corta aunque no haya pausa.
    pub max_utterance: Duration,
    /// Frases con menos voz que esto se descartan (golpes, clics).
    pub min_speech: Duration,
    /// Umbral mínimo de voz (RMS en escala 0..1). Sube si el ruido de fondo es alto.
    pub min_level: f32,
}

impl SegmenterConfig {
    pub(crate) fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate,
            pre_roll: Duration::from_millis(300),
            silence_end: Duration::from_millis(700),
            partial_every: Some(Duration::from_secs(1)),
            max_utterance: Duration::from_secs(25),
            min_speech: Duration::from_millis(250),
            min_level: 0.008,
        }
    }

    fn samples(&self, d: Duration) -> usize {
        usize::try_from(u128::from(self.sample_rate) * d.as_millis() / 1000).unwrap_or(usize::MAX)
    }
}

/// Qué hacer con el audio acumulado.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Cut {
    /// Re-transcribir lo dicho hasta ahora (la frase sigue abierta).
    Partial(Vec<i16>),
    /// Frase terminada: `start`/`end` son los tiempos desde el inicio de la captura.
    Final { samples: Vec<i16>, start: Duration, end: Duration },
}

/// Ventana del detector de voz.
const WINDOW: Duration = Duration::from_millis(30);
/// La voz tiene que superar el ruido de fondo por este factor.
const OVER_NOISE: f32 = 3.0;

#[derive(Debug)]
pub(crate) struct Segmenter {
    cfg: SegmenterConfig,
    window: usize,
    /// Muestras aún sin clasificar (menos de una ventana).
    pending: Vec<i16>,
    /// Audio previo a la voz (como mucho `pre_roll`).
    before: VecDeque<i16>,
    /// Frase abierta.
    utterance: Vec<i16>,
    /// Inicio de la frase abierta, desde el comienzo de la captura.
    start: Duration,
    /// Muestras vistas en total (para los tiempos).
    seen: u64,
    speech: usize,
    silence: usize,
    since_partial: usize,
    noise: f32,
}

fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    #[expect(clippy::cast_precision_loss, reason = "longitud de una ventana de audio: cabe de sobra en f64")]
    let mean = sum / samples.len() as f64;
    #[expect(clippy::cast_possible_truncation, reason = "un RMS normalizado está entre 0 y 1")]
    let level = (mean.sqrt() / 32_768.0) as f32;
    level
}

impl Segmenter {
    pub(crate) fn new(cfg: SegmenterConfig) -> Self {
        Self {
            window: cfg.samples(WINDOW).max(1),
            cfg,
            pending: vec![],
            before: VecDeque::new(),
            utterance: vec![],
            start: Duration::ZERO,
            seen: 0,
            speech: 0,
            silence: 0,
            since_partial: 0,
            noise: cfg.min_level / OVER_NOISE,
        }
    }

    fn time(&self, samples: u64) -> Duration {
        Duration::from_millis(samples.saturating_mul(1000) / u64::from(self.cfg.sample_rate.max(1)))
    }

    fn open(&self) -> bool {
        !self.utterance.is_empty()
    }

    /// Añade audio y devuelve los cortes que tocan (en orden).
    pub(crate) fn push(&mut self, samples: &[i16]) -> Vec<Cut> {
        self.pending.extend_from_slice(samples);
        let mut cuts = vec![];
        while self.pending.len() >= self.window {
            let win: Vec<i16> = self.pending.drain(..self.window).collect();
            if let Some(cut) = self.step(&win) {
                cuts.push(cut);
            }
        }
        cuts
    }

    fn step(&mut self, win: &[i16]) -> Option<Cut> {
        let level = rms(win);
        let voiced = level > self.cfg.min_level.max(self.noise * OVER_NOISE);
        // Ruido de fondo: baja rápido en el silencio y sube despacio (~15 s; ~100 s con una frase
        // abierta). Así un zumbido constante acaba sin contar como voz, y quien habla mucho rato
        // seguido no queda cortado a mitad de frase.
        let rise = if self.open() { 0.000_3 } else { 0.002 };
        self.noise += (level - self.noise) * if level < self.noise { 0.2 } else { rise };
        let at = self.seen;
        self.seen += win.len() as u64;
        if !self.open() {
            if voiced {
                self.start = self.time(at.saturating_sub(self.before.len() as u64));
                self.utterance.extend(self.before.drain(..));
                self.utterance.extend_from_slice(win);
                (self.speech, self.silence, self.since_partial) = (win.len(), 0, win.len());
            } else {
                self.before.extend(win);
                let keep = self.cfg.samples(self.cfg.pre_roll);
                let extra = self.before.len().saturating_sub(keep);
                self.before.drain(..extra);
            }
            return None;
        }
        self.utterance.extend_from_slice(win);
        self.since_partial += win.len();
        if voiced {
            self.speech += win.len();
            self.silence = 0;
        } else {
            self.silence += win.len();
        }
        if self.silence >= self.cfg.samples(self.cfg.silence_end)
            || self.utterance.len() >= self.cfg.samples(self.cfg.max_utterance)
        {
            return self.close();
        }
        if voiced && self.cfg.partial_every.is_some_and(|every| self.since_partial >= self.cfg.samples(every))
        {
            self.since_partial = 0;
            return Some(Cut::Partial(self.utterance.clone()));
        }
        None
    }

    /// Cierra la frase abierta. `None` si no había o tenía muy poca voz.
    fn close(&mut self) -> Option<Cut> {
        let samples = std::mem::take(&mut self.utterance);
        // El silencio del final no se transcribe.
        let trailing = self.silence.min(samples.len());
        let speech = self.speech;
        (self.speech, self.silence, self.since_partial) = (0, 0, 0);
        if speech < self.cfg.samples(self.cfg.min_speech) {
            return None;
        }
        let end = self.time(self.seen.saturating_sub(trailing as u64));
        let keep = samples.len() - trailing;
        let mut samples = samples;
        samples.truncate(keep);
        Some(Cut::Final { samples, start: self.start, end })
    }

    /// No llegará más audio: entrega lo que quede abierto.
    pub(crate) fn finish(&mut self) -> Option<Cut> {
        if self.pending.is_empty() {
            return self.open().then(|| self.close()).flatten();
        }
        let rest = std::mem::take(&mut self.pending);
        let cut = self.step(&rest);
        match cut {
            Some(Cut::Final { .. }) => cut,
            _ => self.open().then(|| self.close()).flatten(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    /// `ms` de tono (voz) o de silencio con un poco de ruido.
    fn audio(ms: u64, voice: bool) -> Vec<i16> {
        let n = usize::try_from(u64::from(RATE) * ms / 1000).unwrap();
        (0..n)
            .map(|i| {
                if voice {
                    if (i / 8) % 2 == 0 { 6_000 } else { -6_000 }
                } else if i % 2 == 0 {
                    30
                } else {
                    -30
                }
            })
            .collect()
    }

    fn seg() -> Segmenter {
        Segmenter::new(SegmenterConfig::new(RATE))
    }

    fn finals(cuts: &[Cut]) -> Vec<(usize, Duration, Duration)> {
        cuts.iter()
            .filter_map(|c| match c {
                Cut::Final { samples, start, end } => Some((samples.len(), *start, *end)),
                Cut::Partial(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_phrase_ends_after_a_pause_with_pre_roll_and_times() {
        let mut s = seg();
        let mut cuts = s.push(&audio(1_000, false));
        assert!(cuts.is_empty());
        cuts.extend(s.push(&audio(600, true)));
        assert!(cuts.is_empty(), "aún no hay pausa ni 1 s de voz");
        cuts.extend(s.push(&audio(900, false)));
        let f = finals(&cuts);
        assert_eq!(f.len(), 1);
        let (len, start, end) = f[0];
        // 300 ms previos + 600 ms de voz (en ventanas de 30 ms) y sin el silencio final.
        assert_eq!(start, Duration::from_millis(690));
        assert_eq!(end, Duration::from_millis(1_620));
        assert_eq!(len, 14_880);
        assert!(s.push(&audio(500, false)).is_empty(), "el silencio solo no abre frases");
    }

    #[test]
    fn partials_arrive_every_second_while_speaking() {
        let mut s = seg();
        let cuts = s.push(&audio(3_100, true));
        let partials: Vec<usize> =
            cuts.iter().filter_map(|c| if let Cut::Partial(p) = c { Some(p.len()) } else { None }).collect();
        assert_eq!(partials.len(), 3);
        assert!(partials.windows(2).all(|w| w[0] < w[1]), "cada parcial lleva todo lo dicho");
        assert!(finals(&cuts).is_empty());
        let last = s.finish();
        assert!(matches!(last, Some(Cut::Final { .. })), "al terminar se entrega lo abierto");
        assert!(s.finish().is_none());

        // Sin parciales (Whisper Turbo): solo la frase terminada.
        let mut s = Segmenter::new(SegmenterConfig { partial_every: None, ..SegmenterConfig::new(RATE) });
        let mut cuts = s.push(&audio(3_100, true));
        cuts.extend(s.push(&audio(900, false)));
        assert_eq!(cuts.len(), 1);
        assert_eq!(finals(&cuts).len(), 1);
    }

    #[test]
    fn long_speech_is_cut_and_short_noises_are_dropped() {
        let mut s = seg();
        let f = finals(&s.push(&audio(26_000, true)));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].0, 400_320, "25 s (en ventanas de 30 ms)");

        let mut s = seg();
        let mut cuts = s.push(&audio(120, true));
        cuts.extend(s.push(&audio(900, false)));
        assert!(finals(&cuts).is_empty(), "un clic de 120 ms no es una frase");
    }

    #[test]
    fn finish_flushes_pending_audio_and_respects_loud_backgrounds() {
        let mut s = seg();
        s.push(&audio(500, true));
        s.push(&audio(5, true)); // con el resto, menos de una ventana: queda pendiente
        assert!(matches!(s.finish(), Some(Cut::Final { samples, .. }) if samples.len() == 8_080));
        let mut empty = seg();
        assert!(empty.finish().is_none());
        empty.push(&audio(10, false));
        assert!(empty.finish().is_none());

        // Con ruido de fondo alto y constante, el umbral sube y el ruido no se toma por voz.
        let mut cfg = SegmenterConfig::new(RATE);
        cfg.min_level = 0.000_1;
        let mut noisy = Segmenter::new(cfg);
        let hum =
            |secs: u32| -> Vec<i16> { (0..RATE * secs).map(|i| if i % 2 == 0 { 20 } else { -20 }).collect() };
        let cuts = noisy.push(&hum(60));
        assert!(finals(&cuts).len() <= 2, "como mucho al principio, hasta que se adapta");
        assert!(noisy.push(&hum(3)).is_empty(), "ya es ruido de fondo");
        assert!(rms(&[]).abs() < f32::EPSILON);
    }
}
