//! Lo común a cualquier proveedor externo (transcripción, asistente…): cómo se describe.
//! Cada familia añade su propia factoría (`SttProvider`, `LlmProvider`) encima de [`Provider`].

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

pub trait Provider: std::fmt::Debug + Send + Sync {
    fn info(&self) -> ProviderInfo;
}
