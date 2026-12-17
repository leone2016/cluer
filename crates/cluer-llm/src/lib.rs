//! # cluer-llm (etapa 5)
//!
//! Backend previsto: API de Anthropic (Messages, `stream: true`, imágenes en base64)
//! vía `reqwest` + parser SSE. La API key **no** debe ir dentro del binario: en producción
//! las llamadas pasan por un backend propio.

use async_trait::async_trait;
use cluer_domain::{
    AdapterError,
    ports::{LlmClient, LlmRequest, TokenStream},
};

/// Marcador de posición hasta la etapa 5.
#[derive(Debug, Default)]
pub struct UnconfiguredLlm;

#[async_trait]
impl LlmClient for UnconfiguredLlm {
    fn backend_name(&self) -> &'static str {
        "unconfigured"
    }
    async fn stream(&self, _: LlmRequest) -> Result<TokenStream, AdapterError> {
        Err(AdapterError::NotImplemented("cliente LLM (etapa 5)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfigured_reports_not_implemented() {
        let llm = UnconfiguredLlm;
        assert_eq!(llm.backend_name(), "unconfigured");
        let req = LlmRequest { system: String::new(), user: String::new(), images: vec![], max_tokens: 1 };
        let r = futures::executor::block_on(llm.stream(req));
        assert!(matches!(r, Err(AdapterError::NotImplemented(_))));
    }
}
