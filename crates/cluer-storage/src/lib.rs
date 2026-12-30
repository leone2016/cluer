//! # cluer-storage
//!
//! - Configuración: `config.toml` en `dirs::config_dir()/cluer` ([`TomlConfigStore`]).
//! - Sesiones: `SQLite` en `dirs::data_dir()/cluer/sessions.db` ([`SqliteSessionStore`]).
//! - Capturas de las sesiones: WebP en `dirs::data_dir()/cluer/captures` ([`FileCaptureStore`]).
//! - Modos propios y de fábrica editados: `modes.toml` en `dirs::config_dir()/cluer` ([`TomlModeStore`]).
//! - [`InMemoryStore`]: lo mismo sin disco (tests y reserva si no hay carpeta).

mod captures;
mod config;
mod modes;
mod sqlite;

pub use captures::FileCaptureStore;
pub use config::TomlConfigStore;
pub use modes::TomlModeStore;
pub use sqlite::SqliteSessionStore;

use std::sync::Mutex;

use cluer_domain::{
    AdapterError,
    model::{Mode, ModeId, Session, SessionEntry, SessionId},
    ports::{ModeRepository, SessionRepository},
};

fn poisoned<T>(_: std::sync::PoisonError<T>) -> AdapterError {
    AdapterError::Backend("mutex envenenado".into())
}

#[derive(Debug, Default)]
pub struct InMemoryStore {
    sessions: Mutex<Vec<Session>>,
    modes: Mutex<Vec<Mode>>,
}

impl SessionRepository for InMemoryStore {
    fn save(&self, s: &Session) -> Result<(), AdapterError> {
        let mut v = self.sessions.lock().map_err(poisoned)?;
        v.retain(|x| x.id != s.id);
        v.push(s.clone());
        Ok(())
    }
    fn load(&self, id: &SessionId) -> Result<Option<Session>, AdapterError> {
        Ok(self.sessions.lock().map_err(poisoned)?.iter().find(|s| &s.id == id).cloned())
    }
    fn list(&self) -> Result<Vec<SessionEntry>, AdapterError> {
        Ok(self.sessions.lock().map_err(poisoned)?.iter().rev().map(Session::entry).collect())
    }
    fn delete(&self, id: &SessionId) -> Result<(), AdapterError> {
        self.sessions.lock().map_err(poisoned)?.retain(|s| &s.id != id);
        Ok(())
    }
}

impl ModeRepository for InMemoryStore {
    fn all(&self) -> Result<Vec<Mode>, AdapterError> {
        Ok(Mode::with_builtins(self.modes.lock().map_err(poisoned)?.clone()))
    }
    fn save(&self, m: &Mode) -> Result<(), AdapterError> {
        let mut v = self.modes.lock().map_err(poisoned)?;
        v.retain(|x| x.id != m.id);
        v.push(m.clone());
        Ok(())
    }
    fn delete(&self, id: &ModeId) -> Result<(), AdapterError> {
        self.modes.lock().map_err(poisoned)?.retain(|m| &m.id != id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cluer_domain::model::ModeId;

    #[test]
    fn sessions_upsert_and_load() {
        let store = InMemoryStore::default();
        let mut s = Session::new(ModeId("general".into()));
        SessionRepository::save(&store, &s).unwrap();
        s.ai_turns.push(("q".into(), "a".into()));
        SessionRepository::save(&store, &s).unwrap();
        assert_eq!(store.list().unwrap(), vec![s.entry()]);
        assert_eq!(store.load(&s.id).unwrap().unwrap().ai_turns.len(), 1);
        assert!(store.load(&SessionId("nope".into())).unwrap().is_none());
        SessionRepository::delete(&store, &s.id).unwrap();
        assert_eq!(store.list().unwrap(), [] as [cluer_domain::model::SessionEntry; 0]);
    }

    #[test]
    fn modes_include_builtins_plus_custom() {
        let store = InMemoryStore::default();
        let builtin = Mode::builtins().len();
        let mut m = Mode::builtins().remove(0);
        m.id = ModeId("custom".into());
        ModeRepository::save(&store, &m).unwrap();
        ModeRepository::save(&store, &m).unwrap();
        assert_eq!(store.all().unwrap().len(), builtin + 1);
        ModeRepository::delete(&store, &m.id).unwrap();
        assert_eq!(store.all().unwrap(), Mode::builtins());
    }
}
