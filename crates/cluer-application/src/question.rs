//! Heurística rápida para detectar si el interlocutor hizo una pregunta
//! (dispara la sugerencia automática en modos con `auto_suggest`).

const STARTERS: &[&str] = &[
    // español
    "qué",
    "que ",
    "cómo",
    "como ",
    "cuál",
    "cual ",
    "cuándo",
    "cuánto",
    "dónde",
    "por qué",
    "puedes",
    "podrías",
    "me cuentas",
    "explica",
    "háblame",
    // inglés
    "what",
    "how",
    "why",
    "when",
    "where",
    "which",
    "who",
    "can you",
    "could you",
    "tell me",
    "walk me",
    "describe",
    "explain",
    "do you",
    "have you",
];

pub fn looks_like_question(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    if t.len() < 6 {
        return false;
    }
    if t.contains('?') || t.starts_with('¿') {
        return true;
    }
    STARTERS.iter().any(|s| t.starts_with(s))
}

#[cfg(test)]
mod tests {
    use super::looks_like_question as q;

    #[test]
    fn detects() {
        assert!(q("¿Cuál es tu mayor debilidad?"));
        assert!(q("cómo escalarías esto"));
        assert!(q("Tell me about a time you failed"));
        assert!(q("what's the pricing"));
    }

    #[test]
    fn ignores() {
        assert!(!q("Vale."));
        assert!(!q("Perfecto, seguimos con la agenda"));
    }
}
