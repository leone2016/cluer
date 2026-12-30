//! Pruebas del proveedor local con un reconocedor falso (sin modelo real).

use std::{
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};

use cluer_domain::model::{AudioFrame, TranscriptEvent};
use futures::StreamExt;

use super::*;

static LOADS: AtomicUsize = AtomicUsize::new(0);

struct Echo;
impl Recognizer for Echo {
    fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError> {
        Ok(format!("{} muestras", samples.len()))
    }
}

#[expect(clippy::unnecessary_wraps, reason = "tiene la firma de `Loader`, que puede fallar")]
fn fake_loader(_: &LocalModel, _: &Path, _: &[String]) -> Result<Box<dyn Recognizer>, AdapterError> {
    LOADS.fetch_add(1, Ordering::SeqCst);
    Ok(Box::new(Echo))
}

fn failing_loader(_: &LocalModel, _: &Path, _: &[String]) -> Result<Box<dyn Recognizer>, AdapterError> {
    Err(AdapterError::Backend("Parakeet: archivo dañado".into()))
}

/// Carpeta temporal con (o sin) Parakeet v3 "descargado".
fn provider(name: &str, installed: bool, loader: Loader) -> (LocalProvider, PathBuf) {
    let root = std::env::temp_dir().join(format!("cluer-local-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    if installed {
        let dir = root.join(models::PARAKEET_V3.folder);
        std::fs::create_dir_all(&dir).unwrap();
        for f in models::PARAKEET_V3.files {
            // Del tamaño exacto, sin escribir 650 MB.
            std::fs::File::create(dir.join(f.name)).unwrap().set_len(f.size).unwrap();
        }
    }
    (LocalProvider { root: Some(root.clone()), loader, cache: Cache::default() }, root)
}

fn settings(model: Option<&str>) -> SttSettings {
    SttSettings { provider: "local".into(), model: model.map(str::to_owned), language_hints: vec![] }
}

#[tokio::test]
async fn lists_only_downloaded_models() {
    let (p, root) = provider("lista", true, fake_loader);
    let info = p.info();
    assert!(info.available && !info.needs_api_key);
    assert_eq!(p.default_model(), "parakeet-v3");
    let list = p.models(None).await.unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].name.as_deref().unwrap().starts_with("Parakeet v3 · 670 MB"));
    assert!(format!("{p:?}").contains("LocalProvider"));
    let _ = std::fs::remove_dir_all(root);

    let nowhere = LocalProvider { root: None, loader: fake_loader, cache: Cache::default() };
    assert!(nowhere.models(None).await.is_err());
    let (empty, _) = provider("vacia", false, fake_loader);
    assert!(matches!(empty.models(None).await, Err(AdapterError::Unsupported(m)) if m.contains("Ajustes")));
    assert!(
        matches!(empty.create(&settings(None), None), Err(AdapterError::Unsupported(m)) if m.contains("no está descargado"))
    );
    assert!(
        matches!(empty.create(&settings(Some("whisper-x")), None), Err(AdapterError::Unsupported(m)) if m.contains("whisper-x"))
    );
}

#[tokio::test]
async fn both_channels_share_one_loaded_model_and_transcribe() {
    let (p, root) = provider("sesion", true, fake_loader);
    let stt = p.create(&settings(Some("parakeet-v3")), None).unwrap();
    assert_eq!(stt.provider_id(), "local");
    assert!(format!("{stt:?}").contains("LocalStt"));
    let before = LOADS.load(Ordering::SeqCst);
    let me = stt.open(AudioChannel::Me, 16_000).await.unwrap();
    let them = p.create(&settings(None), None).unwrap().open(AudioChannel::Them, 16_000).await.unwrap();
    assert_eq!(LOADS.load(Ordering::SeqCst) - before, 1, "el modelo se carga una sola vez");
    drop(them);

    let voice: Vec<i16> = (0..16_000).map(|i| if (i / 8) % 2 == 0 { 6_000 } else { -6_000 }).collect();
    me.audio
        .send(&AudioFrame {
            channel: AudioChannel::Me,
            sample_rate: 16_000,
            samples: voice,
            offset: Duration::ZERO,
        })
        .unwrap();
    me.audio.finish();
    let events: Vec<_> = me.events.map(Result::unwrap).collect().await;
    assert!(matches!(events.last(), Some(TranscriptEvent::Final(u)) if u.text.ends_with("muestras")));
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn a_broken_model_is_reported_when_opening() {
    let (p, root) = provider("roto", true, failing_loader);
    let stt = p.create(&settings(None), None).unwrap();
    assert!(
        matches!(stt.open(AudioChannel::Me, 16_000).await, Err(AdapterError::Backend(m)) if m.contains("dañado"))
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn each_engine_loads_its_own_files() {
    for model in models::CATALOG {
        let err =
            load_model(model, Path::new("/no/existe"), &[]).err().map(|e| e.to_string()).unwrap_or_default();
        let engine = format!("{:?}", model.engine);
        assert!(err.contains(&engine), "{engine}: {err}");
    }
}
