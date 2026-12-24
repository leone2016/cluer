//! Lo común a cualquier proveedor externo (transcripción, asistente…): cómo se describe.
//! Cada familia añade su propia factoría (`SttProvider`, `LlmProvider`) encima de [`Provider`].

use async_trait::async_trait;

use crate::{AdapterError, error::AdapterResult, model::Secret};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    /// API en la nube: la paga y configura la persona usuaria.
    Cloud,
    /// Se ejecuta en el equipo.
    Local,
}

/// Ficha de un proveedor, para listarlo en ajustes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: ProviderKind,
    pub needs_api_key: bool,
    /// Dónde conseguir la API key.
    pub website: &'static str,
    /// `false` mientras esté pendiente de implementar.
    pub available: bool,
}

/// Estado de la cuenta en el proveedor, ya en texto para mostrar (saldo, consumo, límite…).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AccountInfo {
    pub lines: Vec<String>,
}

/// Un modelo que ofrece el proveedor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInfo {
    pub id: String,
    /// Nombre legible, si el proveedor lo da.
    pub name: Option<String>,
}

#[async_trait]
pub trait Provider: std::fmt::Debug + Send + Sync {
    fn info(&self) -> ProviderInfo;

    /// Modelos que se pueden usar con esta clave (consulta en la web).
    async fn models(&self, _api_key: Option<&Secret>) -> AdapterResult<Vec<ModelInfo>> {
        Err(AdapterError::Unsupported(format!("{} no publica su lista de modelos", self.info().name)))
    }

    /// Saldo o consumo de la cuenta, si el proveedor lo permite.
    async fn account(&self, _api_key: Option<&Secret>) -> AdapterResult<AccountInfo> {
        Err(AdapterError::Unsupported(format!("{} no permite consultar el saldo por API", self.info().name)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct Bare;
    impl Provider for Bare {
        fn info(&self) -> ProviderInfo {
            ProviderInfo {
                id: "bare",
                name: "Bare",
                kind: ProviderKind::Cloud,
                needs_api_key: true,
                website: "",
                available: true,
            }
        }
    }

    #[test]
    fn defaults_are_unsupported() {
        assert!(matches!(block(Bare.models(None)), Err(AdapterError::Unsupported(m)) if m.contains("Bare")));
        assert!(matches!(block(Bare.account(None)), Err(AdapterError::Unsupported(_))));
    }

    /// Ejecuta un futuro sin E/S (los métodos por defecto responden al instante).
    fn block<T>(f: impl std::future::Future<Output = T>) -> T {
        let mut f = std::pin::pin!(f);
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        loop {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(&mut cx) {
                return v;
            }
        }
    }
}
