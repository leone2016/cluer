//! Windows: captura nativa con `cpal` (WASAPI), sin programas externos.
//! - Micrófono («Yo»): dispositivo de entrada por defecto.
//! - Audio del sistema («Ellos»): dispositivo de **salida** por defecto abierto como entrada, que
//!   en WASAPI es el modo *loopback* (lo que suena por los altavoces o auriculares). Sin permisos.
//!   Si no suena nada, WASAPI no entrega muestras: la transcripción simplemente espera.
//!
//! Solo *glue*, igual que `macos.rs` (mismo esquema, otros mensajes): la conversión de formatos
//! vive en `framer.rs` (con tests).

use std::{
    sync::mpsc::{self, Sender},
    thread,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame},
    ports::{AudioSource, AudioStream},
};
use cpal::{
    SampleFormat,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::framer::Framer;

#[derive(Debug)]
pub(crate) struct WasapiSource {
    channel: AudioChannel,
    name: &'static str,
}

pub(crate) fn microphone() -> WasapiSource {
    WasapiSource { channel: AudioChannel::Me, name: "windows-wasapi-mic" }
}

pub(crate) fn system_audio() -> WasapiSource {
    WasapiSource { channel: AudioChannel::Them, name: "windows-wasapi-loopback" }
}

fn backend(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(e.to_string())
}

fn hint(channel: AudioChannel, e: &dyn std::fmt::Display) -> AdapterError {
    match channel {
        AudioChannel::Me => AdapterError::Backend(format!(
            "{e}. Revisa Configuración → Privacidad y seguridad → Micrófono (permitir que las apps de \
             escritorio accedan al micrófono) y que haya un micrófono conectado"
        )),
        AudioChannel::Them => AdapterError::Backend(format!(
            "{e}. Revisa que haya una salida de audio activa (altavoces o auriculares)"
        )),
    }
}

impl WasapiSource {
    fn build(&self, rate: u32, tx: Sender<AudioFrame>) -> Result<cpal::Stream, AdapterError> {
        let host = cpal::default_host();
        let (device, config) = match self.channel {
            AudioChannel::Me => {
                let d = host.default_input_device().ok_or_else(|| hint(self.channel, &"no hay micrófono"))?;
                let c = d.default_input_config().map_err(|e| hint(self.channel, &e))?;
                (d, c)
            }
            AudioChannel::Them => {
                let d = host
                    .default_output_device()
                    .ok_or_else(|| hint(self.channel, &"no hay salida de audio"))?;
                let c = d.default_output_config().map_err(|e| hint(self.channel, &e))?;
                (d, c)
            }
        };
        let mut framer = Framer::new(self.channel, config.channels(), config.sample_rate(), rate);
        let name = self.name;
        let on_err = move |e| tracing::warn!(backend = name, error = %e, "error de captura");
        let stream = match config.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                config.config(),
                move |data: &[f32], _: &_| send_all(&tx, framer.push_f32(data)),
                on_err,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config.config(),
                move |data: &[i16], _: &_| send_all(&tx, framer.push_i16(data)),
                on_err,
                None,
            ),
            other => return Err(AdapterError::Unsupported(format!("formato de audio {other:?}"))),
        };
        let stream = stream.map_err(|e| hint(self.channel, &e))?;
        stream.play().map_err(|e| hint(self.channel, &e))?;
        tracing::info!(backend = name, formato = ?config, "captura de audio en marcha");
        Ok(stream)
    }
}

fn send_all(tx: &Sender<AudioFrame>, frames: Vec<AudioFrame>) {
    for f in frames {
        let _ = tx.send(f);
    }
}

impl AudioSource for WasapiSource {
    fn channel(&self) -> AudioChannel {
        self.channel
    }

    fn backend_name(&self) -> &'static str {
        self.name
    }

    /// `cpal::Stream` no es `Send` en WASAPI: vive en su propio hilo hasta que se pide parar.
    fn start(&self, rate: u32) -> Result<AudioStream, AdapterError> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let source = WasapiSource { channel: self.channel, name: self.name };
        thread::Builder::new()
            .name(format!("audio-{}", self.name))
            .spawn(move || match source.build(rate, tx) {
                Ok(stream) => {
                    let _ = ready_tx.send(Ok(()));
                    let _ = stop_rx.recv();
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(backend)?;
        ready_rx.recv().map_err(backend)??;
        Ok(AudioStream::new(rx, move || {
            let _ = stop_tx.send(());
        }))
    }
}
