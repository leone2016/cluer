//! # cluer-stt
//!
//! Proveedores de transcripción. Cada uno vive en su propio módulo e implementa:
//! - `SttProvider` (factory): se describe y crea su motor a partir de la configuración y la API key.
//! - `SpeechToText` (strategy): abre sesiones de transcripción en tiempo real.
//!
//! ## Añadir un proveedor (p. ej. Deepgram)
//! 1. Crear `src/deepgram/` con `protocol.rs` (lógica pura + tests), `client.rs` (transporte) y `mod.rs`.
//! 2. Añadirlo a [`providers`]. Nada más: dominio, casos de uso y UI no cambian.
//!
//! Guía completa: `docs/TRANSCRIPCION.md`.

use std::sync::Arc;

use cluer_domain::ports::SttProvider;

mod local;
mod soniox;

pub use local::{LocalProvider, ModelStore, models as local_models};
pub use soniox::SonioxProvider;

/// Registro de proveedores disponibles, en el orden en que se muestran.
/// Error de HTTPS sin más detalle (no debería verse: `https()` da el motivo real).
fn no_tls() -> cluer_domain::AdapterError {
    cluer_domain::AdapterError::Backend("no se pudo preparar HTTPS".into())
}

/// Cliente HTTPS. Falla (en vez de hacer panic, como `reqwest::Client::new`) si el sistema no
/// tiene certificados raíz.
fn https() -> Result<reqwest::Client, cluer_domain::AdapterError> {
    reqwest::Client::builder().build().map_err(|e| {
        cluer_domain::AdapterError::Backend(format!(
            "no se pudo preparar HTTPS ({e}); ¿faltan los certificados del sistema? En Linux: paquete ca-certificates"
        ))
    })
}

pub fn providers() -> Vec<Arc<dyn SttProvider>> {
    vec![Arc::new(SonioxProvider::default()), Arc::new(LocalProvider::default())]
}

#[cfg(test)]
mod tests {
    #[test]
    fn registry_has_unique_ids() {
        let ids: Vec<_> = super::providers().iter().map(|p| p.info().id).collect();
        let mut dedup = ids.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(ids.len(), dedup.len());
        assert_eq!(ids[0], "soniox");
    }
}
