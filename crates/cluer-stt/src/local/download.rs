//! Descarga de modelos locales desde Hugging Face:
//! revisión fija (con revisiones anteriores de respaldo), tamaño y SHA-256 por archivo,
//! y copia desde otra app que ya lo tenga (Handy) antes de ir a la red.
//! Cada archivo se escribe en `<nombre>.part` y solo toma su nombre si el hash coincide:
//! una descarga cortada nunca parece instalada.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    ports::{DownloadProgress, LocalModelInfo, LocalModelStore},
};
use futures::{Stream, StreamExt, stream};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::models::{self, LocalModel, ModelFile};

/// Bloques de lectura al copiar de otra carpeta.
const CHUNK: usize = 1 << 20;

pub(crate) const HUB: &str = "https://huggingface.co";

fn save_error(e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("no se pudo guardar el modelo: {e}"))
}

/// Avisa del progreso solo cuando avanza al menos un 0,5 % (la red llega en trozos pequeños).
struct Reporter {
    total: u64,
    done: u64,
    last: Mutex<f32>,
    callback: DownloadProgress,
}

impl Reporter {
    fn report(&self, got: u64) {
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "fracción entre 0 y 1 para una barra de progreso"
        )]
        let fraction = ((self.done + got) as f64 / self.total.max(1) as f64).min(1.0) as f32;
        if let Ok(mut last) = self.last.lock()
            && (fraction - *last >= 0.005 || (fraction >= 1.0 && *last < 1.0))
        {
            *last = fraction;
            (self.callback)(fraction);
        }
    }
}

/// Escribe `chunks` en `<destino>.part` comprobando tamaño y hash; si cuadra, lo renombra.
/// `Ok(false)`: no era el archivo esperado (se borra el `.part`).
async fn save<S, E>(
    chunks: S,
    target: &Path,
    file: &ModelFile,
    progress: &Reporter,
) -> Result<bool, AdapterError>
where
    S: Stream<Item = Result<Vec<u8>, E>> + Unpin,
    E: std::fmt::Display,
{
    let part = target.with_file_name(format!("{}.part", file.name));
    let result = write_part(chunks, &part, file, progress).await;
    if matches!(result, Ok(true)) {
        tokio::fs::rename(&part, target).await.map_err(save_error)?;
    } else {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

async fn write_part<S, E>(
    mut chunks: S,
    part: &Path,
    file: &ModelFile,
    progress: &Reporter,
) -> Result<bool, AdapterError>
where
    S: Stream<Item = Result<Vec<u8>, E>> + Unpin,
    E: std::fmt::Display,
{
    let mut out = tokio::fs::File::create(part).await.map_err(save_error)?;
    let (mut hash, mut got) = (Sha256::new(), 0u64);
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|e| {
            AdapterError::Backend(format!(
                "la descarga se cortó ({e}); revisa la conexión e inténtalo otra vez"
            ))
        })?;
        got += chunk.len() as u64;
        if got > file.size {
            return Ok(false);
        }
        hash.update(&chunk);
        out.write_all(&chunk).await.map_err(save_error)?;
        progress.report(got);
    }
    out.flush().await.map_err(save_error)?;
    Ok(got == file.size && format!("{:x}", hash.finalize()) == file.sha256)
}

/// Un archivo del disco, por bloques.
async fn read_file(path: &Path) -> std::io::Result<impl Stream<Item = std::io::Result<Vec<u8>>> + Unpin> {
    let f = tokio::fs::File::open(path).await?;
    Ok(Box::pin(stream::unfold(Some(f), |f| async move {
        let mut f = f?;
        let mut buf = vec![0; CHUNK];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok(buf), Some(f)))
            }
            Err(e) => Some((Err(e), None)),
        }
    })))
}

/// Modelos locales de Cluer: lista, descarga y borrado.
#[derive(Debug, Clone)]
pub struct ModelStore {
    /// Carpeta de modelos de Cluer (`None` si el sistema no tiene carpeta de datos).
    pub(crate) root: Option<PathBuf>,
    /// Carpetas de otras apps de las que copiar (solo lectura).
    pub(crate) sources: Vec<PathBuf>,
    pub(crate) hub: String,
    pub(crate) catalog: &'static [LocalModel],
    /// `None` si no se pudo preparar HTTPS (p. ej. sin certificados del sistema): descargar
    /// da un error claro en vez de tumbar la app al arrancar.
    pub(crate) http: Option<reqwest::Client>,
}

impl Default for ModelStore {
    fn default() -> Self {
        let data = dirs::data_dir();
        Self {
            root: data.as_deref().map(models::models_dir),
            sources: data.as_deref().map(models::copy_sources).unwrap_or_default(),
            hub: HUB.into(),
            catalog: models::CATALOG,
            http: crate::https().ok(),
        }
    }
}

impl ModelStore {
    fn root(&self) -> Result<&Path, AdapterError> {
        self.root
            .as_deref()
            .ok_or_else(|| AdapterError::Unsupported("este sistema no tiene carpeta de datos".into()))
    }

    fn model(&self, id: &str) -> Result<&'static LocalModel, AdapterError> {
        self.catalog
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| AdapterError::Unsupported(format!("«{id}» no es un modelo local conocido")))
    }

    /// Copia el archivo de una carpeta local si alguna lo tiene (incluido uno ya descargado).
    async fn copy_local(
        &self,
        model: &LocalModel,
        file: &ModelFile,
        target: &Path,
        progress: &Reporter,
    ) -> Result<bool, AdapterError> {
        let candidates = std::iter::once(target.to_path_buf())
            .chain(self.sources.iter().map(|d| d.join(model.folder).join(file.remote)));
        for path in candidates {
            let size_ok = tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file() && m.len() == file.size);
            if size_ok
                && let Ok(chunks) = read_file(&path).await
                && save(chunks, target, file, progress).await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Descarga el archivo probando la revisión fija y luego las anteriores (o, si el archivo es
    /// de otro repositorio, de ese).
    async fn fetch_remote(
        &self,
        model: &LocalModel,
        file: &ModelFile,
        target: &Path,
        progress: &Reporter,
    ) -> Result<(), AdapterError> {
        let mut gone = 0;
        let (repo, revisions): (_, Vec<&str>) = match file.from {
            Some((repo, revision)) => (repo, vec![revision]),
            None => {
                (model.repo, std::iter::once(model.revision).chain(model.older.iter().copied()).collect())
            }
        };
        let tries = revisions.len();
        for revision in revisions {
            let url = format!("{}/{repo}/resolve/{revision}/{}", self.hub.trim_end_matches('/'), file.remote);
            let http =
                self.http.as_ref().ok_or_else(|| crate::https().err().unwrap_or_else(crate::no_tls))?;
            let resp = http.get(&url).send().await.map_err(|e| {
                AdapterError::Backend(format!(
                    "no se pudo descargar ({e}); revisa la conexión e inténtalo otra vez"
                ))
            })?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                gone += 1;
                continue;
            }
            if !resp.status().is_success() {
                return Err(AdapterError::Backend(format!(
                    "Hugging Face respondió {} al pedir {}",
                    resp.status(),
                    file.name
                )));
            }
            let chunks = resp.bytes_stream().map(|c| c.map(|b| b.to_vec()));
            if save(chunks, target, file, progress).await? {
                return Ok(());
            }
        }
        Err(AdapterError::Backend(if gone == tries {
            format!(
                "el archivo {} ya no está donde Cluer lo descarga (el autor lo movió); actualiza Cluer",
                file.name
            )
        } else {
            format!("el archivo descargado {} no es el esperado; inténtalo otra vez", file.name)
        }))
    }
}

#[async_trait]
impl LocalModelStore for ModelStore {
    fn list(&self) -> Vec<LocalModelInfo> {
        self.catalog
            .iter()
            .map(|m| LocalModelInfo {
                id: m.id.into(),
                name: m.name.into(),
                size_mb: m.size_mb,
                description: m.description.into(),
                installed: self.root.as_deref().is_some_and(|r| models::locate(m, r).is_some()),
            })
            .collect()
    }

    async fn download(&self, id: &str, progress: DownloadProgress) -> Result<(), AdapterError> {
        let model = self.model(id)?;
        let folder = self.root()?.join(model.folder);
        tokio::fs::create_dir_all(&folder).await.map_err(save_error)?;
        let mut reporter =
            Reporter { total: model.total_bytes(), done: 0, last: Mutex::new(0.0), callback: progress };
        for file in model.files {
            let target = folder.join(file.name);
            if !self.copy_local(model, file, &target, &reporter).await? {
                self.fetch_remote(model, file, &target, &reporter).await?;
            }
            reporter.done += file.size;
        }
        reporter.report(0);
        tracing::info!(model = id, folder = %folder.display(), "modelo local listo");
        Ok(())
    }

    fn remove(&self, id: &str) -> Result<(), AdapterError> {
        let folder = self.root()?.join(self.model(id)?.folder);
        match std::fs::remove_dir_all(&folder) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(AdapterError::Backend(format!("no se pudo borrar el modelo: {e}"))),
        }
    }
}

#[cfg(test)]
mod tests;
