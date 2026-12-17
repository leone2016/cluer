//! Fuente genérica: lanza un proceso externo que escribe PCM s16le mono por stdout.
//! Sirve para `audiotee`, `sox`, `parec`, `pw-record`… y es fácil de probar aislada.

use std::{
    io::Read,
    process::{Child, ChildStdout, Command, Stdio},
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame},
    ports::{AudioSource, AudioStream},
};

/// 100 ms por bloque.
const CHUNK_MS: u32 = 100;

/// Bytes de un bloque de `CHUNK_MS` a `rate` Hz, s16 mono.
pub(crate) fn chunk_bytes(rate: u32) -> usize {
    usize::try_from(rate * CHUNK_MS / 1000).unwrap_or(0) * 2
}

/// Decodifica PCM s16 little-endian. Un byte suelto al final se ignora.
pub(crate) fn decode_s16le(buf: &[u8]) -> Vec<i16> {
    buf.chunks_exact(2).filter_map(|b| b.try_into().ok().map(i16::from_le_bytes)).collect()
}

/// Desplazamiento temporal tras `samples` muestras.
pub(crate) fn offset(samples: u64, rate: u32) -> Duration {
    if rate == 0 {
        return Duration::ZERO;
    }
    Duration::from_micros(samples.saturating_mul(1_000_000) / u64::from(rate))
}

#[derive(Debug)]
pub struct PcmProcessSource {
    pub channel: AudioChannel,
    pub name: &'static str,
    pub program: String,
    /// Genera los argumentos a partir de la frecuencia de muestreo pedida.
    pub args: fn(u32) -> Vec<String>,
}

impl PcmProcessSource {
    fn spawn(&self, rate: u32) -> Result<(Child, ChildStdout), AdapterError> {
        let mut child = Command::new(&self.program)
            .args((self.args)(rate))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AdapterError::Backend(format!("no se pudo lanzar {}: {e}", self.program)))?;
        let stdout = child.stdout.take().ok_or_else(|| AdapterError::Backend("sin stdout".into()))?;
        Ok((child, stdout))
    }
}

/// Bucle de lectura: bloques completos → `AudioFrame` hasta EOF o hasta que el receptor se suelte.
fn pump(mut stdout: impl Read, tx: &Sender<AudioFrame>, channel: AudioChannel, rate: u32) {
    let mut buf = vec![0u8; chunk_bytes(rate)];
    let mut total: u64 = 0;
    while stdout.read_exact(&mut buf).is_ok() {
        let samples = decode_s16le(&buf);
        let n = samples.len() as u64;
        let frame = AudioFrame { channel, sample_rate: rate, offset: offset(total, rate), samples };
        total += n;
        if tx.send(frame).is_err() {
            return;
        }
    }
}

impl AudioSource for PcmProcessSource {
    fn channel(&self) -> AudioChannel {
        self.channel
    }

    fn backend_name(&self) -> &'static str {
        self.name
    }

    fn start(&self, rate: u32) -> Result<AudioStream, AdapterError> {
        let (mut child, stdout) = self.spawn(rate)?;
        let (tx, rx) = mpsc::channel();
        let channel = self.channel;
        thread::Builder::new()
            .name(format!("audio-{}", self.name))
            .spawn(move || pump(stdout, &tx, channel, rate))
            .map_err(|e| AdapterError::Backend(e.to_string()))?;
        Ok(AudioStream::new(rx, move || {
            let _ = child.kill();
            let _ = child.wait();
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_helpers() {
        assert_eq!(chunk_bytes(16_000), 3_200);
        assert_eq!(decode_s16le(&[1, 0, 0xff, 0xff, 9]), vec![1, -1]);
        assert_eq!(offset(16_000, 16_000), Duration::from_secs(1));
        assert_eq!(offset(5, 0), Duration::ZERO);
    }

    #[test]
    fn pump_emits_frames_with_offsets() {
        let bytes = vec![0u8; chunk_bytes(16_000) * 2 + 10]; // 2 bloques + resto incompleto
        let (tx, rx) = mpsc::channel();
        pump(bytes.as_slice(), &tx, AudioChannel::Me, 16_000);
        drop(tx);
        let frames: Vec<_> = rx.iter().collect();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].offset, Duration::from_millis(100));
        assert_eq!(frames[0].channel, AudioChannel::Me);
    }

    #[test]
    fn pump_stops_when_receiver_dropped() {
        let bytes = vec![0u8; chunk_bytes(8_000) * 3];
        let (tx, rx) = mpsc::channel();
        drop(rx);
        pump(bytes.as_slice(), &tx, AudioChannel::Them, 8_000); // no debe colgarse
    }

    fn source(program: &str, args: fn(u32) -> Vec<String>) -> PcmProcessSource {
        PcmProcessSource { channel: AudioChannel::Them, name: "test", program: program.into(), args }
    }

    #[test]
    fn missing_program_is_backend_error() {
        let s = source("/no/existe/cluer-xyz", |_| vec![]);
        assert!(matches!(s.start(16_000), Err(AdapterError::Backend(_))));
        assert_eq!(s.backend_name(), "test");
        assert_eq!(s.channel(), AudioChannel::Them);
    }

    #[cfg(unix)]
    #[test]
    fn reads_from_real_process_and_stops() {
        // `head -c 6400 /dev/zero` = 2 bloques de 100 ms a 16 kHz.
        let s = source("/bin/sh", |_| vec!["-c".into(), "head -c 6400 /dev/zero".into()]);
        let mut stream = s.start(16_000).unwrap();
        let rx = stream.take_frames().unwrap();
        assert!(stream.take_frames().is_none());
        let frames: Vec<_> = rx.iter().collect();
        assert_eq!(frames.len(), 2);
        stream.stop();
    }
}
