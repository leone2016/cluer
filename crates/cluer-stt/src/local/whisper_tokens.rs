//! Tokens de Whisper (formato de Hugging Face: `vocab.json` + `added_tokens.json`).
//! Solo hace falta ir de ids a texto (BPE a nivel de byte de GPT-2) y conocer los especiales.

use std::{collections::HashMap, path::Path};

use cluer_domain::AdapterError;

fn bad(file: &str, e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("Whisper: {file}: {e}"))
}

/// El alfabeto de GPT-2: cada byte se escribe como un carácter visible.
fn byte_decoder() -> HashMap<char, u8> {
    let visible = |b: u8| matches!(b, b'!'..=b'~' | 0xA1..=0xAC | 0xAE..=0xFF);
    let mut extra = 0u32;
    (0..=255u8)
        .map(|b| {
            let c = if visible(b) {
                u32::from(b)
            } else {
                extra += 1;
                255 + extra
            };
            (char::from_u32(c).unwrap_or('\u{FFFD}'), b)
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct WhisperTokens {
    /// Bytes de cada token normal, por id.
    pieces: HashMap<i64, Vec<u8>>,
    special: HashMap<String, i64>,
}

impl WhisperTokens {
    pub(crate) fn load(dir: &Path) -> Result<Self, AdapterError> {
        let read = |file: &str| -> Result<HashMap<String, i64>, AdapterError> {
            let text = std::fs::read_to_string(dir.join(file)).map_err(|e| bad(file, e))?;
            serde_json::from_str(&text).map_err(|e| bad(file, e))
        };
        Ok(Self::new(read("vocab.json")?, read("added_tokens.json")?))
    }

    /// `<|endoftext|>` está en `vocab.json`; el resto de especiales, en `added_tokens.json`.
    pub(crate) fn new(vocab: HashMap<String, i64>, mut special: HashMap<String, i64>) -> Self {
        let bytes = byte_decoder();
        let mut pieces = HashMap::with_capacity(vocab.len());
        for (token, id) in vocab {
            if token.starts_with("<|") && token.ends_with("|>") {
                special.insert(token, id);
            } else {
                pieces.insert(id, token.chars().filter_map(|c| bytes.get(&c).copied()).collect());
            }
        }
        pieces.retain(|id, _| !special.values().any(|s| s == id));
        Self { pieces, special }
    }

    /// Id de un token especial (`<|es|>`, `<|transcribe|>`…).
    pub(crate) fn special(&self, token: &str) -> Result<i64, AdapterError> {
        self.special.get(token).copied().ok_or_else(|| bad("added_tokens.json", format!("falta {token}")))
    }

    /// Tokens de idioma (`<|en|>`…`<|yue|>`): los que van entre `<|startoftranscript|>` y `<|translate|>`.
    pub(crate) fn languages(&self) -> Result<HashMap<String, i64>, AdapterError> {
        let (first, last) = (self.special("<|startoftranscript|>")?, self.special("<|translate|>")?);
        Ok(self
            .special
            .iter()
            .filter(|&(_, &id)| id > first && id < last)
            .filter_map(|(t, &id)| Some((t.strip_prefix("<|")?.strip_suffix("|>")?.to_owned(), id)))
            .collect())
    }

    /// Texto de unos ids; los especiales no se escriben.
    pub(crate) fn decode(&self, ids: &[i64]) -> String {
        let bytes: Vec<u8> = ids.iter().filter_map(|id| self.pieces.get(id)).flatten().copied().collect();
        String::from_utf8_lossy(&bytes).trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> WhisperTokens {
        let map = |v: &[(&str, i64)]| v.iter().map(|&(t, i)| (t.to_owned(), i)).collect::<HashMap<_, _>>();
        // «Ġ» es el espacio; «Ã±» son los dos bytes de la «ñ».
        let vocab = map(&[("Hola", 0), ("Ġmaña", 1), ("Ã±", 2), ("na", 3), ("<|endoftext|>", 9)]);
        let special = map(&[
            ("<|startoftranscript|>", 10),
            ("<|en|>", 11),
            ("<|es|>", 12),
            ("<|translate|>", 13),
            ("<|transcribe|>", 14),
        ]);
        WhisperTokens::new(vocab, special)
    }

    #[test]
    fn decodes_byte_level_bpe() {
        let t = tokens();
        assert_eq!(t.decode(&[0, 9, 11]), "Hola");
        // «ñ» suelta es el byte 0xF1, que solo no es UTF-8 válido.
        assert_eq!(t.decode(&[0, 1]), "Hola ma\u{FFFD}a");
        let manana = [("Ġma", 20), ("Ã±", 2), ("ana", 21)];
        let mut vocab: HashMap<String, i64> = manana.iter().map(|&(s, i)| (s.to_owned(), i)).collect();
        vocab.insert("Hola".into(), 0);
        let t2 = WhisperTokens::new(vocab, HashMap::new());
        assert_eq!(t2.decode(&[0, 20, 2, 21]), "Hola mañana");
        assert_eq!(t2.decode(&[2]), "ñ");
        assert_eq!(t2.decode(&[999]), "");
    }

    #[test]
    fn specials_and_languages() {
        let t = tokens();
        assert_eq!(t.special("<|transcribe|>").unwrap(), 14);
        assert_eq!(t.special("<|endoftext|>").unwrap(), 9, "viene de vocab.json");
        assert!(matches!(t.special("<|nada|>"), Err(AdapterError::Backend(m)) if m.contains("<|nada|>")));
        let langs = t.languages().unwrap();
        assert_eq!(langs.len(), 2);
        assert_eq!(langs["es"], 12);
        assert_eq!(byte_decoder().len(), 256);
        assert_eq!(byte_decoder()[&'Ġ'], b' ');
    }

    #[test]
    fn loads_from_a_folder() {
        let dir = std::env::temp_dir().join(format!("cluer-wtok-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(WhisperTokens::load(&dir).is_err());
        std::fs::write(dir.join("vocab.json"), r#"{"Hola": 0}"#).unwrap();
        std::fs::write(dir.join("added_tokens.json"), "no es json").unwrap();
        assert!(
            matches!(WhisperTokens::load(&dir), Err(AdapterError::Backend(m)) if m.contains("added_tokens"))
        );
        std::fs::write(dir.join("added_tokens.json"), r#"{"<|endoftext|>": 1}"#).unwrap();
        assert_eq!(WhisperTokens::load(&dir).unwrap().decode(&[0, 1]), "Hola");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
