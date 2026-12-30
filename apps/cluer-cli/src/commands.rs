//! Ejecución de los comandos. La salida va a un `Write` para poder probarla.

use std::{
    io::{BufRead, IsTerminal, Write},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

use cluer_application::{ProviderCatalog, SttCatalog, start_transcription, use_cases::permissions};
use cluer_domain::{
    model::{AudioChannel, AudioFrame, Secret, TranscriptEvent},
    ports::{Permission, PermissionChecker, Provider, ProviderKind, SttSettings},
};
use futures::StreamExt;

use crate::{
    args::{Command, Source},
    wav,
};

pub(crate) const SAMPLE_RATE: u32 = 16_000;
const CHUNK: usize = SAMPLE_RATE as usize / 10;

type Out<'a> = &'a mut dyn Write;

pub(crate) fn list<P: ?Sized + Provider>(catalog: &ProviderCatalog<P>, out: Out<'_>) -> Result<(), String> {
    for p in catalog.list() {
        let kind = match p.kind {
            ProviderKind::Cloud => "nube",
            ProviderKind::Local => "local",
        };
        let state = if !p.available {
            "próximamente".to_string()
        } else if p.needs_api_key {
            let saved = catalog.has_api_key(p.id).map_err(|e| e.to_string())?;
            if saved { "clave guardada".into() } else { format!("sin clave ({})", p.website) }
        } else {
            "listo".into()
        };
        writeln!(out, "{:<10} {:<30} {kind:<6} {state}", p.id, p.name).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Lee la clave sin mostrarla si hay terminal; si no, de la entrada estándar (para scripts).
pub(crate) fn read_key(input: &mut dyn BufRead) -> Result<Secret, String> {
    if std::io::stdin().is_terminal() {
        return rpassword::prompt_password("API key (no se mostrará): ")
            .map(Secret::new)
            .map_err(|e| e.to_string());
    }
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    Ok(Secret::new(line))
}

pub(crate) fn save_key<P: ?Sized + Provider>(
    catalog: &ProviderCatalog<P>,
    id: &str,
    key: &Secret,
    out: Out<'_>,
) -> Result<(), String> {
    catalog.save_api_key(id, key).map_err(|e| e.to_string())?;
    writeln!(out, "Clave de {id} guardada en el llavero del sistema.").map_err(|e| e.to_string())
}

pub(crate) fn delete_key<P: ?Sized + Provider>(
    catalog: &ProviderCatalog<P>,
    id: &str,
    out: Out<'_>,
) -> Result<(), String> {
    catalog.delete_api_key(id).map_err(|e| e.to_string())?;
    writeln!(out, "Clave de {id} borrada.").map_err(|e| e.to_string())
}

/// Reproduce un WAV "en tiempo real" (bloques de 100 ms) como si fuera una fuente de audio.
pub(crate) fn wav_frames(path: &Path, pace: Duration) -> Result<mpsc::Receiver<AudioFrame>, String> {
    let samples = wav::read(path, SAMPLE_RATE)?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for (i, chunk) in samples.chunks(CHUNK).enumerate() {
            let frame = AudioFrame {
                channel: AudioChannel::Them,
                sample_rate: SAMPLE_RATE,
                samples: chunk.to_vec(),
                offset: Duration::from_millis(100 * i as u64),
            };
            if tx.send(frame).is_err() {
                return;
            }
            thread::sleep(pace);
        }
    });
    Ok(rx)
}

/// Transcribe hasta que la fuente se agote o `stop` se resuelva (Ctrl+C).
pub(crate) async fn test(
    catalog: &SttCatalog,
    settings: &SttSettings,
    source: &Source,
    pace: Duration,
    stop: impl std::future::Future<Output = ()>,
    out: Out<'_>,
) -> Result<(), String> {
    let stt = catalog.build(settings).map_err(|e| e.to_string())?;
    let mut mic = None;
    let (channel, frames) = match source {
        Source::Wav(path) => (AudioChannel::Them, wav_frames(Path::new(path), pace)?),
        Source::Microphone => {
            let mut stream =
                cluer_audio::microphone_source().start(SAMPLE_RATE).map_err(|e| e.to_string())?;
            let rx = stream.take_frames().ok_or("el micrófono no entregó audio")?;
            mic = Some(stream);
            (AudioChannel::Me, rx)
        }
    };
    let mut events =
        start_transcription(&stt, channel, SAMPLE_RATE, frames).await.map_err(|e| e.to_string())?;
    writeln!(out, "Transcribiendo con {} (Ctrl+C para terminar)…", stt.provider_id())
        .map_err(|e| e.to_string())?;
    let mut stop = std::pin::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop, if mic.is_some() => {
                if let Some(m) = mic.take() { m.stop(); }
            }
            ev = events.next() => match ev {
                Some(Ok(e)) => show(&e, out)?,
                Some(Err(e)) => return Err(e.to_string()),
                None => break,
            },
        }
    }
    writeln!(out).map_err(|e| e.to_string())
}

fn show(event: &TranscriptEvent, out: Out<'_>) -> Result<(), String> {
    let r = match event {
        TranscriptEvent::Partial { text, .. } => write!(out, "\r\x1b[2K… {text}"),
        TranscriptEvent::Final(u) => {
            writeln!(out, "\r\x1b[2K[{:>6.1}s] {}", u.start.as_secs_f32(), u.text)
        }
    };
    r.and_then(|()| out.flush()).map_err(|e| e.to_string())
}

/// Aviso previo si al comando le falta un permiso (no lo detiene: el sistema puede preguntarlo).
pub(crate) fn preflight(checker: &dyn PermissionChecker, command: &Command) -> Option<String> {
    let needs: &[Permission] = match command {
        Command::Test { source: Source::Microphone, .. } => &[Permission::Microphone],
        Command::Ask { screenshot: true, .. } => &[Permission::ScreenRecording],
        _ => &[],
    };
    permissions::cli_warning(checker, needs)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use cluer_secrets::KeyringSecretStore;
    use keyring_core::mock;

    use super::*;

    #[derive(Debug)]
    struct Denied;
    impl PermissionChecker for Denied {
        fn platform(&self) -> &'static str {
            "macos"
        }
        fn permissions(&self) -> Vec<Permission> {
            vec![Permission::Microphone, Permission::ScreenRecording]
        }
        fn status(&self, _: Permission) -> cluer_domain::ports::PermissionStatus {
            cluer_domain::ports::PermissionStatus::Denied
        }
        fn request(&self, _: Permission) -> Result<(), cluer_domain::AdapterError> {
            Ok(())
        }
        fn open_settings(&self, _: Permission) -> Result<(), cluer_domain::AdapterError> {
            Ok(())
        }
    }

    #[test]
    fn preflight_warns_only_when_needed() {
        let mic = Command::Test { settings: SttSettings::default(), source: Source::Microphone };
        assert!(preflight(&Denied, &mic).unwrap().contains("Micrófono"));
        let wav = Command::Test { settings: SttSettings::default(), source: Source::Wav("a.wav".into()) };
        assert_eq!(preflight(&Denied, &wav), None);
        let ask = |screenshot| Command::Ask {
            settings: cluer_domain::ports::LlmSettings::default(),
            question: "q".into(),
            screenshot,
        };
        assert!(preflight(&Denied, &ask(true)).unwrap().contains("Grabación de pantalla"));
        assert_eq!(preflight(&Denied, &ask(false)), None);
        assert_eq!(preflight(&Denied, &Command::Help), None);
        assert!(
            Denied.request(Permission::Microphone).is_ok()
                && Denied.open_settings(Permission::Microphone).is_ok()
        );
        assert!(permissions::report(&Denied).contains("✘ Micrófono"));
    }

    fn catalog() -> SttCatalog {
        let secrets = KeyringSecretStore::with_store(mock::Store::new().unwrap(), "cluer-cli-test");
        SttCatalog::new(cluer_stt::providers(), Arc::new(secrets))
    }

    fn text(buf: Vec<u8>) -> String {
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn list_save_and_delete_keys() {
        let c = catalog();
        let mut out = vec![];
        list(&c, &mut out).unwrap();
        let listing = text(std::mem::take(&mut out));
        assert!(listing.contains("soniox") && listing.contains("sin clave"));
        assert!(listing.lines().any(|l| l.starts_with("local ") && l.ends_with("listo")), "{listing}");

        save_key(&c, "soniox", &Secret::new("sk-1"), &mut out).unwrap();
        list(&c, &mut out).unwrap();
        assert!(text(std::mem::take(&mut out)).contains("clave guardada"));
        delete_key(&c, "soniox", &mut out).unwrap();
        assert!(save_key(&c, "local", &Secret::new("x"), &mut out).is_err());
        assert!(delete_key(&c, "x", &mut out).is_err());
    }

    #[test]
    fn reads_key_from_piped_input() {
        // En tests stdin no es un terminal: se lee la línea.
        let key = read_key(&mut "sk-abc\n".as_bytes()).unwrap();
        assert_eq!(key.expose().trim(), "sk-abc");
    }

    #[test]
    fn shows_partial_and_final() {
        let mut out = vec![];
        show(&TranscriptEvent::Partial { speaker: AudioChannel::Me, text: "ho".into() }, &mut out).unwrap();
        let u = cluer_domain::model::Utterance {
            speaker: AudioChannel::Me,
            text: "hola".into(),
            start: Duration::from_millis(1500),
            end: Duration::ZERO,
        };
        show(&TranscriptEvent::Final(u), &mut out).unwrap();
        let s = text(out);
        assert!(s.contains("… ho") && s.contains("[   1.5s] hola"));
    }

    #[tokio::test]
    async fn test_command_reports_missing_key_and_bad_wav() {
        let c = catalog();
        let mut out = vec![];
        let settings = SttSettings::default();
        let wav = Source::Wav("/no/existe.wav".into());
        let err =
            test(&c, &settings, &wav, Duration::ZERO, std::future::pending(), &mut out).await.unwrap_err();
        assert!(err.contains("API key"), "{err}");
        c.save_api_key("soniox", &Secret::new("k")).unwrap();
        let err =
            test(&c, &settings, &wav, Duration::ZERO, std::future::pending(), &mut out).await.unwrap_err();
        assert!(err.contains("no se pudo abrir"), "{err}");
    }
}
