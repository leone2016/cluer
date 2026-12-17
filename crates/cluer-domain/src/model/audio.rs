use std::time::Duration;

/// Origen lógico del audio. Separar canales evita tener que diarizar:
/// `Me` = micrófono del usuario, `Them` = audio del sistema (interlocutor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioChannel {
    Me,
    Them,
}

/// Bloque de audio PCM mono, firmado de 16 bits.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFrame {
    pub channel: AudioChannel,
    pub sample_rate: u32,
    pub samples: Vec<i16>,
    /// Desplazamiento desde el inicio de la captura.
    pub offset: Duration,
}

impl AudioFrame {
    pub fn duration(&self) -> Duration {
        if self.sample_rate == 0 {
            return Duration::ZERO;
        }
        let samples = u64::try_from(self.samples.len()).unwrap_or(u64::MAX);
        Duration::from_micros(samples.saturating_mul(1_000_000) / u64::from(self.sample_rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_from_samples() {
        let f = AudioFrame {
            channel: AudioChannel::Me,
            sample_rate: 16_000,
            samples: vec![0; 8_000],
            offset: Duration::ZERO,
        };
        assert_eq!(f.duration(), Duration::from_millis(500));
        assert_eq!(AudioFrame { sample_rate: 0, ..f }.duration(), Duration::ZERO);
    }
}
