//! Proveedores compatibles conocidos. Los nombres de modelo cambian a menudo: aquí solo
//! va el recomendado por defecto; la persona puede elegir otro en ajustes.

use cluer_domain::ports::{ProviderInfo, ProviderKind};
use serde_json::json;

use crate::compat::{AccountApi, CompatProvider, ModelsApi};

/// Lista de modelos de la API propia de Gemini (hasta 1000 por página).
const GEMINI_MODELS: &str = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000";

/// Puerto por defecto de Ollama.
const OLLAMA_PORT: u16 = 11434;

/// Dirección del servidor de Ollama según `OLLAMA_HOST` (como hace el propio Ollama):
/// `host`, `host:puerto` o `http(s)://host:puerto`. `0.0.0.0` (escuchar en todo) se visita por 127.0.0.1.
pub(crate) fn ollama_root(host: Option<&str>) -> String {
    let host = host.map(str::trim).filter(|h| !h.is_empty()).unwrap_or("127.0.0.1");
    let (scheme, rest) = host.split_once("://").unwrap_or(("http", host));
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_prefix("0.0.0.0").map_or_else(|| rest.to_owned(), |r| format!("127.0.0.1{r}"));
    let has_port = rest.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    if has_port { format!("{scheme}://{rest}") } else { format!("{scheme}://{rest}:{OLLAMA_PORT}") }
}

/// El orden importa: sin elección explícita se usa el primero con API key guardada.
/// `deepseek` va primero porque fue el más rápido al primer token (~1,9 s, 2026-12-23).
pub(crate) fn all() -> Vec<CompatProvider> {
    let ollama = ollama_root(std::env::var("OLLAMA_HOST").ok().as_deref());
    vec![
        CompatProvider {
            info: ProviderInfo {
                id: "deepseek",
                name: "DeepSeek",
                kind: ProviderKind::Cloud,
                needs_api_key: true,
                website: "https://platform.deepseek.com/api_keys",
                available: true,
            },
            base_url: "https://api.deepseek.com".into(),
            default_model: "deepseek-flash",
            tokens_field: "max_tokens",
            // El razonamiento viene activado por defecto (esfuerzo alto).
            fast: Some(json!({ "thinking": { "type": "disabled" } })),
            models_api: ModelsApi::OpenAi,
            account_api: AccountApi::DeepSeek,
        },
        CompatProvider {
            info: ProviderInfo {
                id: "gemini",
                name: "Google Gemini",
                kind: ProviderKind::Cloud,
                needs_api_key: true,
                website: "https://aistudio.google.com/apikey",
                available: true,
            },
            base_url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            // Medido 2026-12-23: 3.6-flash tarda ~8 s al primer token; flash-lite ~3 s.
            default_model: "gemini-3.5-flash-lite",
            tokens_field: "max_tokens",
            // Gemini 3/4 no permite apagar el razonamiento; "minimal" es lo más rápido.
            fast: Some(json!({ "reasoning_effort": "minimal" })),
            // La lista compatible de Google falla a menudo (401/501): se usa su API propia.
            models_api: ModelsApi::Gemini { url: GEMINI_MODELS.into() },
            account_api: AccountApi::None,
        },
        CompatProvider {
            info: ProviderInfo {
                id: "openrouter",
                name: "OpenRouter",
                kind: ProviderKind::Cloud,
                needs_api_key: true,
                website: "https://openrouter.ai/keys",
                available: true,
            },
            base_url: "https://openrouter.ai/api/v1".into(),
            default_model: "openrouter/auto",
            tokens_field: "max_tokens",
            fast: Some(json!({ "reasoning": { "effort": "low", "exclude": true } })),
            models_api: ModelsApi::OpenAi,
            account_api: AccountApi::OpenRouter,
        },
        CompatProvider {
            info: ProviderInfo {
                id: "openai",
                name: "OpenAI",
                kind: ProviderKind::Cloud,
                needs_api_key: true,
                website: "https://platform.openai.com/api-keys",
                available: true,
            },
            base_url: "https://api.openai.com/v1".into(),
            default_model: "gpt-5-mini",
            // Los modelos de razonamiento rechazan `max_tokens`; este campo vale para todos.
            tokens_field: "max_completion_tokens",
            // Si el modelo no razona (o no admite "minimal"), responde 400 y se repite sin esto.
            fast: Some(json!({ "reasoning_effort": "minimal" })),
            models_api: ModelsApi::OpenAiChat,
            // El saldo y el gasto solo se ven en su web (la API de uso exige una clave de admin).
            account_api: AccountApi::None,
        },
        CompatProvider {
            info: ProviderInfo {
                id: "ollama",
                name: "Ollama (local)",
                kind: ProviderKind::Local,
                needs_api_key: false,
                website: "https://ollama.com/download",
                available: true,
            },
            base_url: format!("{ollama}/v1"),
            // Solo se usa si no se eligió modelo; la lista muestra los que hay instalados.
            default_model: "llama3.2",
            tokens_field: "max_tokens",
            // Los modelos que razonan (gpt-oss, qwen3…) piensan menos; el resto lo ignora.
            fast: Some(json!({ "reasoning_effort": "low" })),
            // `/api/tags` dice qué sabe hacer cada modelo (chat, visión, razonamiento).
            models_api: ModelsApi::Ollama { url: format!("{ollama}/api/tags") },
            account_api: AccountApi::None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::ollama_root;

    #[test]
    fn ollama_address_follows_ollama_host() {
        assert_eq!(ollama_root(None), "http://127.0.0.1:11434");
        assert_eq!(ollama_root(Some(" ")), "http://127.0.0.1:11434");
        assert_eq!(ollama_root(Some("0.0.0.0")), "http://127.0.0.1:11434");
        assert_eq!(ollama_root(Some("0.0.0.0:8080")), "http://127.0.0.1:8080");
        assert_eq!(ollama_root(Some("pc-casa")), "http://pc-casa:11434");
        assert_eq!(ollama_root(Some("https://ia.local:443/")), "https://ia.local:443");
    }
}
