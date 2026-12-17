use crate::{
    error::AdapterResult,
    model::{Mode, Session, SessionId},
};

/// Persistencia de sesiones. Implementación en `cluer-storage`.
pub trait SessionRepository: std::fmt::Debug + Send + Sync {
    fn save(&self, s: &Session) -> AdapterResult<()>;
    fn load(&self, id: &SessionId) -> AdapterResult<Option<Session>>;
    fn list(&self) -> AdapterResult<Vec<SessionId>>;
}

/// Persistencia de modos personalizados del usuario.
pub trait ModeRepository: std::fmt::Debug + Send + Sync {
    fn all(&self) -> AdapterResult<Vec<Mode>>;
    fn save(&self, m: &Mode) -> AdapterResult<()>;
}
