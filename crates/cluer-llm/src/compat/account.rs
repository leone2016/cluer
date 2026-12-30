//! Lista de modelos y estado de la cuenta de cada proveedor compatible.
//! Los formatos cambian por proveedor; aquí se leen y se convierten a texto para la UI.

use cluer_domain::{
    AdapterError,
    model::Secret,
    ports::{AccountInfo, ModelInfo},
};
use serde_json::Value;

use super::protocol::http_error;

/// Dónde está la lista de modelos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelsApi {
    /// `GET {base}/models` → `data[].id` (`DeepSeek`, `OpenRouter`, Ollama…).
    OpenAi,
    /// Igual que `OpenAi`, pero quitando los modelos que no son de chat (voz, imagen, embeddings…).
    OpenAiChat,
    /// API propia de Ollama: `GET {url}` (`/api/tags`), con capacidades de cada modelo local.
    Ollama { url: String },
    /// API propia de Google: `GET {url}` con cabecera `x-goog-api-key`.
    Gemini { url: String },
}

/// Cómo consultar saldo o consumo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountApi {
    None,
    /// `GET {base}/user/balance`.
    DeepSeek,
    /// `GET {base}/key`: consumo y límite de la clave.
    OpenRouter,
}

/// Cómo va la clave en la petición.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Auth {
    Bearer,
    GoogleKey,
    /// `x-api-key` + `anthropic-version`.
    Anthropic,
}

pub(crate) async fn get_json(
    provider: &str,
    url: &str,
    key: Option<&Secret>,
    auth: Auth,
) -> Result<Value, AdapterError> {
    let mut req = reqwest::Client::builder()
        .build()
        .map_err(|e| AdapterError::Backend(format!("{provider}: no se pudo preparar HTTPS: {e}")))?
        .get(url);
    if let Some(key) = key {
        req = match auth {
            Auth::Bearer => req.bearer_auth(key.expose()),
            Auth::GoogleKey => req.header("x-goog-api-key", key.expose()),
            Auth::Anthropic => req.header("x-api-key", key.expose()),
        };
    }
    if matches!(auth, Auth::Anthropic) {
        req = req.header("anthropic-version", crate::anthropic::API_VERSION);
    }
    let resp = req.send().await.map_err(|e| send_error(provider, url, &e))?;
    let status = resp.status();
    let body = resp.text().await.map_err(|e| AdapterError::Backend(format!("{provider}: {e}")))?;
    if !status.is_success() {
        return Err(http_error(provider, status.as_u16(), &body));
    }
    serde_json::from_str(&body)
        .map_err(|e| AdapterError::Backend(format!("{provider}: respuesta no válida: {e}")))
}

/// Error al enviar. Si no hay nada escuchando (p. ej. Ollama cerrado), se dice claramente.
pub(crate) fn send_error(provider: &str, url: &str, e: &reqwest::Error) -> AdapterError {
    if e.is_connect() {
        AdapterError::Backend(connect_message(provider, url))
    } else {
        AdapterError::Backend(format!("{provider}: {e}"))
    }
}

fn connect_message(provider: &str, url: &str) -> String {
    let host = url.split('/').take(3).collect::<Vec<_>>().join("/");
    format!("{provider}: no se pudo conectar con {host}. ¿Está abierto?")
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn sorted(mut models: Vec<ModelInfo>) -> Vec<ModelInfo> {
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
}

/// `{"data": [{"id": "...", "name": "..."}]}`.
pub(crate) fn openai_models(v: &Value) -> Vec<ModelInfo> {
    data_models(v, "name")
}

/// `{"data": [{"id": "...", "display_name": "..."}]}` (Anthropic).
pub(crate) fn anthropic_models(v: &Value) -> Vec<ModelInfo> {
    data_models(v, "display_name")
}

/// Partes del id de los modelos de `OpenAI` que no sirven para chatear.
const NOT_CHAT: [&str; 11] = [
    "embedding",
    "tts",
    "whisper",
    "dall-e",
    "moderation",
    "transcribe",
    "realtime",
    "audio",
    "image",
    "search",
    "davinci",
];

/// Lista de `OpenAI` sin los modelos que no son de chat.
pub(crate) fn openai_chat_models(v: &Value) -> Vec<ModelInfo> {
    let mut list = openai_models(v);
    list.retain(|m| !NOT_CHAT.iter().any(|x| m.id.contains(x)));
    list
}

fn data_models(v: &Value, name_key: &str) -> Vec<ModelInfo> {
    let list = v.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
    sorted(
        list.iter().filter_map(|m| Some(ModelInfo { id: text(m, "id")?, name: text(m, name_key) })).collect(),
    )
}

/// `{"models": [{"name": "models/gemini-x", "displayName": "...", "supportedGenerationMethods": [...]}]}`.
/// Solo los que sirven para chat.
pub(crate) fn gemini_models(v: &Value) -> Vec<ModelInfo> {
    let list = v.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
    sorted(
        list.iter()
            .filter(|m| {
                m.get("supportedGenerationMethods")
                    .and_then(Value::as_array)
                    .is_some_and(|ms| ms.iter().any(|x| x.as_str() == Some("generateContent")))
            })
            .filter_map(|m| {
                let name = text(m, "name")?;
                let id = name.strip_prefix("models/").unwrap_or(&name).to_owned();
                Some(ModelInfo { id, name: text(m, "displayName") })
            })
            .collect(),
    )
}

fn has(list: Option<&Vec<Value>>, cap: &str) -> bool {
    list.is_some_and(|l| l.iter().any(|c| c.as_str() == Some(cap)))
}

/// `{"models": [{"name": "llama3.2:latest", "capabilities": ["completion"], "details": {...}}]}`.
/// Solo los que sirven para chatear (sin embeddings); en el nombre, tamaño y si ve imágenes.
pub(crate) fn ollama_models(v: &Value) -> Vec<ModelInfo> {
    let list = v.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
    sorted(
        list.iter()
            .filter_map(|m| {
                let id = text(m, "name")?;
                let caps = m.get("capabilities").and_then(Value::as_array);
                let chat = if caps.is_some() { has(caps, "completion") } else { !id.contains("embed") };
                if !chat {
                    return None;
                }
                let details = m.get("details").cloned().unwrap_or_default();
                let mut parts: Vec<String> = ["parameter_size", "quantization_level"]
                    .iter()
                    .filter_map(|k| text(&details, k))
                    .collect();
                parts.push(if has(caps, "vision") { "ve la pantalla".into() } else { "solo texto".into() });
                if has(caps, "thinking") {
                    parts.push("razona".into());
                }
                Some(ModelInfo { id, name: Some(parts.join(" · ")) })
            })
            .collect(),
    )
}

/// `{"is_available": true, "balance_infos": [{"currency": "USD", "total_balance": "4.20", ...}]}`.
pub(crate) fn deepseek_account(v: &Value) -> AccountInfo {
    let mut lines: Vec<String> = v
        .get("balance_infos")
        .and_then(Value::as_array)
        .map(|infos| {
            infos
                .iter()
                .map(|b| {
                    let cur = text(b, "currency").unwrap_or_default();
                    let total = text(b, "total_balance").unwrap_or_else(|| "?".into());
                    let granted = text(b, "granted_balance").unwrap_or_else(|| "0".into());
                    let topped = text(b, "topped_up_balance").unwrap_or_else(|| "0".into());
                    format!("Saldo: {cur} {total} (recargado {topped}, regalado {granted})")
                })
                .collect()
        })
        .unwrap_or_default();
    if lines.is_empty() {
        lines.push("Sin datos de saldo.".into());
    }
    if v.get("is_available").and_then(Value::as_bool) == Some(false) {
        lines.push("⚠ El saldo no alcanza para usar la API: recarga en platform.deepseek.com.".into());
    }
    AccountInfo { lines }
}

fn usd(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_f64).map(|x| format!("USD {x:.2}"))
}

/// `{"data": {"usage": 1.2, "usage_monthly": 0.5, "limit": 10, "limit_remaining": 8.8, "is_free_tier": false}}`.
pub(crate) fn openrouter_account(v: &Value) -> AccountInfo {
    let d = v.get("data").unwrap_or(v);
    let mut lines = vec![];
    if let Some(used) = usd(d, "usage") {
        let month = usd(d, "usage_monthly").map(|m| format!(" · este mes {m}")).unwrap_or_default();
        lines.push(format!("Gastado con esta clave: {used}{month}"));
    }
    match (usd(d, "limit"), usd(d, "limit_remaining")) {
        (Some(limit), Some(left)) => lines.push(format!("Límite: {limit} · quedan {left}")),
        _ => lines.push("Esta clave no tiene límite de gasto.".into()),
    }
    if d.get("is_free_tier").and_then(Value::as_bool) == Some(true) {
        lines.push("Cuenta gratuita: sin créditos comprados.".into());
    }
    AccountInfo { lines }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_openai_and_gemini_model_lists() {
        let v = json!({"data": [{"id": "b"}, {"id": "a", "name": "Modelo A"}, {"id": "b"}, {"x": 1}]});
        let m = openai_models(&v);
        assert_eq!(m.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(m[0].name.as_deref(), Some("Modelo A"));
        assert_eq!(openai_models(&json!({})), [] as [cluer_domain::ports::ModelInfo; 0]);
        let openai = json!({"data": [{"id": "gpt-5-mini"}, {"id": "text-embedding-3-small"}, {"id": "gpt-4o-mini-tts"}]});
        assert_eq!(openai_chat_models(&openai), [ModelInfo { id: "gpt-5-mini".into(), name: None }]);
        let claude = anthropic_models(&json!({"data": [{"id": "claude-x", "display_name": "Claude X"}]}));
        assert_eq!(claude, [ModelInfo { id: "claude-x".into(), name: Some("Claude X".into()) }]);

        let g = json!({"models": [
            {"name": "models/gemini-x", "displayName": "Gemini X", "supportedGenerationMethods": ["generateContent"]},
            {"name": "models/embedding", "supportedGenerationMethods": ["embedContent"]},
            {"name": "models/sin-metodos"}
        ]});
        let m = gemini_models(&g);
        assert_eq!(m, [ModelInfo { id: "gemini-x".into(), name: Some("Gemini X".into()) }]);
    }

    #[test]
    fn reads_local_ollama_models() {
        let v = json!({"models": [
            {"name": "llama3.2:latest", "capabilities": ["completion", "tools"],
             "details": {"parameter_size": "3.2B", "quantization_level": "Q4_K_M"}},
            {"name": "nomic-embed-text:latest", "capabilities": ["embedding"]},
            {"name": "gemma3:4b", "capabilities": ["completion", "vision", "thinking"], "details": {}},
            {"name": "viejo:1b"},
            {"name": "otro-embed:1b"},
            {"sin": "nombre"}
        ]});
        let m = ollama_models(&v);
        let ids: Vec<_> = m.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["gemma3:4b", "llama3.2:latest", "viejo:1b"]);
        assert_eq!(m[0].name.as_deref(), Some("ve la pantalla · razona"));
        assert_eq!(m[1].name.as_deref(), Some("3.2B · Q4_K_M · solo texto"));
        assert_eq!(ollama_models(&json!({})), [] as [cluer_domain::ports::ModelInfo; 0]);
    }

    #[test]
    fn says_when_the_local_server_is_closed() {
        assert_eq!(
            connect_message("ollama", "http://127.0.0.1:11434/v1/chat/completions"),
            "ollama: no se pudo conectar con http://127.0.0.1:11434. ¿Está abierto?"
        );
    }

    #[test]
    fn formats_deepseek_balance() {
        let v = json!({"is_available": false, "balance_infos": [
            {"currency": "USD", "total_balance": "4.20", "granted_balance": "0.00", "topped_up_balance": "4.20"}
        ]});
        let a = deepseek_account(&v);
        assert_eq!(a.lines[0], "Saldo: USD 4.20 (recargado 4.20, regalado 0.00)");
        assert!(a.lines[1].contains("recarga"));
        assert_eq!(deepseek_account(&json!({})).lines, ["Sin datos de saldo."]);
    }

    #[test]
    fn formats_openrouter_key_usage() {
        let v = json!({"data": {"usage": 1.234, "usage_monthly": 0.5, "limit": 10, "limit_remaining": 8.766, "is_free_tier": true}});
        let a = openrouter_account(&v);
        assert_eq!(a.lines[0], "Gastado con esta clave: USD 1.23 · este mes USD 0.50");
        assert_eq!(a.lines[1], "Límite: USD 10.00 · quedan USD 8.77");
        assert!(a.lines[2].contains("gratuita"));
        let none = openrouter_account(&json!({"data": {"usage": 0, "limit": null}}));
        assert_eq!(none.lines, ["Gastado con esta clave: USD 0.00", "Esta clave no tiene límite de gasto."]);
    }
}
