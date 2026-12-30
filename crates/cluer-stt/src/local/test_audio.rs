//! Una frase de verdad para probar los modelos descargados: «Esto es una prueba de transcripción
//! local con Parakeet. ¿Qué tal funciona?» (voz del sistema de macOS, 5,5 s, 16 kHz, PCM s16le).

pub(crate) fn speech() -> Vec<i16> {
    include_bytes!("../../testdata/frase-es.pcm")
        .chunks_exact(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect()
}

/// Si un modelo entendió la frase (varían en puntuación y en cómo escriben «Parakeet»).
pub(crate) fn understood(text: &str) -> bool {
    ["prueba", "transcrip", "local", "funciona"].iter().all(|w| text.contains(w))
}
