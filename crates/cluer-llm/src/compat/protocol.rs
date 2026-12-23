//! Protocolo de chat compatible: cuerpo de la petición, lectura del streaming (SSE) y errores.
//! Sin E/S: todo se prueba aquí.

use base64::{Engine, engine::general_purpose::STANDARD};
use cluer_domain::{
    AdapterError,
    model::{ImageFormat, Screenshot},
    ports::{ChatRole, LlmRequest},
};
use serde::Deserialize;
use serde_json::{Value, json};

fn data_url(shot: &Screenshot) -> String {
    let mime = match shot.format {
        ImageFormat::Png => "image/png",
        ImageFormat::Jpeg => "image/jpeg",
    };
    format!("data:{mime};base64,{}", STANDARD.encode(&shot.bytes))
}

/// `extra`: campos propios del proveedor que se añaden al cuerpo (p. ej. desactivar el razonamiento).
pub(crate) fn request_body(model: &str, req: &LlmRequest, extra: Option<&Value>) -> Value {
    let mut user = vec![json!({ "type": "text", "text": req.user })];
    user.extend(
        req.images.iter().map(|s| json!({ "type": "image_url", "image_url": { "url": data_url(s) } })),
    );
    let mut messages = vec![json!({ "role": "system", "content": req.system })];
    messages.extend(req.history.iter().map(|m| {
        let role = match m.role {
            ChatRole::User => "user",
            ChatRole::Assistant => "assistant",
        };
        json!({ "role": role, "content": m.text })
    }));
    messages.push(json!({ "role": "user", "content": user }));
    let mut body = json!({
        "model": model,
        "stream": true,
        "max_tokens": req.max_tokens,
        "messages": messages,
    });
    if let (Some(Value::Object(extra)), Value::Object(body)) = (extra, &mut body) {
        body.extend(extra.clone());
    }
    body
}

/// Lo que puede traer cada evento del streaming.
#[derive(Debug)]
pub(crate) enum Event {
    Text(String),
    Done,
    Error(AdapterError),
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    error: Option<ApiError>,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default)]
    delta: Delta,
}

#[derive(Deserialize, Default)]
struct Delta {
    content: Option<String>,
}

#[derive(Deserialize)]
struct ApiError {
    message: Option<String>,
}

/// Junta los bytes que llegan por la red y devuelve eventos completos (líneas `data: …`).
#[derive(Debug, Default)]
pub(crate) struct SseDecoder {
    buf: Vec<u8>,
}

impl SseDecoder {
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.buf.extend_from_slice(bytes);
        let mut events = vec![];
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            if let Some(ev) = parse_line(line.trim()) {
                events.push(ev);
            }
        }
        events
    }
}

fn parse_line(line: &str) -> Option<Event> {
    // Líneas vacías y comentarios (`: OPENROUTER PROCESSING`) no traen datos.
    let data = line.strip_prefix("data:")?.trim();
    if data == "[DONE]" {
        return Some(Event::Done);
    }
    match serde_json::from_str::<Chunk>(data) {
        Ok(Chunk { error: Some(e), .. }) => {
            Some(Event::Error(AdapterError::Backend(e.message.unwrap_or_else(|| "error sin detalle".into()))))
        }
        Ok(chunk) => {
            let text: String = chunk.choices.into_iter().filter_map(|c| c.delta.content).collect();
            (!text.is_empty()).then_some(Event::Text(text))
        }
        Err(e) => Some(Event::Error(AdapterError::Backend(format!("respuesta no válida: {e}")))),
    }
}

/// Error HTTP antes del streaming. Gemini devuelve `[{"error":…}]`; el resto, `{"error":…}`.
pub(crate) fn http_error(provider: &str, status: u16, body: &str) -> AdapterError {
    let parsed: Option<Value> = serde_json::from_str(body).ok();
    let obj = parsed.as_ref().map(|v| v.get(0).unwrap_or(v));
    let message = obj
        .and_then(|v| v.get("error"))
        .and_then(|e| e.get("message").and_then(Value::as_str).or_else(|| e.as_str()))
        .map_or_else(|| body.chars().take(200).collect(), str::to_string);
    let detail = format!("{provider} ({status}): {message}");
    match status {
        401 | 403 => AdapterError::PermissionDenied(format!("API key rechazada. {detail}")),
        402 => AdapterError::Backend(format!("sin saldo. {detail}")),
        429 => AdapterError::Backend(format!("demasiadas peticiones o cuota agotada. {detail}")),
        _ => AdapterError::Backend(detail),
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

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
            max_tokens: 99,
        }
    }

    #[test]
    fn body_has_system_user_text_and_images() {
        let b = request_body("m1", &req(1), None);
        assert_eq!(b["model"], "m1");
        assert_eq!(b["stream"], true);
        assert_eq!(b["max_tokens"], 99);
        assert_eq!(b["messages"][0]["content"], "sys");
        assert_eq!(b["messages"][1]["content"][0]["text"], "hola");
        assert_eq!(b["messages"][1]["content"][1]["image_url"]["url"], "data:image/png;base64,AQID");
        assert_eq!(request_body("m", &req(0), None)["messages"][1]["content"].as_array().unwrap().len(), 1);
        let mut jpeg = req(1);
        jpeg.images[0].format = ImageFormat::Jpeg;
        assert!(request_body("m", &jpeg, None).to_string().contains("image/jpeg"));
        let fast = json!({ "thinking": { "type": "disabled" }, "max_tokens": 5 });
        let b = request_body("m", &req(0), Some(&fast));
        assert_eq!(b["thinking"]["type"], "disabled");
        assert_eq!(b["max_tokens"], 5, "el proveedor puede ajustar campos");
    }

    #[test]
    fn decodes_split_chunks_comments_and_done() {
        let mut d = SseDecoder::default();
        assert!(
            d.push(b": OPENROUTER PROCESSING\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"Ho").is_empty()
        );
        let evs = d.push("la ñ\"}}]}\n\ndata: {\"choices\":[{\"delta\":{}}]}\ndata: [DONE]\n".as_bytes());
        assert!(matches!(&evs[..], [Event::Text(t), Event::Done] if t == "Hola ñ"));
        // Un carácter UTF-8 partido entre dos trozos de red no se rompe.
        let bytes = "data: {\"choices\":[{\"delta\":{\"content\":\"é\"}}]}\n".as_bytes();
        let (a, b) = bytes.split_at(bytes.len() - 6);
        assert!(d.push(a).is_empty());
        assert!(matches!(&d.push(b)[..], [Event::Text(t)] if t == "é"));
    }

    #[test]
    fn stream_errors_are_reported() {
        let mut d = SseDecoder::default();
        let evs = d.push(
            b"data: {\"error\":{\"message\":\"modelo no existe\"}}\ndata: {\"error\":{}}\ndata: {roto\n",
        );
        assert!(matches!(&evs[0], Event::Error(AdapterError::Backend(m)) if m == "modelo no existe"));
        assert!(matches!(&evs[1], Event::Error(AdapterError::Backend(m)) if m.contains("sin detalle")));
        assert!(matches!(&evs[2], Event::Error(AdapterError::Backend(m)) if m.contains("no válida")));
    }

    #[test]
    fn http_errors_are_translated() {
        let gemini = r#"[{"error":{"code":400,"message":"API key not valid","status":"INVALID_ARGUMENT"}}]"#;
        assert!(
            matches!(http_error("gemini", 401, gemini), AdapterError::PermissionDenied(m) if m.contains("API key not valid"))
        );
        assert!(
            matches!(http_error("x", 402, r#"{"error":{"message":"Insufficient Balance"}}"#), AdapterError::Backend(m) if m.contains("saldo"))
        );
        assert!(
            matches!(http_error("x", 429, r#"{"error":"slow down"}"#), AdapterError::Backend(m) if m.contains("slow down"))
        );
        assert!(
            matches!(http_error("x", 500, "<html>boom</html>"), AdapterError::Backend(m) if m.contains("<html>boom"))
        );
    }

    #[test]
    fn history_goes_between_system_and_new_question() {
        let mut r = req(0);
        r.history = vec![
            cluer_domain::ports::ChatMessage { role: ChatRole::User, text: "resuelve".into() },
            cluer_domain::ports::ChatMessage { role: ChatRole::Assistant, text: "listo".into() },
        ];
        let body = request_body("m", &r, None);
        let roles: Vec<&str> =
            body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(body["messages"][2]["content"], "listo");
    }
}
