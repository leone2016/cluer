//! Lee un WAV y lo convierte a PCM s16 mono a la frecuencia pedida, en bloques de 100 ms.

use std::path::Path;

/// Mezcla a mono y remuestrea linealmente (suficiente para pruebas de voz). Solo aritmética entera.
pub(crate) fn to_mono(samples: &[i16], channels: u16, from_rate: u32, to_rate: u32) -> Vec<i16> {
    let ch = usize::from(channels.max(1));
    let mono: Vec<i64> = samples
        .chunks(ch)
        .map(|c| c.iter().map(|&s| i64::from(s)).sum::<i64>() / i64::try_from(c.len()).unwrap_or(1))
        .collect();
    let clamp = |v: i64| i16::try_from(v.clamp(i64::from(i16::MIN), i64::from(i16::MAX))).unwrap_or_default();
    if from_rate == to_rate || mono.is_empty() || to_rate == 0 {
        return mono.into_iter().map(clamp).collect();
    }
    let (from, to) = (u64::from(from_rate), u64::from(to_rate));
    let out_len = u64::try_from(mono.len()).unwrap_or(0) * to / from;
    (0..out_len)
        .map(|i| {
            let pos = i * from;
            let idx = usize::try_from(pos / to).unwrap_or(usize::MAX);
            let rem = i64::try_from(pos % to).unwrap_or(0);
            let a = mono.get(idx).copied().unwrap_or(0);
            let b = mono.get(idx.saturating_add(1)).copied().unwrap_or(a);
            clamp(a + (b - a) * rem / i64::from(to_rate))
        })
        .collect()
}

pub(crate) fn read(path: &Path, to_rate: u32) -> Result<Vec<i16>, String> {
    let mut reader =
        hound::WavReader::open(path).map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))?;
    let spec = reader.spec();
    if spec.bits_per_sample != 16 || spec.sample_format != hound::SampleFormat::Int {
        return Err("el WAV debe ser PCM de 16 bits".into());
    }
    let samples: Result<Vec<i16>, _> = reader.samples::<i16>().collect();
    let samples = samples.map_err(|e| format!("WAV dañado: {e}"))?;
    Ok(to_mono(&samples, spec.channels, spec.sample_rate, to_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_and_resamples() {
        assert_eq!(to_mono(&[10, 20, 30, 50], 2, 16_000, 16_000), vec![15, 40]);
        let up: Vec<i16> = (0..48).map(|i| i * 10).collect();
        let down = to_mono(&up, 1, 48_000, 16_000);
        assert_eq!(down.len(), 16);
        assert_eq!(down[1], 30);
        assert_eq!(to_mono(&[], 1, 44_100, 16_000), [] as [i16; 0]);
    }

    #[test]
    fn reads_wav_and_rejects_bad_formats() {
        let dir = std::env::temp_dir().join(format!("cluer-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("ok.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(&good, spec).unwrap();
        for s in [1i16, 2, 3] {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        assert_eq!(read(&good, 16_000).unwrap(), vec![1, 2, 3]);

        let float = dir.join("f.wav");
        let spec = hound::WavSpec { bits_per_sample: 32, sample_format: hound::SampleFormat::Float, ..spec };
        let mut w = hound::WavWriter::create(&float, spec).unwrap();
        w.write_sample(0.5f32).unwrap();
        w.finalize().unwrap();
        assert!(read(&float, 16_000).unwrap_err().contains("16 bits"));
        assert!(read(&dir.join("no.wav"), 16_000).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
