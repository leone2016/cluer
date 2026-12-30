//! Modelos que se descargan y se usan en este equipo (transcripción local).
//! Cluer no trae ninguno: la persona los descarga desde Ajustes y los puede borrar.

use async_trait::async_trait;

use crate::error::AdapterResult;

/// Un modelo del catálogo y si ya está descargado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModelInfo {
    /// El que se guarda como modelo del proveedor `local`.
    pub id: String,
    pub name: String,
    /// Tamaño aproximado de la descarga.
    pub size_mb: u32,
    pub description: String,
    pub installed: bool,
}

/// Avance de una descarga, de 0 a 1.
pub type DownloadProgress = Box<dyn Fn(f32) + Send + Sync>;

#[async_trait]
pub trait LocalModelStore: std::fmt::Debug + Send + Sync {
    /// Catálogo, en el orden en que se muestra.
    fn list(&self) -> Vec<LocalModelInfo>;

    /// Descarga (o copia de otra app, si ya lo tiene) y comprueba cada archivo.
    /// Un modelo a medio descargar nunca cuenta como instalado.
    async fn download(&self, id: &str, progress: DownloadProgress) -> AdapterResult<()>;

    /// Borra los archivos del modelo (solo los de Cluer).
    fn remove(&self, id: &str) -> AdapterResult<()>;
}
