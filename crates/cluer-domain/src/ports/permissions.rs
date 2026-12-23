//! Permisos del sistema operativo (micrófono, grabación de pantalla, audio del sistema).
//! En macOS cada permiso se pregunta una sola vez; si se rechaza, hay que darlo en Ajustes.

use std::fmt::Debug;

use crate::AdapterError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Para transcribir lo que dices ("Yo").
    Microphone,
    /// Para que el asistente vea la pantalla al preguntar.
    ScreenRecording,
    /// Para transcribir lo que dicen los demás ("Ellos").
    SystemAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionStatus {
    Granted,
    Denied,
    /// Todavía no se ha preguntado: "Pedir" mostrará el aviso del sistema.
    NotDetermined,
    /// El sistema no permite consultarlo; se sabrá al usarlo.
    Unknown,
    /// En este sistema no hace falta.
    NotApplicable,
}

impl PermissionStatus {
    /// ¿Se puede usar (o al menos intentar) la función?
    pub fn usable(self) -> bool {
        matches!(
            self,
            PermissionStatus::Granted | PermissionStatus::Unknown | PermissionStatus::NotApplicable
        )
    }
}

pub trait PermissionChecker: Debug + Send + Sync {
    fn platform(&self) -> &'static str;

    /// Permisos que tienen sentido en este sistema, en el orden en que se muestran.
    fn permissions(&self) -> Vec<Permission>;

    fn status(&self, p: Permission) -> PermissionStatus;

    /// Muestra el aviso del sistema si aún no se ha preguntado. Puede volver antes de que la
    /// persona responda: hay que volver a consultar `status`.
    fn request(&self, p: Permission) -> Result<(), AdapterError>;

    /// Abre la sección de Ajustes del sistema donde se da el permiso.
    fn open_settings(&self, p: Permission) -> Result<(), AdapterError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usable_statuses() {
        assert!(PermissionStatus::Granted.usable());
        assert!(PermissionStatus::Unknown.usable());
        assert!(PermissionStatus::NotApplicable.usable());
        assert!(!PermissionStatus::Denied.usable());
        assert!(!PermissionStatus::NotDetermined.usable());
    }
}
