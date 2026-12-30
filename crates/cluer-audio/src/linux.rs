//! Linux. `parec` funciona tanto con `PulseAudio` como con `PipeWire` (`pipewire-pulse`).
//! - Audio del sistema: el "monitor" del sink por defecto (`@DEFAULT_MONITOR@`).
//! - Micrófono: la fuente por defecto (`@DEFAULT_SOURCE@`).
//!
//! Dependencia de instalación: `pulseaudio-utils` (Debian/Ubuntu) o `libpulse` (Arch/Fedora).

use cluer_domain::model::AudioChannel;

use crate::PcmProcessSource;

fn parec_args(device: &'static str) -> impl Fn(u32) -> Vec<String> {
    move |rate| {
        vec![
            format!("--device={device}"),
            "--format=s16le".into(),
            format!("--rate={rate}"),
            "--channels=1".into(),
            "--raw".into(),
            "--latency-msec=50".into(),
        ]
    }
}

pub(crate) fn system_audio() -> PcmProcessSource {
    PcmProcessSource {
        channel: AudioChannel::Them,
        name: "linux-parec-monitor",
        program: "parec".into(),
        args: |r| parec_args("@DEFAULT_MONITOR@")(r),
    }
}

pub(crate) fn microphone() -> PcmProcessSource {
    PcmProcessSource {
        channel: AudioChannel::Me,
        name: "linux-parec-source",
        program: "parec".into(),
        args: |r| parec_args("@DEFAULT_SOURCE@")(r),
    }
}
