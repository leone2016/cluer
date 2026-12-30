//! Espectrograma log-mel de Whisper, igual que `WhisperFeatureExtractor` (transformers) y
//! `whisper.audio.log_mel_spectrogram`: ventana de 30 s, FFT de 400 con Hann periódica, salto
//! de 160, banco de filtros mel de librosa (escala y normalización Slaney), `log10` con suelo
//! a 8 décadas del máximo y escala `(x + 4) / 4`.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

const N_FFT: usize = 400;
const HOP: usize = 160;
const BINS: usize = N_FFT / 2 + 1;
const RATE: f64 = 16_000.0;
/// Whisper siempre mira 30 s (a 16 kHz); lo que falta se rellena con silencio.
pub(crate) const CHUNK: usize = 480_000;
/// Columnas del espectrograma de 30 s.
pub(crate) const FRAMES: usize = CHUNK / HOP;

/// Hz → mel en la escala de Slaney (lineal hasta 1 kHz, logarítmica después).
fn hz_to_mel(hz: f64) -> f64 {
    if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4_f64.ln() }
}

fn mel_to_hz(mel: f64) -> f64 {
    if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4_f64.ln() / 27.0).exp() }
}

/// Filtros triangulares de `librosa.filters.mel(sr=16000, n_fft=400, n_mels)`: `n_mels` filas
/// de [`BINS`] pesos, una tras otra.
pub(crate) fn filterbank(n_mels: usize) -> Vec<f32> {
    let top = hz_to_mel(RATE / 2.0);
    #[expect(clippy::cast_precision_loss, reason = "índices pequeños")]
    let edges: Vec<f64> = (0..n_mels + 2).map(|i| mel_to_hz(top * i as f64 / (n_mels + 1) as f64)).collect();
    let mut out = Vec::with_capacity(n_mels * BINS);
    for w in edges.windows(3) {
        let &[lo, mid, hi] = w else { continue };
        let norm = 2.0 / (hi - lo);
        for bin in 0..BINS {
            #[expect(clippy::cast_precision_loss, reason = "índices pequeños")]
            let f = bin as f64 * RATE / N_FFT as f64;
            let weight = ((f - lo) / (mid - lo)).min((hi - f) / (hi - mid)).max(0.0) * norm;
            #[expect(clippy::cast_possible_truncation, reason = "pesos entre 0 y 1")]
            out.push(weight as f32);
        }
    }
    out
}

/// Calcula espectrogramas log-mel de Whisper (80 mel en Small, 128 en Turbo).
pub(crate) struct LogMel {
    n_mels: usize,
    filters: Vec<f32>,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f32>>,
}

impl LogMel {
    pub(crate) fn new(n_mels: usize) -> Self {
        #[expect(clippy::cast_precision_loss, reason = "índices pequeños")]
        let window = (0..N_FFT)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N_FFT as f32).cos())
            .collect();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(N_FFT);
        Self { n_mels, filters: filterbank(n_mels), window, fft }
    }

    pub(crate) fn n_mels(&self) -> usize {
        self.n_mels
    }

    /// `n_mels` × [`FRAMES`] valores (fila a fila) para los primeros 30 s de `audio` (16 kHz).
    pub(crate) fn compute(&self, audio: &[f32]) -> Vec<f32> {
        let mut padded: Vec<f32> = audio.iter().copied().take(CHUNK).collect();
        padded.resize(CHUNK, 0.0);
        let signal = reflect_pad(&padded, N_FFT / 2);
        let mut frame = self.fft.make_input_vec();
        let mut spectrum = self.fft.make_output_vec();
        let mut mel = vec![0.0f32; self.n_mels * FRAMES];
        let mut power = [0.0f32; BINS];
        for (t, start) in (0..FRAMES).map(|t| (t, t * HOP)) {
            for ((slot, &x), &w) in frame.iter_mut().zip(signal.iter().skip(start)).zip(&self.window) {
                *slot = x * w;
            }
            // Los tamaños salen del propio plan: no puede fallar.
            if self.fft.process(&mut frame, &mut spectrum).is_err() {
                continue;
            }
            for (p, c) in power.iter_mut().zip(&spectrum) {
                *p = c.norm_sqr();
            }
            for (m, filter) in self.filters.chunks_exact(BINS).enumerate() {
                let energy: f32 = filter.iter().zip(&power).map(|(f, p)| f * p).sum();
                if let Some(slot) = mel.get_mut(m * FRAMES + t) {
                    *slot = energy.max(1e-10).log10();
                }
            }
        }
        let max = mel.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        for v in &mut mel {
            *v = (v.max(max - 8.0) + 4.0) / 4.0;
        }
        mel
    }
}

/// Relleno por reflexión de `pad` muestras a cada lado (`numpy.pad(mode="reflect")`).
fn reflect_pad(x: &[f32], pad: usize) -> Vec<f32> {
    let head = x.iter().skip(1).take(pad).rev();
    let tail = x.iter().rev().skip(1).take(pad);
    head.chain(x).chain(tail).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mel_scale_round_trips_and_bends_at_1_khz() {
        for hz in [0.0, 440.0, 1000.0, 3000.0, 8000.0] {
            assert!((mel_to_hz(hz_to_mel(hz)) - hz).abs() < 1e-6);
        }
        assert!((hz_to_mel(1000.0) - 15.0).abs() < 1e-9);
    }

    #[test]
    fn filters_are_normalized_triangles_in_order() {
        for n in [80, 128] {
            let bank = filterbank(n);
            assert_eq!(bank.len(), n * BINS);
            let peaks: Vec<usize> = bank
                .chunks_exact(BINS)
                .map(|row| {
                    assert!(row.iter().all(|&w| w >= 0.0));
                    row.iter().enumerate().fold(0, |best, (i, &w)| if w > row[best] { i } else { best })
                })
                .collect();
            assert!(peaks.windows(2).all(|p| p[0] <= p[1]), "picos en orden");
            // Normalización de Slaney: el área (en Hz) de cada triángulo ancho es ~1.
            let last = &bank[(n - 1) * BINS..];
            let area: f32 = last.iter().sum::<f32>() * 40.0;
            assert!((area - 1.0).abs() < 0.05, "{area}");
        }
        // Valor de referencia: el algoritmo de librosa (`mel(sr=16000, n_fft=400, n_mels=80)[1][2]`).
        assert!((filterbank(80)[BINS + 2] - 0.022_871_77).abs() < 1e-6);
    }

    #[test]
    fn silence_and_a_tone() {
        let mel = LogMel::new(80);
        assert_eq!(mel.n_mels(), 80);
        let quiet = mel.compute(&[]);
        assert_eq!(quiet.len(), 80 * FRAMES);
        assert!(quiet.iter().all(|&v| (v + 1.5).abs() < 1e-6), "log10(1e-10) = -10 → -1.5");

        // 1 s de 1 kHz: la banda más fuerte es la de 1 kHz, y después del tono vuelve el suelo.
        #[expect(clippy::cast_precision_loss, reason = "índices pequeños")]
        let tone: Vec<f32> =
            (0..16_000).map(|i| (i as f32 * 2.0 * std::f32::consts::PI / 16.0).sin() * 0.5).collect();
        let out = mel.compute(&tone);
        let column = |t: usize| (0..80).map(|m| out[m * FRAMES + t]).collect::<Vec<_>>();
        let mid = column(50);
        let loudest = mid.iter().enumerate().fold(0, |b, (i, &v)| if v > mid[b] { i } else { b });
        let bank = filterbank(80);
        let row = &bank[loudest * BINS..(loudest + 1) * BINS];
        assert!(row[25] > 0.0, "la banda {loudest} cubre 1 kHz (bin 25)");
        assert!((out.iter().copied().fold(f32::MIN, f32::max) - out[loudest * FRAMES + 50]).abs() < 0.2);
        assert!(column(2000).iter().all(|&v| v < mid[loudest] - 1.0));
    }

    #[test]
    fn reflection_padding() {
        assert_eq!(reflect_pad(&[1.0, 2.0, 3.0, 4.0], 2), [3.0, 2.0, 1.0, 2.0, 3.0, 4.0, 3.0, 2.0]);
    }
}
