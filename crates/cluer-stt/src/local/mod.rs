//! Transcripción en este equipo, sin internet ni API key, con modelos que la persona descarga
//! (Cluer no trae ninguno): Parakeet v3, Canary 180M Flash y Whisper (Small y Turbo), todos sobre
//! ONNX Runtime en la CPU. No transcriben en streaming: [`segmenter`] corta el audio en frases y
//! re-transcribe lo dicho cada poco para dar parciales.

mod canary;
mod download;
mod mel;
pub mod models;
mod onnx;
mod parakeet;
mod segmenter;
mod session;
#[cfg(test)]
mod test_audio;
mod whisper;
mod whisper_tokens;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    model::{AudioChannel, Secret},
    ports::{
        ModelInfo, Provider, ProviderInfo, ProviderKind, SpeechToText, SttProvider, SttSession, SttSettings,
    },
};

pub use download::ModelStore;
use models::{Engine, LocalModel};
use session::{Recognizer, SharedRecognizer};

/// Carga un modelo de una carpeta con los idiomas de Ajustes.
type Loader = fn(&LocalModel, &Path, &[String]) -> Result<Box<dyn Recognizer>, AdapterError>;

/// Modelo cargado en memoria (carpeta, idiomas y reconocedor). Se reutiliza entre sesiones.
type Cache = Arc<Mutex<Option<(PathBuf, Vec<String>, SharedRecognizer)>>>;

fn load_model(model: &LocalModel, dir: &Path, hints: &[String]) -> Result<Box<dyn Recognizer>, AdapterError> {
    Ok(match model.engine {
        Engine::Parakeet => Box::new(parakeet::Parakeet::load(dir)?),
        Engine::Canary => Box::new(canary::Canary::load(dir, hints)?),
        Engine::Whisper => Box::new(whisper::Whisper::load(dir, hints)?),
    })
}

pub struct LocalProvider {
    /// Carpeta de modelos de Cluer (los descarga [`ModelStore`]).
    root: Option<PathBuf>,
    loader: Loader,
    cache: Cache,
}

impl Default for LocalProvider {
    fn default() -> Self {
        Self { root: models::default_dir(), loader: load_model, cache: Cache::default() }
    }
}

impl std::fmt::Debug for LocalProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalProvider").field("root", &self.root).finish_non_exhaustive()
    }
}

fn label(m: &LocalModel) -> String {
    format!("{} · {} MB · {}", m.name, m.size_mb, m.description)
}

impl LocalProvider {
    fn locate(&self, model: &LocalModel) -> Option<PathBuf> {
        models::locate(model, self.root.as_deref()?)
    }

    fn installed(&self) -> Vec<(&'static LocalModel, PathBuf)> {
        models::CATALOG.iter().filter_map(|m| Some((m, self.locate(m)?))).collect()
    }
}

#[async_trait]
impl Provider for LocalProvider {
    fn info(&self) -> ProviderInfo {
        ProviderInfo {
            id: "local",
            name: "Modelo local (en este equipo)",
            kind: ProviderKind::Local,
            needs_api_key: false,
            website: "",
            available: true,
        }
    }

    /// Solo los modelos ya descargados.
    async fn models(&self, _: Option<&Secret>) -> Result<Vec<ModelInfo>, AdapterError> {
        let list: Vec<ModelInfo> = self
            .installed()
            .into_iter()
            .map(|(m, _)| ModelInfo { id: m.id.into(), name: Some(label(m)) })
            .collect();
        if list.is_empty() {
            return Err(AdapterError::Unsupported(
                "no hay modelos descargados en este equipo; descarga uno en Ajustes → Transcripción".into(),
            ));
        }
        Ok(list)
    }
}

impl SttProvider for LocalProvider {
    fn default_model(&self) -> &'static str {
        models::PARAKEET_V3.id
    }

    fn create(
        &self,
        settings: &SttSettings,
        _: Option<Secret>,
    ) -> Result<Arc<dyn SpeechToText>, AdapterError> {
        let id = settings.model.as_deref().unwrap_or(models::PARAKEET_V3.id);
        let model = models::find(id)
            .ok_or_else(|| AdapterError::Unsupported(format!("«{id}» no es un modelo local conocido")))?;
        let dir = self.locate(model).ok_or_else(|| {
            AdapterError::Unsupported(format!(
                "{} no está descargado; descárgalo en Ajustes → Transcripción",
                model.name
            ))
        })?;
        Ok(Arc::new(LocalStt {
            model,
            dir,
            hints: settings.language_hints.clone(),
            loader: self.loader,
            cache: self.cache.clone(),
        }))
    }
}

struct LocalStt {
    model: &'static LocalModel,
    dir: PathBuf,
    hints: Vec<String>,
    loader: Loader,
    cache: Cache,
}

impl std::fmt::Debug for LocalStt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalStt").field("dir", &self.dir).finish_non_exhaustive()
    }
}

impl LocalStt {
    /// El reconocedor de esta carpeta: el que ya está en memoria o uno recién cargado.
    /// La carga bloquea (~1 s), así que va fuera del runtime; la segunda sesión espera y reutiliza.
    async fn recognizer(&self) -> Result<SharedRecognizer, AdapterError> {
        let (model, dir, hints) = (self.model, self.dir.clone(), self.hints.clone());
        let (loader, cache) = (self.loader, self.cache.clone());
        tokio::task::spawn_blocking(move || {
            let mut cached =
                cache.lock().map_err(|_| AdapterError::Backend("transcripción local: estado roto".into()))?;
            if let Some((loaded, langs, rec)) = cached.as_ref()
                && *loaded == dir
                && *langs == hints
            {
                return Ok(rec.clone());
            }
            // Se suelta el modelo anterior antes de cargar otro (no caben dos en memoria).
            *cached = None;
            tracing::info!(dir = %dir.display(), "cargando el modelo de transcripción local");
            let rec: SharedRecognizer = Arc::new(Mutex::new(loader(model, &dir, &hints)?));
            *cached = Some((dir, hints, rec.clone()));
            Ok(rec)
        })
        .await
        .map_err(|e| AdapterError::Backend(format!("transcripción local: {e}")))?
    }
}

#[async_trait]
impl SpeechToText for LocalStt {
    fn provider_id(&self) -> &'static str {
        "local"
    }

    async fn open(&self, channel: AudioChannel, _sample_rate: u32) -> Result<SttSession, AdapterError> {
        session::open(self.recognizer().await?, channel, self.model.partials)
    }
}

#[cfg(test)]
mod tests;
