//! Parakeet v3 (NVIDIA, formato onnx-asr) con `parakeet-rs` sobre ONNX Runtime, en la CPU.
//! Solo la parte que toca el modelo: el corte en frases y las sesiones están en otros módulos.

use std::path::Path;

use cluer_domain::AdapterError;
use parakeet_rs::{ExecutionConfig, ParakeetTDT, Transcriber};

use super::{
    onnx::{self, THREADS, environment},
    session::{MODEL_RATE, Recognizer},
};

fn backend(e: impl std::fmt::Display) -> AdapterError {
    onnx::backend("Parakeet", e)
}

pub(crate) struct Parakeet(ParakeetTDT);

impl Parakeet {
    /// Carga el modelo (~1 s y ~1 GB de memoria). Bloquea.
    pub(crate) fn load(dir: &Path) -> Result<Self, AdapterError> {
        let config = ExecutionConfig::new().with_intra_threads(THREADS).with_environment(environment()?);
        ParakeetTDT::from_pretrained(dir, Some(config)).map(Self).map_err(backend)
    }
}

impl Recognizer for Parakeet {
    fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError> {
        Ok(self.0.transcribe_samples(onnx::to_f32(samples), MODEL_RATE, 1, None).map_err(backend)?.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::models;

    #[test]
    fn missing_model_is_an_error() {
        let err = Parakeet::load(Path::new("/no/existe")).err();
        assert!(matches!(err, Some(AdapterError::Backend(m)) if m.starts_with("Parakeet:")));
    }

    /// Con el modelo descargado en este equipo, transcribe de verdad (si no está, no hay nada que probar).
    #[test]
    fn transcribes_with_the_real_model_when_downloaded() {
        // La copia de Cluer o, si no la hay todavía, la de otra app (solo para esta prueba).
        let data = dirs::data_dir().unwrap_or_default();
        let roots = std::iter::once(models::models_dir(&data)).chain(models::copy_sources(&data));
        let Some(dir) = roots.into_iter().find_map(|r| models::locate(&models::PARAKEET_V3, &r)) else {
            return;
        };
        let mut model = Parakeet::load(&dir).unwrap();
        // 1 s de silencio: no hay palabras.
        assert_eq!(model.transcribe(&vec![0; 16_000]).unwrap().trim(), "");
    }
}
