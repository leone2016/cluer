//! Lo común a los motores sobre ONNX Runtime (el que trae `parakeet-rs`, enlazado en el binario):
//! el entorno único del proceso, abrir sesiones y pasar tensores.

use std::{path::Path, sync::OnceLock};

use cluer_domain::AdapterError;
use parakeet_rs::ort::{
    environment::Environment,
    session::{Session, builder::AutoDevicePolicy},
    value::{DynValue, Tensor},
};

/// Hilos de cálculo por frase: deja CPU libre para la app y la otra sesión.
pub(crate) const THREADS: usize = 4;

pub(crate) fn backend(engine: &str, e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("{engine}: {e}"))
}

/// ONNX Runtime admite un solo entorno por proceso.
pub(crate) fn environment() -> Result<Environment, AdapterError> {
    static ENV: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| parakeet_rs::ort::init().with_name("cluer").build().map_err(|e| e.to_string()))
        .clone()
        .map_err(|e| backend("ONNX Runtime", e))
}

/// Abre un modelo `.onnx` en la CPU. Sin `PreferCPU`, `ort` registra `CoreML` en macOS: no admite
/// tensores vacíos (la caché inicial de Canary) y cambia los números (Whisper deja de oír).
pub(crate) fn session(engine: &str, path: &Path) -> Result<Session, AdapterError> {
    let err = |e: parakeet_rs::ort::Error| backend(engine, format!("{}: {e}", path.display()));
    Session::builder(&environment()?)
        .map_err(err)?
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(|e| err(e.into()))?
        .with_intra_threads(THREADS)
        .map_err(|e| err(e.into()))?
        .commit_from_file(path)
        .map_err(err)
}

/// Tensor de `shape` con `data` (por filas).
pub(crate) fn tensor<T>(engine: &str, shape: &[usize], data: Vec<T>) -> Result<DynValue, AdapterError>
where
    T: parakeet_rs::ort::value::PrimitiveTensorElementType + std::fmt::Debug + Clone + 'static,
{
    let shape: Vec<i64> = shape.iter().map(|&d| i64::try_from(d).unwrap_or(i64::MAX)).collect();
    Ok(Tensor::from_array((shape, data.into_boxed_slice())).map_err(|e| backend(engine, e))?.into_dyn())
}

/// Las puntuaciones del último paso de unos `logits` `[1, pasos, vocabulario]`.
pub(crate) fn last_logits(engine: &str, logits: &DynValue) -> Result<Vec<f32>, AdapterError> {
    let (shape, data) = logits.try_extract_tensor::<f32>().map_err(|e| backend(engine, e))?;
    let vocab = shape.last().and_then(|&v| usize::try_from(v).ok()).unwrap_or(0);
    let start = data.len().saturating_sub(vocab);
    Ok(data.get(start..).unwrap_or_default().to_vec())
}

/// El mejor de `candidates` (o de todos, si es `None`) según `scores`.
pub(crate) fn argmax(scores: &[f32], candidates: Option<&[i64]>) -> Option<i64> {
    let score = |id: i64| usize::try_from(id).ok().and_then(|i| scores.get(i)).copied();
    let best = |ids: &mut dyn Iterator<Item = i64>| {
        ids.filter_map(|id| Some((id, score(id)?))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id)
    };
    match candidates {
        Some(ids) => best(&mut ids.iter().copied()),
        None => best(&mut (0..i64::try_from(scores.len()).unwrap_or(0))),
    }
}

/// i16 → f32 en [-1, 1].
pub(crate) fn to_f32(samples: &[i16]) -> Vec<f32> {
    samples.iter().map(|&s| f32::from(s) / 32_768.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(argmax(&[0.1, 0.9, 0.3], None), Some(1));
        assert_eq!(argmax(&[0.1, 0.9, 0.3], Some(&[0, 2, 7])), Some(2));
        assert_eq!(argmax(&[], None), None);
        assert_eq!(to_f32(&[0, -32_768, 16_384]), [0.0, -1.0, 0.5]);

        let logits = tensor("t", &[1, 2, 3], vec![1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
        assert_eq!(last_logits("t", &logits).unwrap(), [4.0, 5.0, 6.0]);
        let ints = tensor("t", &[1, 2], vec![1i64, 2]).unwrap();
        assert!(last_logits("t", &ints).is_err());
        assert!(
            matches!(session("Prueba", Path::new("/no/existe.onnx")), Err(AdapterError::Backend(m)) if m.starts_with("Prueba: /no/existe.onnx"))
        );
    }
}
