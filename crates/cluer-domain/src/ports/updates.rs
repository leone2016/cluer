//! Versiones nuevas de Cluer: el último release publicado y abrir su descarga.

use async_trait::async_trait;

use crate::error::AdapterResult;

/// Un archivo del release (un instalador).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
}

/// El último release publicado (nunca un borrador).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Tag, p. ej. `vcluer-2026-12-30-20.02.11`.
    pub tag: String,
    /// Página del release, por si no hay instalador para este sistema.
    pub page: String,
    pub assets: Vec<ReleaseAsset>,
}

#[async_trait]
pub trait UpdateSource: std::fmt::Debug + Send + Sync {
    /// El último release publicado, o `None` si todavía no hay ninguno.
    async fn latest(&self) -> AdapterResult<Option<Release>>;

    /// Abre un enlace en el navegador (la descarga del instalador).
    fn open(&self, url: &str) -> AdapterResult<()>;
}
