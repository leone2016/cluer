//! Whisper (`OpenAI`) en formato ONNX de `onnx-community` (codificador + decodificador «merged» con
//! caché de claves/valores), en la CPU. Decodificación voraz, sin marcas de tiempo.
//!
//! Se usan los pesos **q4** (`MatMulNBits`): pesan menos que los uint8 de Freefall (Turbo: 760 MB
//! frente a 1,1 GB) y transcriben igual de bien.
//!
//! El idioma: si en Ajustes hay uno solo, se usa ese; si hay varios (o ninguno), Whisper elige
//! el más probable entre ellos (o entre sus 99) mirando el primer paso del decodificador.

use std::path::Path;

use cluer_domain::AdapterError;
use parakeet_rs::ort::{
    session::{Session, SessionInputValue},
    value::DynValue,
};
use serde::Deserialize;

use super::{
    mel::{FRAMES, LogMel},
    onnx::{self, argmax, last_logits, tensor},
    session::{MODEL_RATE, Recognizer},
    whisper_tokens::WhisperTokens,
};

const ENGINE: &str = "Whisper";

fn backend(e: impl std::fmt::Display) -> AdapterError {
    onnx::backend(ENGINE, e)
}

/// Lo que hace falta de `config.json`.
#[derive(Debug, Deserialize)]
struct Config {
    num_mel_bins: usize,
    decoder_layers: usize,
    decoder_attention_heads: usize,
    d_model: usize,
}

/// Tope de tokens para `samples` de audio: ~10 por segundo (y nunca más de 220, la mitad del
/// contexto). Corta los bucles en los que Whisper repite una frase sin parar.
fn max_tokens(samples: usize) -> usize {
    (10 + samples * 10 / MODEL_RATE as usize).min(220)
}

/// Idiomas (ids) entre los que elegir: los de Ajustes que Whisper conoce o, si ninguno, todos.
fn candidates(hints: &[String], tokens: &WhisperTokens) -> Result<Vec<i64>, AdapterError> {
    let all = tokens.languages()?;
    let mut chosen: Vec<i64> = hints.iter().filter_map(|h| all.get(h.as_str()).copied()).collect();
    chosen.dedup();
    if chosen.is_empty() {
        chosen = all.into_values().collect();
        chosen.sort_unstable();
    }
    Ok(chosen)
}

/// Claves y valores de la atención ya calculados.
struct Cache {
    /// `key` y `value` de cada capa, de lo que se lleva escrito.
    decoder: Vec<DynValue>,
    /// `key` y `value` de cada capa, sobre el audio: no cambian durante la frase.
    encoder: Vec<DynValue>,
}

pub(crate) struct Whisper {
    encoder: Session,
    decoder: Session,
    tokens: WhisperTokens,
    mel: LogMel,
    layers: usize,
    heads: usize,
    head_dim: usize,
    languages: Vec<i64>,
    sot: i64,
    eot: i64,
    task: [i64; 2],
}

impl Whisper {
    /// Carga el modelo (bloquea). `hints`: idiomas de Ajustes.
    pub(crate) fn load(dir: &Path, hints: &[String]) -> Result<Self, AdapterError> {
        let text = std::fs::read_to_string(dir.join("config.json")).map_err(backend)?;
        let config: Config = serde_json::from_str(&text).map_err(backend)?;
        let tokens = WhisperTokens::load(dir)?;
        let languages = candidates(hints, &tokens)?;
        Ok(Self {
            encoder: onnx::session(ENGINE, &dir.join("encoder_model_q4.onnx"))?,
            decoder: onnx::session(ENGINE, &dir.join("decoder_model_merged_q4.onnx"))?,
            mel: LogMel::new(config.num_mel_bins),
            layers: config.decoder_layers,
            heads: config.decoder_attention_heads,
            head_dim: config.d_model / config.decoder_attention_heads.max(1),
            languages,
            sot: tokens.special("<|startoftranscript|>")?,
            eot: tokens.special("<|endoftext|>")?,
            task: [tokens.special("<|transcribe|>")?, tokens.special("<|notimestamps|>")?],
            tokens,
        })
    }

    /// Un paso del decodificador: puntuaciones del siguiente token y la caché que sigue.
    fn step(
        &mut self,
        ids: &[i64],
        hidden: &DynValue,
        cache: Option<Cache>,
    ) -> Result<(Vec<f32>, Cache), AdapterError> {
        let empty = || tensor::<f32>(ENGINE, &[1, self.heads, 0, self.head_dim], vec![]);
        let (past, encoder) = match cache {
            Some(c) => (Some(c.decoder), Some(c.encoder)),
            None => (None, None),
        };
        let mut inputs: Vec<(String, SessionInputValue<'_>)> = vec![
            ("input_ids".into(), tensor(ENGINE, &[1, ids.len()], ids.to_vec())?.into()),
            ("encoder_hidden_states".into(), hidden.into()),
            ("use_cache_branch".into(), tensor(ENGINE, &[1], vec![past.is_some()])?.into()),
        ];
        let mut past = past.map(Vec::into_iter);
        for layer in 0..self.layers {
            for kind in ["key", "value"] {
                let value = past.as_mut().and_then(Iterator::next).map_or_else(empty, Ok)?;
                inputs.push((format!("past_key_values.{layer}.decoder.{kind}"), value.into()));
            }
        }
        for layer in 0..self.layers {
            for (i, kind) in ["key", "value"].into_iter().enumerate() {
                let value: SessionInputValue<'_> = match encoder.as_ref().and_then(|e| e.get(layer * 2 + i)) {
                    Some(v) => v.into(),
                    None => empty()?.into(),
                };
                inputs.push((format!("past_key_values.{layer}.encoder.{kind}"), value));
            }
        }
        let mut out = self.decoder.run(inputs).map_err(backend)?;
        let logits = last_logits(ENGINE, out.get("logits").ok_or_else(|| backend("sin logits"))?)?;
        let mut take = |name: String| out.remove(&name).ok_or_else(|| backend(format!("sin {name}")));
        let mut decoder = Vec::with_capacity(self.layers * 2);
        let mut fresh = Vec::new();
        for layer in 0..self.layers {
            for kind in ["key", "value"] {
                decoder.push(take(format!("present.{layer}.decoder.{kind}"))?);
                if encoder.is_none() {
                    fresh.push(take(format!("present.{layer}.encoder.{kind}"))?);
                }
            }
        }
        // Con caché, las salidas del codificador no se recalculan: se reutilizan las de antes.
        Ok((logits, Cache { decoder, encoder: encoder.unwrap_or(fresh) }))
    }
}

impl Recognizer for Whisper {
    fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        let features = self.mel.compute(&onnx::to_f32(samples));
        let input = tensor(ENGINE, &[1, self.mel.n_mels(), FRAMES], features)?;
        let hidden = {
            let mut encoded = self.encoder.run(vec![("input_features", input)]).map_err(backend)?;
            encoded.remove("last_hidden_state").ok_or_else(|| backend("sin last_hidden_state"))?
        };

        let language = match self.languages.as_slice() {
            [only] => *only,
            many => {
                let many = many.to_vec();
                let (scores, _) = self.step(&[self.sot], &hidden, None)?;
                argmax(&scores, Some(&many)).ok_or_else(|| backend("sin idiomas"))?
            }
        };
        let prompt = [self.sot, language, self.task[0], self.task[1]];
        let (mut scores, mut cache) = self.step(&prompt, &hidden, None)?;
        let mut text = Vec::new();
        while let Some(next) = argmax(&scores, None).filter(|&t| t < self.eot) {
            text.push(next);
            if text.len() >= max_tokens(samples.len()) {
                break;
            }
            (scores, cache) = self.step(&[next], &hidden, Some(cache))?;
        }
        Ok(self.tokens.decode(&text))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::local::{models, test_audio};

    #[test]
    fn token_budget_and_languages() {
        assert_eq!(max_tokens(0), 10);
        assert_eq!(max_tokens(16_000 * 5), 60);
        assert_eq!(max_tokens(16_000 * 60), 220);

        let map = |v: &[(&str, i64)]| v.iter().map(|&(t, i)| (t.to_owned(), i)).collect::<HashMap<_, _>>();
        let special = map(&[
            ("<|startoftranscript|>", 1),
            ("<|en|>", 2),
            ("<|es|>", 3),
            ("<|fr|>", 4),
            ("<|translate|>", 5),
        ]);
        let tokens = WhisperTokens::new(HashMap::new(), special);
        let hints = |v: &[&str]| v.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        assert_eq!(candidates(&hints(&["es"]), &tokens).unwrap(), [3]);
        assert_eq!(candidates(&hints(&["es", "xx", "es", "en"]), &tokens).unwrap(), [3, 2]);
        assert_eq!(candidates(&[], &tokens).unwrap(), [2, 3, 4]);
        assert_eq!(candidates(&hints(&["xx"]), &tokens).unwrap(), [2, 3, 4]);
    }

    #[test]
    fn missing_or_broken_models_are_errors() {
        assert!(
            matches!(Whisper::load(Path::new("/no/existe"), &[]), Err(AdapterError::Backend(m)) if m.starts_with("Whisper:"))
        );
        let dir = std::env::temp_dir().join(format!("cluer-whisper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{}").unwrap();
        assert!(Whisper::load(&dir, &[]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Con los modelos descargados en este equipo, transcribe de verdad (si no están, no hay nada que probar).
    #[test]
    fn transcribes_with_the_real_models_when_downloaded() {
        for model in [&models::WHISPER_SMALL, &models::WHISPER_TURBO] {
            let Some(dir) = models::default_dir().and_then(|r| models::locate(model, &r)) else {
                continue;
            };
            let mut one = Whisper::load(&dir, &["es".into()]).unwrap();
            assert_eq!(one.transcribe(&[]).unwrap(), "");
            let mut any = Whisper::load(&dir, &[]).unwrap();
            let heard = any.transcribe(&test_audio::speech()).unwrap().to_lowercase();
            assert!(test_audio::understood(&heard), "{}: «{heard}»", model.name);
            assert!(test_audio::understood(&one.transcribe(&test_audio::speech()).unwrap().to_lowercase()));
        }
    }
}
