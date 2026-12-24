//! # cluer-storage
//!
//! - Configuración: `config.toml` en `dirs::config_dir()/cluer` ([`TomlConfigStore`]).
//! - Sesiones y modos: en memoria por ahora; `SQLite` (`rusqlite`) en `dirs::data_dir()/cluer` más adelante.

mod config;

pub use config::TomlConfigStore;

use std::sync::Mutex;

use cluer_domain::{
    AdapterError,
    model::{Mode, Session, SessionId},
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
    fn list(&self) -> Result<Vec<SessionId>, AdapterError> {
        Ok(self.sessions.lock().map_err(poisoned)?.iter().map(|s| s.id.clone()).collect())
    }
}

impl ModeRepository for InMemoryStore {
    fn all(&self) -> Result<Vec<Mode>, AdapterError> {
        let mut all = Mode::builtins();
        all.extend(self.modes.lock().map_err(poisoned)?.iter().cloned());
        Ok(all)
    }
    fn save(&self, m: &Mode) -> Result<(), AdapterError> {
        let mut v = self.modes.lock().map_err(poisoned)?;
        v.retain(|x| x.id != m.id);
        v.push(m.clone());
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
        assert_eq!(store.list().unwrap(), vec![s.id.clone()]);
        assert_eq!(store.load(&s.id).unwrap().unwrap().ai_turns.len(), 1);
        assert!(store.load(&SessionId("nope".into())).unwrap().is_none());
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
    }
}
