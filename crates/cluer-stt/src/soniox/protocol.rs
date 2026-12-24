//! Mensajes de Soniox y conversión de tokens a eventos del dominio. Sin E/S: todo se prueba aquí.

use std::time::Duration;

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, TranscriptEvent, Utterance},
};
use serde::Deserialize;

pub(crate) const DEFAULT_URL: &str = "wss://stt-rt.soniox.com/transcribe-websocket";
pub(crate) const MODEL: &str = "stt-rt-v6";
pub(crate) const FINISH: &str = "";
pub(crate) const KEEPALIVE_MSG: &str = r#"{"type":"keepalive"}"#;

/// Silencio que cierra una frase. Soniox admite 500–3000 ms (2000 por defecto): con menos,
/// la frase final llega antes, pero corta más las pausas al pensar.
pub(crate) const ENDPOINT_DELAY_MS: u32 = 1000;

/// Marca de fin de frase (detección de pausa) y de fin de `finalize`.
const END_TOKENS: [&str; 2] = ["<end>", "<fin>"];

/// Primer mensaje de la sesión. La API key NO va aquí: va en la cabecera `Authorization`.
pub(crate) fn start_request(model: &str, language_hints: &[String], sample_rate: u32) -> String {
    serde_json::json!({
        "model": model,
        "audio_format": "pcm_s16le",
        "sample_rate": sample_rate,
        "num_channels": 1,
        "language_hints": language_hints,
        "enable_endpoint_detection": true,
        "max_endpoint_delay_ms": ENDPOINT_DELAY_MS,
    })
    .to_string()
}

#[derive(Debug, Deserialize, PartialEq)]
pub(crate) struct Token {
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) is_final: bool,
    pub(crate) start_ms: Option<u64>,
    pub(crate) end_ms: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct Response {
    #[serde(default)]
    tokens: Vec<Token>,
    #[serde(default)]
    finished: bool,
    error_code: Option<u16>,
    error_type: Option<String>,
    error_message: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) struct Parsed {
    pub(crate) tokens: Vec<Token>,
    pub(crate) finished: bool,
}

pub(crate) fn parse(text: &str) -> Result<Parsed, AdapterError> {
    let r: Response = serde_json::from_str(text)
        .map_err(|e| AdapterError::Backend(format!("respuesta de Soniox no válida: {e}")))?;
    if let Some(code) = r.error_code {
        // Un canal que no llegó a enviar audio (p. ej. nadie habló o no sonaba nada en el
        // equipo) no es un fallo: la sesión simplemente termina sin texto.
        if code == 400 && r.error_message.as_deref().is_some_and(|m| m.starts_with("No audio received")) {
            tracing::info!("Soniox cerró un canal que no envió audio");
            return Ok(Parsed { tokens: vec![], finished: true });
        }
        return Err(error_for(code, r.error_type.as_deref(), r.error_message.as_deref()));
    }
    Ok(Parsed { tokens: r.tokens, finished: r.finished })
}

/// Traduce los errores de Soniox a errores del dominio con un mensaje útil.
pub(crate) fn error_for(code: u16, kind: Option<&str>, message: Option<&str>) -> AdapterError {
    // El mensaje trae la causa concreta ("No audio received"…); el tipo solo la categoría.
    let detail = match (message, kind) {
        (Some(m), Some(k)) => format!("{m} [{k}] ({code})"),
        (Some(t), None) | (None, Some(t)) => format!("{t} ({code})"),
        (None, None) => format!("sin detalle ({code})"),
    };
    match code {
        401 => AdapterError::PermissionDenied(format!("Soniox rechazó la API key: {detail}")),
        403 => AdapterError::PermissionDenied(format!("la API key de Soniox no tiene permiso: {detail}")),
        402 => AdapterError::Backend(format!("cuenta de Soniox sin saldo: {detail}")),
        _ => AdapterError::Backend(format!("Soniox: {detail}")),
    }
}

/// Acumula tokens y emite `Partial` mientras se habla y `Final` al cerrar cada frase.
#[derive(Debug)]
pub(crate) struct Accumulator {
    channel: AudioChannel,
    text: String,
    start_ms: Option<u64>,
    end_ms: u64,
    last_partial: String,
}

impl Accumulator {
    pub(crate) fn new(channel: AudioChannel) -> Self {
        Self { channel, text: String::new(), start_ms: None, end_ms: 0, last_partial: String::new() }
    }

    pub(crate) fn push(&mut self, tokens: &[Token]) -> Vec<TranscriptEvent> {
        let mut events = vec![];
        let mut pending = String::new();
        for t in tokens {
            if !t.is_final {
                pending.push_str(&t.text);
            } else if END_TOKENS.contains(&t.text.as_str()) {
                events.extend(self.flush());
            } else {
                self.start_ms = self.start_ms.or(t.start_ms);
                self.end_ms = t.end_ms.unwrap_or(self.end_ms);
                self.text.push_str(&t.text);
            }
        }
        let partial = format!("{}{pending}", self.text).trim().to_string();
        if !partial.is_empty() && partial != self.last_partial {
            events.push(TranscriptEvent::Partial { speaker: self.channel, text: partial.clone() });
            self.last_partial = partial;
        }
        events
    }

    /// Cierra la frase en curso (fin de frase o fin de sesión).
    pub(crate) fn flush(&mut self) -> Option<TranscriptEvent> {
        let text = std::mem::take(&mut self.text).trim().to_string();
        let start = self.start_ms.take().unwrap_or(self.end_ms);
        self.last_partial.clear();
        (!text.is_empty()).then(|| {
            TranscriptEvent::Final(Utterance {
                speaker: self.channel,
                text,
                start: Duration::from_millis(start),
                end: Duration::from_millis(self.end_ms),
            })
        })
    }
}

/// PCM s16le a partir de muestras i16.
pub(crate) fn pcm_bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|s| s.to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tok(text: &str, is_final: bool, ms: Option<(u64, u64)>) -> Token {
        Token { text: text.into(), is_final, start_ms: ms.map(|m| m.0), end_ms: ms.map(|m| m.1) }
    }

    #[test]
    fn start_request_has_no_key_and_right_format() {
        let v: serde_json::Value =
            serde_json::from_str(&start_request(MODEL, &["es".into()], 16_000)).unwrap();
        assert_eq!(v["model"], MODEL);
        assert_eq!(v["audio_format"], "pcm_s16le");
        assert_eq!(v["sample_rate"], 16_000);
        assert_eq!(v["language_hints"][0], "es");
        assert_eq!(v["max_endpoint_delay_ms"], 1000);
        assert!(v.get("api_key").is_none());
    }

    #[test]
    fn parses_tokens_finished_and_errors() {
        let p = parse(r#"{"tokens":[{"text":"Hola","is_final":true,"start_ms":10,"end_ms":90,"confidence":0.9}],"final_audio_proc_ms":90,"total_audio_proc_ms":120}"#).unwrap();
        assert_eq!(p.tokens, vec![tok("Hola", true, Some((10, 90)))]);
        assert!(!p.finished);
        assert!(parse(r#"{"tokens":[],"finished":true}"#).unwrap().finished);
        let e = parse(r#"{"tokens":[],"error_code":401,"error_type":"unauthenticated","error_message":"x"}"#);
        assert!(matches!(e, Err(AdapterError::PermissionDenied(m)) if m.contains("unauthenticated")));
        assert!(matches!(parse("no es json"), Err(AdapterError::Backend(_))));
    }

    #[test]
    fn error_codes_map_to_useful_messages() {
        assert!(
            matches!(error_for(403, None, Some("m")), AdapterError::PermissionDenied(m) if m.contains("(403)"))
        );
        assert!(matches!(error_for(402, None, None), AdapterError::Backend(m) if m.contains("saldo")));
        assert!(matches!(
            error_for(400, Some("invalid_request"), Some("No audio received.")),
            AdapterError::Backend(m) if m == "Soniox: No audio received. [invalid_request] (400)"
        ));
        assert!(
            matches!(error_for(503, Some("service_unavailable"), None), AdapterError::Backend(m) if m.contains("service_unavailable"))
        );
    }

    #[test]
    fn accumulates_partials_and_finals_per_phrase() {
        let mut acc = Accumulator::new(AudioChannel::Them);
        let ev = acc.push(&[tok("Ho", true, Some((100, 200))), tok("la ", false, None)]);
        assert_eq!(ev, vec![TranscriptEvent::Partial { speaker: AudioChannel::Them, text: "Hola".into() }]);
        assert!(acc.push(&[tok("la ", false, None)]).is_empty(), "sin cambios no repite el parcial");
        let ev = acc.push(&[
            tok("la", true, Some((200, 300))),
            tok(" mundo", true, Some((300, 500))),
            tok("<end>", true, None),
            tok("Y", false, None),
        ]);
        let TranscriptEvent::Final(u) = &ev[0] else { panic!("esperaba Final: {ev:?}") };
        assert_eq!(
            (u.text.as_str(), u.start, u.end),
            ("Hola mundo", Duration::from_millis(100), Duration::from_millis(500))
        );
        assert_eq!(ev[1], TranscriptEvent::Partial { speaker: AudioChannel::Them, text: "Y".into() });
        assert!(acc.flush().is_none(), "lo no final no se publica como Final");
    }

    #[test]
    fn flush_at_session_end_and_pcm_encoding() {
        let mut acc = Accumulator::new(AudioChannel::Me);
        acc.push(&[tok("fin", true, None)]);
        assert!(matches!(acc.flush(), Some(TranscriptEvent::Final(u)) if u.text == "fin"));
        assert_eq!(pcm_bytes(&[1, -2]), vec![1, 0, 0xfe, 0xff]);
    }

    #[test]
    fn no_audio_is_a_clean_end() {
        let p = parse(
            r#"{"error_code":400,"error_type":"invalid_request","error_message":"No audio received."}"#,
        )
        .unwrap();
        assert!(p.finished && p.tokens.is_empty());
        let other = parse(
            r#"{"error_code":400,"error_type":"invalid_request","error_message":"Audio decode error."}"#,
        );
        assert!(matches!(other, Err(AdapterError::Backend(m)) if m.contains("decode")));
    }
}
