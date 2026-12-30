//! Canary 180M Flash (NVIDIA) en formato onnx-asr, en la CPU: preprocesado `NeMo` (`nemo128.onnx`),
//! codificador y decodificador autorregresivo voraz. Adaptado de `transcribe-rs` (MIT).
//!
//! Canary no detecta el idioma: hay que decírselo. Se usa el primero de Ajustes que conoce
//! (inglés, alemán, español o francés); si no hay ninguno, el del sistema y, si tampoco, inglés.

use std::{collections::HashMap, path::Path};

use cluer_domain::AdapterError;
use parakeet_rs::ort::{
    session::{Session, SessionInputValue},
    value::ValueType,
};

use super::{
    onnx::{self, argmax, last_logits, tensor},
    session::{MODEL_RATE, Recognizer},
};

const ENGINE: &str = "Canary";

/// Idiomas que entiende Canary Flash.
pub(crate) const LANGUAGES: [&str; 4] = ["en", "de", "es", "fr"];

fn backend(e: impl std::fmt::Display) -> AdapterError {
    onnx::backend(ENGINE, e)
}

/// El idioma a usar: el primero de `hints` que Canary conoce; si no, el del sistema (`LANG`,
/// p. ej. `es_ES.UTF-8`); si tampoco, inglés.
pub(crate) fn pick_language(hints: &[String], system: Option<&str>) -> &'static str {
    let known =
        |code: &str| LANGUAGES.iter().find(|&&l| code.get(..2).is_some_and(|c| c.eq_ignore_ascii_case(l)));
    hints.iter().find_map(|h| known(h)).or_else(|| system.and_then(known)).copied().unwrap_or("en")
}

/// `vocab.txt`: una línea por token, «token id».
fn parse_vocab(text: &str) -> Result<HashMap<i64, String>, AdapterError> {
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let (token, id) =
                line.trim_end().rsplit_once(' ').ok_or_else(|| backend(format!("vocab.txt: «{line}»")))?;
            Ok((id.parse().map_err(|e| backend(format!("vocab.txt: «{line}»: {e}")))?, token.to_owned()))
        })
        .collect()
}

/// Ids del vocabulario por token. Hay tokens repetidos («▁», uno por idioma): gana el de id más
/// alto, como en `onnx-asr`.
fn ids_of(vocab: &HashMap<i64, String>) -> HashMap<&str, i64> {
    let mut sorted: Vec<_> = vocab.iter().collect();
    sorted.sort_unstable_by_key(|&(&id, _)| id);
    sorted.into_iter().map(|(&id, t)| (t.as_str(), id)).collect()
}

/// Comienzo de la petición (la de `onnx-asr`): un espacio y transcribir `language` a `language`,
/// con puntuación y mayúsculas.
fn prompt(vocab: &HashMap<i64, String>, language: &str) -> Result<Vec<i64>, AdapterError> {
    let ids = ids_of(vocab);
    let lang = format!("<|{language}|>");
    [
        "\u{2581}",
        "<|startofcontext|>",
        "<|startoftranscript|>",
        "<|emo:undefined|>",
        &lang,
        &lang,
        "<|pnc|>",
        "<|noitn|>",
        "<|notimestamp|>",
        "<|nodiarize|>",
    ]
    .iter()
    .map(|t| ids.get(t).copied().ok_or_else(|| backend(format!("vocab.txt sin {t}"))))
    .collect()
}

/// Texto de unos ids: sin los especiales (`<|…|>`) y con «▁» como espacio.
fn decode(vocab: &HashMap<i64, String>, ids: &[i64]) -> String {
    let text: String = ids
        .iter()
        .filter_map(|id| vocab.get(id))
        .filter(|t| !t.starts_with("<|"))
        .map(|t| t.replace('\u{2581}', " "))
        .collect();
    text.trim().to_owned()
}

/// Tope de tokens para `samples` de audio (~10 por segundo; corta bucles).
fn max_tokens(samples: usize) -> usize {
    (10 + samples * 10 / MODEL_RATE as usize).min(500)
}

pub(crate) struct Canary {
    preprocessor: Session,
    encoder: Session,
    decoder: Session,
    vocab: HashMap<i64, String>,
    prompt: Vec<i64>,
    eos: i64,
    /// Forma de la memoria del decodificador: capas y tamaño.
    mems: (usize, usize),
}

impl Canary {
    /// Carga el modelo (bloquea). `hints`: idiomas de Ajustes.
    pub(crate) fn load(dir: &Path, hints: &[String]) -> Result<Self, AdapterError> {
        let text = std::fs::read_to_string(dir.join("vocab.txt")).map_err(backend)?;
        let vocab = parse_vocab(&text)?;
        let system = std::env::var("LANG").ok();
        let prompt = prompt(&vocab, pick_language(hints, system.as_deref()))?;
        let eos = ids_of(&vocab)
            .get("<|endoftext|>")
            .copied()
            .ok_or_else(|| backend("vocab.txt sin <|endoftext|>"))?;
        let decoder = onnx::session(ENGINE, &dir.join("decoder-model.mix.onnx"))?;
        let mems = mems_shape(&decoder)?;
        Ok(Self {
            preprocessor: onnx::session(ENGINE, &dir.join("nemo128.onnx"))?,
            encoder: onnx::session(ENGINE, &dir.join("encoder-model.mix.onnx"))?,
            decoder,
            vocab,
            prompt,
            eos,
            mems,
        })
    }
}

/// Capas y tamaño de `decoder_mems` (`[capas, lote, pasos, tamaño]`).
fn mems_shape(decoder: &Session) -> Result<(usize, usize), AdapterError> {
    let input = decoder
        .inputs()
        .iter()
        .find(|i| i.name() == "decoder_mems")
        .ok_or_else(|| backend("sin decoder_mems"))?;
    if let ValueType::Tensor { shape, .. } = input.dtype()
        && let [layers, _, _, size] = shape[..]
        && let (Ok(layers), Ok(size)) = (usize::try_from(layers), usize::try_from(size))
    {
        return Ok((layers, size));
    }
    Err(backend("decoder_mems con una forma inesperada"))
}

impl Recognizer for Canary {
    fn transcribe(&mut self, samples: &[i16]) -> Result<String, AdapterError> {
        if samples.is_empty() {
            return Ok(String::new());
        }
        let n = samples.len();
        let waves = tensor(ENGINE, &[1, n], onnx::to_f32(samples))?;
        let lens = tensor(ENGINE, &[1], vec![i64::try_from(n).unwrap_or(i64::MAX)])?;
        let mut pre =
            self.preprocessor.run(vec![("waveforms", waves), ("waveforms_lens", lens)]).map_err(backend)?;
        let mut take = |name: &str| pre.remove(name).ok_or_else(|| backend(format!("sin {name}")));
        let (features, lengths) = (take("features")?, take("features_lens")?);
        let mut enc =
            self.encoder.run(vec![("audio_signal", features), ("length", lengths)]).map_err(backend)?;
        let mut take = |name: &str| enc.remove(name).ok_or_else(|| backend(format!("sin {name}")));
        let (embeddings, mask) = (take("encoder_embeddings")?, take("encoder_mask")?);

        let mut mems = tensor::<f32>(ENGINE, &[self.mems.0, 1, 0, self.mems.1], vec![])?;
        let mut ids = self.prompt.clone();
        let mut input = ids.clone();
        let budget = self.prompt.len() + max_tokens(n);
        while ids.len() < budget {
            let step = tensor(ENGINE, &[1, input.len()], input)?;
            let inputs: Vec<(&str, SessionInputValue<'_>)> = vec![
                ("input_ids", step.into()),
                ("encoder_embeddings", (&embeddings).into()),
                ("encoder_mask", (&mask).into()),
                ("decoder_mems", mems.into()),
            ];
            let mut out = self.decoder.run(inputs).map_err(backend)?;
            let scores = last_logits(ENGINE, out.get("logits").ok_or_else(|| backend("sin logits"))?)?;
            let Some(next) = argmax(&scores, None).filter(|&t| t != self.eos) else {
                break;
            };
            ids.push(next);
            input = vec![next];
            mems = out.remove("decoder_hidden_states").ok_or_else(|| backend("sin decoder_hidden_states"))?;
        }
        Ok(decode(&self.vocab, ids.get(self.prompt.len()..).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::{models, test_audio};

    const VOCAB: &str = "<unk> 0\n▁ 1\n▁ 2\n<|endoftext|> 3\n<|startofcontext|> 4\n<|startoftranscript|> 5\n<|emo:undefined|> 6\n\
        <|es|> 7\n<|pnc|> 8\n<|noitn|> 9\n<|notimestamp|> 10\n<|nodiarize|> 11\n▁Hola 12\n, 13\n▁mundo 14\n\n";

    #[test]
    fn languages() {
        let h = |v: &[&str]| v.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        assert_eq!(pick_language(&h(&["it", "es", "en"]), None), "es");
        assert_eq!(pick_language(&h(&["it"]), Some("fr_FR.UTF-8")), "fr");
        assert_eq!(pick_language(&[], Some("DE")), "de");
        assert_eq!(pick_language(&[], Some("C")), "en");
        assert_eq!(pick_language(&[], None), "en");
    }

    #[test]
    fn vocabulary_prompt_and_text() {
        let vocab = parse_vocab(VOCAB).unwrap();
        assert_eq!(vocab.len(), 15);
        assert_eq!(prompt(&vocab, "es").unwrap(), [2, 4, 5, 6, 7, 7, 8, 9, 10, 11], "el último «▁»");
        assert!(matches!(prompt(&vocab, "en"), Err(AdapterError::Backend(m)) if m.contains("<|en|>")));
        assert_eq!(decode(&vocab, &[12, 13, 14, 3, 99]), "Hola, mundo");
        assert!(parse_vocab("sin_id\n").is_err());
        assert!(parse_vocab("tok x\n").is_err());
        assert_eq!(max_tokens(16_000), 20);
        assert_eq!(max_tokens(16_000 * 100), 500);
    }

    #[test]
    fn missing_models_are_errors() {
        assert!(
            matches!(Canary::load(Path::new("/no/existe"), &[]), Err(AdapterError::Backend(m)) if m.starts_with("Canary:"))
        );
        let dir = std::env::temp_dir().join(format!("cluer-canary-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("vocab.txt"), "<|endoftext|> 3\n").unwrap();
        assert!(Canary::load(&dir, &[]).is_err(), "faltan tokens de la petición");
        std::fs::write(dir.join("vocab.txt"), VOCAB.replace("<|es|>", "<|en|>")).unwrap();
        assert!(
            matches!(Canary::load(&dir, &[]), Err(AdapterError::Backend(m)) if m.contains("decoder-model"))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Con el modelo descargado en este equipo, transcribe de verdad (si no está, no hay nada que probar).
    #[test]
    fn transcribes_with_the_real_model_when_downloaded() {
        let Some(dir) = models::default_dir().and_then(|r| models::locate(&models::CANARY_FLASH, &r)) else {
            return;
        };
        let mut model = Canary::load(&dir, &["es".into()]).unwrap();
        assert_eq!(model.transcribe(&[]).unwrap(), "");
        let heard = model.transcribe(&test_audio::speech()).unwrap().to_lowercase();
        assert!(test_audio::understood(&heard), "«{heard}»");
    }
}
