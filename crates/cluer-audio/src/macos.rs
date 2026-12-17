//! macOS.
//! - Audio del sistema: `audiotee` (<https://github.com/makeusabrew/audiotee>), que usa
//!   Core Audio Process Taps (macOS 14.2+). Requiere `NSAudioCaptureUsageDescription`
//!   en el Info.plist del bundle final. Se busca en `$CLUER_AUDIOTEE`, junto al ejecutable
//!   o en el PATH.
//! - Micrófono: `sox -d` (`brew install sox`) como solución temporal → migrar a `cpal`.

use std::path::PathBuf;

use cluer_domain::model::AudioChannel;

use crate::PcmProcessSource;

fn sidecar(env: &str, name: &str) -> String {
    if let Ok(p) = std::env::var(env) {
        return p;
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        let candidate = dir.join(name);
        if candidate.exists() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    name.to_string()
}

pub(crate) fn system_audio() -> PcmProcessSource {
    PcmProcessSource {
        channel: AudioChannel::Them,
        name: "macos-audiotee",
        program: sidecar("CLUER_AUDIOTEE", "audiotee"),
        args: |rate| {
            vec![
                "--sample-rate".into(),
                rate.to_string(),
                "--chunk-duration".into(),
                "0.1".into(),
                // No capturarnos a nosotros mismos.
                "--exclude-processes".into(),
                std::process::id().to_string(),
            ]
        },
    }
}

pub(crate) fn microphone() -> PcmProcessSource {
    PcmProcessSource {
        channel: AudioChannel::Me,
        name: "macos-sox-mic",
        program: sidecar("CLUER_SOX", "sox"),
        args: |rate| {
            [
                "-q",
                "-d",
                "-t",
                "raw",
                "-r",
                &rate.to_string(),
                "-c",
                "1",
                "-b",
                "16",
                "-e",
                "signed-integer",
                "-",
            ]
            .iter()
            .map(ToString::to_string)
            .collect()
        },
    }
}
