use thiserror::Error;

/// Error común que devuelven todos los adaptadores (puertos de salida).
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AdapterError {
    /// La plataforma actual no soporta la función (p. ej. ocultar ventana en Wayland).
    #[error("no soportado en esta plataforma: {0}")]
    Unsupported(String),
    /// Falta un permiso del sistema (micrófono, grabación de pantalla, audio del sistema).
    #[error("permiso denegado: {0}")]
    PermissionDenied(String),
    /// La función aún no está implementada (etapa pendiente del roadmap).
    #[error("pendiente de implementar: {0}")]
    NotImplemented(&'static str),
    /// Fallo del backend (proceso externo, red, API nativa…).
    #[error("error del backend: {0}")]
    Backend(String),
}

pub type AdapterResult<T> = Result<T, AdapterError>;

#[cfg(test)]
mod tests {
    use super::AdapterError;

    #[test]
    fn messages_are_human_readable() {
        assert_eq!(AdapterError::NotImplemented("x").to_string(), "pendiente de implementar: x");
        assert!(AdapterError::PermissionDenied("mic".into()).to_string().contains("mic"));
    }
}
