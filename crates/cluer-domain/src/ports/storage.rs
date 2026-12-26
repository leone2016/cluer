use crate::{
    error::AdapterResult,
    model::{Mode, ModeId, RgbaImage, Screenshot, Session, SessionEntry, SessionId},
};

/// Capturas de pantalla de las sesiones, en archivos (no en la base de datos).
pub trait CaptureStore: std::fmt::Debug + Send + Sync {
    /// Guarda la captura con ese nombre (lo elige la aplicación, ver `capture_file_name`).
    fn save(&self, session: &SessionId, file: &str, shot: &Screenshot) -> AdapterResult<()>;
    /// Lee una captura para mostrarla.
    fn load(&self, session: &SessionId, file: &str) -> AdapterResult<RgbaImage>;
    /// Borra todas las capturas de una sesión (al borrarla del historial).
    fn delete_session(&self, session: &SessionId) -> AdapterResult<()>;
}

/// Persistencia de sesiones. Implementación en `cluer-storage`.
pub trait SessionRepository: std::fmt::Debug + Send + Sync {
    /// Crea o reemplaza la sesión entera.
    fn save(&self, s: &Session) -> AdapterResult<()>;
    fn load(&self, id: &SessionId) -> AdapterResult<Option<Session>>;
    /// De la más reciente a la más antigua.
    fn list(&self) -> AdapterResult<Vec<SessionEntry>>;
    fn delete(&self, id: &SessionId) -> AdapterResult<()>;
}

/// Persistencia de los modos: los propios y los de fábrica editados (con el mismo id).
pub trait ModeRepository: std::fmt::Debug + Send + Sync {
    /// Los de fábrica (o su versión editada) y después los propios.
    fn all(&self) -> AdapterResult<Vec<Mode>>;
    /// Crea o reemplaza (por id).
    fn save(&self, m: &Mode) -> AdapterResult<()>;
    /// Borra uno propio, o devuelve uno de fábrica a su versión original.
    fn delete(&self, id: &ModeId) -> AdapterResult<()>;
}
