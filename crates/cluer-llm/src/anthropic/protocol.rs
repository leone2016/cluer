//! Protocolo de la Messages API de Anthropic (`POST /v1/messages`): cuerpo de la petición
//! y lectura del streaming (SSE). Sin E/S: todo se prueba aquí.

use base64::{Engine, engine::general_purpose::STANDARD};
use cluer_domain::{
    AdapterError,
    model::{ImageFormat, Screenshot},
    ports::{ChatRole, LlmRequest},
};
use serde_json::{Value, json};

use crate::compat::protocol::{Decode, Event, merge, split_lines};

/// Con razonamiento adaptativo, lo que piensa el modelo cuenta dentro de `max_tokens`:
/// con el límite corto de la app (1024) podría quedarse sin respuesta. Solo se cobra lo generado.
pub(crate) const MIN_MAX_TOKENS: u32 = 4096;

/// Beta de la API que activa `fallbacks` (otro modelo responde si el elegido se niega).
pub(crate) const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Modelos que aceptan `fallbacks: "default"`. En el resto la petición daría 400.
const WITH_FALLBACK: [&str; 5] =
    ["claude-fable-5-2", "claude-fable-5-1", "claude-opus-5-5", "claude-opus-5", "claude-sonnet-5-5"];

pub(crate) fn has_fallback(model: &str) -> bool {
    WITH_FALLBACK.contains(&model)
}

fn image(shot: &Screenshot) -> Value {
    let mime = match shot.format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
    };
    json!({
        "type": "image",
        "source": { "type": "base64", "media_type": mime, "data": STANDARD.encode(&shot.bytes) },
    })
}

/// `extra`: campos para responder rápido (esfuerzo bajo, `fallbacks`); se quitan si el modelo los rechaza.
pub(crate) fn request_body(model: &str, req: &LlmRequest, extra: Option<&Value>) -> Value {
    // Las imágenes van antes del texto, como recomienda Anthropic.
    let mut user: Vec<Value> = req.images.iter().map(image).collect();
    user.push(json!({ "type": "text", "text": req.user }));
    // La API rechaza mensajes vacíos (p. ej. una respuesta cortada antes del primer token).
    let mut messages: Vec<Value> = req
        .history
        .iter()
        .filter(|m| !m.text.trim().is_empty())
        .map(|m| {
            let role = match m.role {
                ChatRole::User => "user",
                ChatRole::Assistant => "assistant",
            };
            json!({ "role": role, "content": m.text })
        })
        .collect();
    messages.push(json!({ "role": "user", "content": user }));
    let mut body = json!({
        "model": model,
        "max_tokens": req.max_tokens.max(MIN_MAX_TOKENS),
        "stream": true,
        "messages": messages,
    });
    if !req.system.trim().is_empty()
        && let Value::Object(obj) = &mut body
    {
        obj.insert("system".into(), json!(req.system));
    }
    merge(&mut body, extra);
    body
}

/// Campos del modo rápido para `model`.
pub(crate) fn fast_fields(model: &str) -> Value {
    let mut fast = json!({ "output_config": { "effort": "low" } });
    if has_fallback(model) {
        merge(&mut fast, Some(&json!({ "fallbacks": "default" })));
    }
    fast
}

/// Streaming de Anthropic: líneas `event: …` (se ignoran) y `data: {"type": …}`.
#[derive(Debug, Default)]
pub(crate) struct AnthropicDecoder {
    buf: Vec<u8>,
}

impl Decode for AnthropicDecoder {
    fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
        split_lines(&mut self.buf, bytes, parse_line)
    }
}

fn str_at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(v, |v, k| v.get(*k))?.as_str()
}

fn parse_line(line: &str) -> Option<Event> {
    let data = line.strip_prefix("data:")?.trim();
    let v: Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(e) => return Some(Event::Error(AdapterError::Backend(format!("respuesta no válida: {e}")))),
    };
    match str_at(&v, &["type"])? {
        // Los bloques de razonamiento (`thinking_delta`) no se muestran.
        "content_block_delta" if str_at(&v, &["delta", "type"]) == Some("text_delta") => {
            str_at(&v, &["delta", "text"]).filter(|t| !t.is_empty()).map(|t| Event::Text(t.to_owned()))
        }
        "message_delta" if str_at(&v, &["delta", "stop_reason"]) == Some("refusal") => {
            Some(Event::Error(AdapterError::Backend("Claude no quiso responder a esta petición".into())))
        }
        "message_stop" => Some(Event::Done),
        "error" => Some(Event::Error(AdapterError::Backend(
            str_at(&v, &["error", "message"]).unwrap_or("error sin detalle").to_owned(),
        ))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use cluer_domain::ports::ChatMessage;

    use super::*;

    fn req(images: usize) -> LlmRequest {
        let shot = Screenshot {
            format: ImageFormat::Png,
            width: 1,
            height: 1,
            bytes: vec![1, 2, 3],
            taken_at: SystemTime::now(),
        };
        LlmRequest {
            system: "sys".into(),
            history: vec![],
            user: "hola".into(),
            images: vec![shot; images],
            max_tokens: 1024,
        }
    }

    #[test]
    fn body_has_system_images_first_and_room_to_think() {
        let b = request_body("claude-x", &req(1), None);
        assert_eq!(b["model"], "claude-x");
        assert_eq!(b["stream"], true);
        assert_eq!(b["system"], "sys");
        assert_eq!(b["max_tokens"], 4096);
        let content = &b["messages"][0]["content"];
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(content[0]["source"]["data"], "AQID");
        assert_eq!(content[1]["text"], "hola");
        assert!(b.get("temperature").is_none(), "la versión de la API rechaza `temperature`");

        let mut big = req(0);
        big.max_tokens = 9000;
        big.system = "  ".into();
        big.images = vec![req(1).images.remove(0)];
        big.images[0].format = ImageFormat::Jpeg;
        let b = request_body("m", &big, Some(&json!({ "output_config": { "effort": "low" } })));
        assert_eq!(b["max_tokens"], 9000);
        assert!(b.get("system").is_none());
        assert_eq!(b["messages"][0]["content"][0]["source"]["media_type"], "image/jpeg");
        assert_eq!(b["output_config"]["effort"], "low");
    }

    #[test]
    fn history_skips_empty_messages() {
        let mut r = req(0);
        r.history = vec![
            ChatMessage { role: ChatRole::User, text: "resuelve".into() },
            ChatMessage { role: ChatRole::Assistant, text: " ".into() },
            ChatMessage { role: ChatRole::Assistant, text: "listo".into() },
        ];
        let b = request_body("m", &r, None);
        let roles: Vec<&str> =
            b["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["user", "assistant", "user"]);
        assert_eq!(b["messages"][1]["content"], "listo");
    }

    #[test]
    fn fallback_only_where_the_model_accepts_it() {
        assert!(has_fallback("claude-opus-5-5"));
        assert!(!has_fallback("claude-haiku-5-5"));
        assert_eq!(fast_fields("claude-opus-5-5")["fallbacks"], "default");
        let haiku = fast_fields("claude-haiku-4-5");
        assert_eq!((haiku["output_config"]["effort"].as_str(), haiku.get("fallbacks")), (Some("low"), None));
    }

    #[test]
    fn decodes_text_and_ignores_thinking_and_pings() {
        let mut d = AnthropicDecoder::default();
        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{}}\n\n\
                   event: ping\ndata: {\"type\":\"ping\"}\n\n\
                   data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"x\"}}\n\
                   data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Ho\"}}\n\
                   data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"\"}}\n\
                   data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"la\"}}\n\
                   data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"}}\n\
                   data: {\"type\":\"message_stop\"}\n";
        let (head, tail) = sse.as_bytes().split_at(140);
        let mut evs = d.push(head);
        evs.extend(d.push(tail));
        assert!(matches!(&evs[..], [Event::Text(x), Event::Text(y), Event::Done] if x == "Ho" && y == "la"));
    }

    #[test]
    fn errors_and_refusals_are_reported() {
        let mut d = AnthropicDecoder::default();
        let evs = d.push(
            b"data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}\n\
              data: {\"type\":\"error\"}\n\
              data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n\
              data: {roto\n\
              data: {\"sin\":\"tipo\"}\n",
        );
        assert_eq!(evs.len(), 4);
        assert!(matches!(&evs[0], Event::Error(AdapterError::Backend(m)) if m == "Overloaded"));
        assert!(matches!(&evs[1], Event::Error(AdapterError::Backend(m)) if m.contains("sin detalle")));
        assert!(matches!(&evs[2], Event::Error(AdapterError::Backend(m)) if m.contains("no quiso")));
        assert!(matches!(&evs[3], Event::Error(AdapterError::Backend(m)) if m.contains("no válida")));
    }
}
