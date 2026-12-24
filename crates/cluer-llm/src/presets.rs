//! Proveedores compatibles conocidos. Los nombres de modelo cambian a menudo: aquí solo
//! va el recomendado por defecto; la persona puede elegir otro en ajustes.

use cluer_domain::ports::{ProviderInfo, ProviderKind};
use serde_json::json;

use crate::compat::{AccountApi, CompatProvider, ModelsApi};

/// Lista de modelos de la API propia de Gemini (hasta 1000 por página).
const GEMINI_MODELS: &str = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000";

/// El orden importa: sin elección explícita se usa el primero con API key guardada.
/// `deepseek` va primero porque fue el más rápido al primer token (~1,9 s, 2026-12-23).
pub(crate) fn all() -> Vec<CompatProvider> {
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
            fast: Some(json!({ "reasoning": { "effort": "low", "exclude": true } })),
            models_api: ModelsApi::OpenAi,
            account_api: AccountApi::OpenRouter,
        },
    ]
}
