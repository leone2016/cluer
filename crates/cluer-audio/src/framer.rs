//! Convierte audio nativo (f32 o i16 intercalado, N canales, cualquier frecuencia) en
//! bloques `AudioFrame` de 100 ms, mono, a la frecuencia pedida. Sin E/S: todo se prueba aquí.
//! Lo usan las capturas nativas (`cpal`) de cada plataforma.

use std::time::Duration;

use cluer_domain::model::{AudioChannel, AudioFrame};

#[derive(Debug)]
pub(crate) struct Framer {
    channel: AudioChannel,
    in_channels: usize,
    in_rate: u64,
    out_rate: u64,
    /// Muestras mono de entrada aún necesarias para interpolar; `pending[0]` es la muestra `base`.
    pending: Vec<f32>,
    base: u64,
    /// Muestras de salida ya producidas (en total).
    produced: u64,
    out: Vec<i16>,
    chunk: usize,
}

impl Framer {
    pub(crate) fn new(channel: AudioChannel, in_channels: u16, in_rate: u32, out_rate: u32) -> Self {
        let chunk = usize::try_from(out_rate / 10).unwrap_or(1600).max(1);
        Self {
            channel,
            in_channels: usize::from(in_channels.max(1)),
            in_rate: u64::from(in_rate.max(1)),
            out_rate: u64::from(out_rate.max(1)),
            pending: Vec::new(),
            base: 0,
            produced: 0,
            out: Vec::with_capacity(chunk),
            chunk,
        }
    }

    pub(crate) fn push_i16(&mut self, interleaved: &[i16]) -> Vec<AudioFrame> {
        let as_f32: Vec<f32> = interleaved.iter().map(|&s| f32::from(s) / 32_768.0).collect();
        self.push_f32(&as_f32)
    }

    pub(crate) fn push_f32(&mut self, interleaved: &[f32]) -> Vec<AudioFrame> {
        let ch = self.in_channels;
        #[allow(clippy::cast_precision_loss)] // ch ≤ 65535: exacto en f32
        let scale = 1.0 / ch as f32;
        self.pending.extend(interleaved.chunks(ch).map(|c| c.iter().sum::<f32>() * scale));
        self.resample();
        self.drain_chunks()
    }

    /// Interpolación lineal con aritmética entera para las posiciones (sin deriva en sesiones largas).
    fn resample(&mut self) {
        let available = self.base + u64::try_from(self.pending.len()).unwrap_or(0);
        loop {
            let pos = self.produced * self.in_rate;
            let idx = pos / self.out_rate;
            if idx + 1 >= available {
                break;
            }
            #[allow(clippy::cast_precision_loss)]
            // resto < out_rate (≤ 4e9): precisión de sobra para una fracción
            let frac = (pos % self.out_rate) as f32 / self.out_rate as f32;
            let local = usize::try_from(idx - self.base).unwrap_or(usize::MAX);
            let a = self.pending.get(local).copied().unwrap_or(0.0);
            let b = self.pending.get(local + 1).copied().unwrap_or(a);
            self.out.push(to_i16(a + (b - a) * frac));
            self.produced += 1;
        }
        let keep_from = (self.produced * self.in_rate / self.out_rate).min(available);
        let drop = usize::try_from(keep_from - self.base).unwrap_or(0).min(self.pending.len());
        self.pending.drain(..drop);
        self.base = keep_from;
    }

    fn drain_chunks(&mut self) -> Vec<AudioFrame> {
        let mut frames = vec![];
        while self.out.len() >= self.chunk {
            let rest = self.out.split_off(self.chunk);
            let samples = std::mem::replace(&mut self.out, rest);
            let start = self.produced - u64::try_from(self.out.len() + samples.len()).unwrap_or(0);
            frames.push(AudioFrame {
                channel: self.channel,
                sample_rate: u32::try_from(self.out_rate).unwrap_or(16_000),
                samples,
                offset: Duration::from_micros(start * 1_000_000 / self.out_rate),
            });
        }
        frames
    }
}

fn to_i16(x: f32) -> i16 {
    // Valor ya acotado a [-32767, 32767]: la conversión no trunca nada que importe.
    #[allow(clippy::cast_possible_truncation)]
    let v = (x.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_rate_mono_is_chunked_in_100ms() {
        let mut f = Framer::new(AudioChannel::Me, 1, 16_000, 16_000);
        assert_eq!(f.push_f32(&[0.5; 1000]), [] as [cluer_domain::model::AudioFrame; 0]);
        let frames = f.push_f32(&[0.5; 2500]);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].samples.len(), 1600);
        assert_eq!(frames[0].samples[0], 16_384);
        assert_eq!(frames[0].offset, Duration::ZERO);
        assert_eq!(frames[1].offset, Duration::from_millis(100));
        assert_eq!(frames[1].channel, AudioChannel::Me);
    }

    #[test]
    fn downmixes_stereo_and_downsamples_48k() {
        let mut f = Framer::new(AudioChannel::Them, 2, 48_000, 16_000);
        // 1 s de estéreo: canal izq. 1.0, der. 0.0 → mono 0.5
        let stereo: Vec<f32> = (0..96_000).map(|i| if i % 2 == 0 { 1.0 } else { 0.0 }).collect();
        let frames = f.push_f32(&stereo);
        let total: usize = frames.iter().map(|fr| fr.samples.len()).sum();
        assert!((15_900..=16_000).contains(&total), "{total}");
        assert!(frames.iter().all(|fr| fr.sample_rate == 16_000));
        assert!(frames[0].samples.iter().all(|&s| s == 16_384));
    }

    #[test]
    fn upsampling_interpolates_and_keeps_continuity_across_pushes() {
        let mut f = Framer::new(AudioChannel::Me, 1, 8_000, 16_000);
        let ramp: Vec<i16> = (0..4000).map(|i| i16::try_from(i).unwrap()).collect();
        let mut out = vec![];
        for part in ramp.chunks(333) {
            out.extend(f.push_i16(part).into_iter().flat_map(|fr| fr.samples));
        }
        assert_eq!(out.len(), 6400);
        // Valores intermedios interpolados y monótonos aunque los bloques de entrada sean irregulares.
        assert!(out.windows(2).all(|w| w[1] >= w[0]));
        assert!(f.pending.len() <= 2, "no acumula memoria");
    }

    #[test]
    fn clamps_out_of_range_and_handles_degenerate_config() {
        assert_eq!(to_i16(3.0), 32_767);
        assert_eq!(to_i16(-3.0), -32_767);
        let mut f = Framer::new(AudioChannel::Me, 0, 0, 0);
        assert_eq!(f.push_f32(&[]), [] as [cluer_domain::model::AudioFrame; 0]);
    }
}
