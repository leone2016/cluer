//! # cluer-llm
//!
//! Proveedores del asistente. Casi todos (`DeepSeek`, Gemini, `OpenRouter`, `OpenAI`) hablan el
//! protocolo de chat "compatible" (`POST {base}/chat/completions` con `stream: true`), así que
//! un solo cliente ([`compat`]) sirve para ellos y cada uno es solo una ficha en `presets.rs`.
//! Anthropic (Claude) tiene protocolo propio: módulo [`anthropic`].
//!
//! ## Añadir un proveedor
//! - Si es compatible: una entrada más en `presets.rs`.
//! - Si tiene protocolo propio: un módulo nuevo como `compat/` que implemente
//!   `LlmProvider` + `LlmClient`, y añadirlo a [`providers`].

use std::sync::Arc;

use cluer_domain::ports::LlmProvider;

mod anthropic;
mod compat;
mod presets;

pub use anthropic::AnthropicProvider;
pub use compat::{AccountApi, CompatProvider, ModelsApi};

/// Registro de proveedores, en el orden en que se muestran y se eligen por defecto.
pub fn providers() -> Vec<Arc<dyn LlmProvider>> {
    let mut list: Vec<Arc<dyn LlmProvider>> =
        presets::all().into_iter().map(|p| Arc::new(p) as Arc<dyn LlmProvider>).collect();
    list.push(Arc::new(AnthropicProvider::new()));
    list
}

#[cfg(test)]
mod tests {

    #[test]
    fn registry_has_unique_ids_and_vision_first() {
        let ids: Vec<_> = super::providers().iter().map(|p| p.info().id).collect();
        let mut dedup = ids.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(ids.len(), dedup.len());
        assert_eq!(ids.first(), Some(&"deepseek"));
        assert!(ids.contains(&"openai") && ids.contains(&"anthropic") && ids.contains(&"ollama"));
    }
}
