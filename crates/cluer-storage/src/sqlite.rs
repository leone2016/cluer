//! Sesiones guardadas en `SQLite` (`dirs::data_dir()/cluer/sessions.db`): transcripción,
//! preguntas y respuestas, y resumen. Sobreviven a un reinicio de la app.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use cluer_domain::{
    AdapterError,
    model::{
        AudioChannel, ModeId, Session, SessionCapture, SessionEntry, SessionId, SessionState, Utterance,
    },
    ports::SessionRepository,
};
use rusqlite::{Connection, OptionalExtension, params};

/// Versión del esquema (en `PRAGMA user_version`); sube con cada migración.
/// v2: tabla `captures`. Todo usa `IF NOT EXISTS`, así que una base v1 se pone al día sola.
const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sessions (
    id          TEXT PRIMARY KEY,
    mode        TEXT NOT NULL,
    started_ms  INTEGER,
    ended_ms    INTEGER,
    summary     TEXT,
    preview     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_by_start ON sessions (started_ms DESC);
CREATE TABLE IF NOT EXISTS utterances (
    session_id  TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    pos         INTEGER NOT NULL,
    speaker     TEXT NOT NULL,
    text        TEXT NOT NULL,
    start_ms    INTEGER NOT NULL,
    end_ms      INTEGER NOT NULL,
    PRIMARY KEY (session_id, pos)
);
CREATE TABLE IF NOT EXISTS turns (
    session_id  TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    pos         INTEGER NOT NULL,
    question    TEXT NOT NULL,
    answer      TEXT NOT NULL,
    PRIMARY KEY (session_id, pos)
);
CREATE TABLE IF NOT EXISTS captures (
    session_id  TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
    pos         INTEGER NOT NULL,
    turn        INTEGER NOT NULL,
    file        TEXT NOT NULL,
    PRIMARY KEY (session_id, pos)
);
";

#[allow(
    clippy::needless_pass_by_value,
    reason = "se usa como `map_err(db_err)`, que entrega el error por valor"
)]
fn db_err(e: rusqlite::Error) -> AdapterError {
    AdapterError::Backend(format!("SQLite: {e}"))
}

fn poisoned<T>(_: std::sync::PoisonError<T>) -> AdapterError {
    AdapterError::Backend("mutex envenenado".into())
}

fn ms(d: Duration) -> i64 {
    i64::try_from(d.as_millis()).unwrap_or(i64::MAX)
}

fn from_ms(v: i64) -> Duration {
    Duration::from_millis(u64::try_from(v).unwrap_or(0))
}

fn time_ms(t: Option<SystemTime>) -> Option<i64> {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(ms)
}

fn time_from(v: Option<i64>) -> Option<SystemTime> {
    v.map(|v| UNIX_EPOCH + from_ms(v))
}

fn speaker_text(c: AudioChannel) -> &'static str {
    match c {
        AudioChannel::Me => "me",
        AudioChannel::Them => "them",
    }
}

fn speaker_from(s: &str) -> AudioChannel {
    if s == "me" { AudioChannel::Me } else { AudioChannel::Them }
}

#[derive(Debug)]
pub struct SqliteSessionStore {
    conn: Mutex<Connection>,
    path: Option<PathBuf>,
}

impl SqliteSessionStore {
    /// Base de datos en la carpeta de datos del usuario (la crea si no existe).
    pub fn platform() -> Result<Self, AdapterError> {
        let dir = dirs::data_dir()
            .ok_or_else(|| AdapterError::Backend("no hay carpeta de datos del usuario".into()))?
            .join("cluer");
        std::fs::create_dir_all(&dir)
            .map_err(|e| AdapterError::Backend(format!("{}: {e}", dir.display())))?;
        Self::open(&dir.join("sessions.db"))
    }

    pub fn open(path: &Path) -> Result<Self, AdapterError> {
        let conn = Connection::open(path).map_err(db_err)?;
        Self::init(conn, Some(path.to_owned()))
    }

    /// Sin archivo (pruebas y modo sin disco).
    pub fn in_memory() -> Result<Self, AdapterError> {
        Self::init(Connection::open_in_memory().map_err(db_err)?, None)
    }

    fn init(conn: Connection, path: Option<PathBuf>) -> Result<Self, AdapterError> {
        conn.pragma_update(None, "foreign_keys", true).map_err(db_err)?;
        let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(db_err)?;
        if version > SCHEMA_VERSION {
            return Err(AdapterError::Backend(format!(
                "la base de sesiones es de una versión más nueva de Cluer (esquema {version})"
            )));
        }
        conn.execute_batch(SCHEMA).map_err(db_err)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION).map_err(db_err)?;
        Ok(Self { conn: Mutex::new(conn), path })
    }

    /// Dónde está el archivo, para mostrarlo en la UI.
    pub fn location(&self) -> String {
        self.path.as_ref().map_or_else(|| "(en memoria)".into(), |p| p.display().to_string())
    }
}

fn save_in(conn: &mut Connection, s: &Session) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO sessions (id, mode, started_ms, ended_ms, summary, preview) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET mode = ?2, started_ms = ?3, ended_ms = ?4, summary = ?5, preview = ?6",
        params![s.id.0, s.mode.0, time_ms(s.started_at), time_ms(s.ended_at), s.summary, s.preview()],
    )?;
    tx.execute("DELETE FROM utterances WHERE session_id = ?1", params![s.id.0])?;
    tx.execute("DELETE FROM turns WHERE session_id = ?1", params![s.id.0])?;
    tx.execute("DELETE FROM captures WHERE session_id = ?1", params![s.id.0])?;
    {
        let mut add = tx.prepare(
            "INSERT INTO utterances (session_id, pos, speaker, text, start_ms, end_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        for (pos, u) in (0_i64..).zip(s.transcript.utterances()) {
            add.execute(params![s.id.0, pos, speaker_text(u.speaker), u.text, ms(u.start), ms(u.end)])?;
        }
        let mut add =
            tx.prepare("INSERT INTO turns (session_id, pos, question, answer) VALUES (?1, ?2, ?3, ?4)")?;
        for (pos, (q, a)) in (0_i64..).zip(&s.ai_turns) {
            add.execute(params![s.id.0, pos, q, a])?;
        }
        let mut add =
            tx.prepare("INSERT INTO captures (session_id, pos, turn, file) VALUES (?1, ?2, ?3, ?4)")?;
        for (pos, c) in (0_i64..).zip(&s.captures) {
            add.execute(params![s.id.0, pos, i64::try_from(c.turn).unwrap_or(i64::MAX), c.file])?;
        }
    }
    tx.commit()
}

fn load_in(conn: &Connection, id: &SessionId) -> rusqlite::Result<Option<Session>> {
    let head = conn
        .query_row(
            "SELECT mode, started_ms, ended_ms, summary FROM sessions WHERE id = ?1",
            params![id.0],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((mode, started, ended, summary)) = head else { return Ok(None) };
    let mut s = Session::new(ModeId(mode));
    s.id = id.clone();
    s.state = SessionState::Stopped;
    s.started_at = time_from(started);
    s.ended_at = time_from(ended);
    s.summary = summary;
    let mut q = conn.prepare(
        "SELECT speaker, text, start_ms, end_ms FROM utterances WHERE session_id = ?1 ORDER BY pos",
    )?;
    let rows = q.query_map(params![id.0], |r| {
        Ok(Utterance {
            speaker: speaker_from(&r.get::<_, String>(0)?),
            text: r.get(1)?,
            start: from_ms(r.get(2)?),
            end: from_ms(r.get(3)?),
        })
    })?;
    for u in rows {
        s.transcript.push(u?);
    }
    let mut q = conn.prepare("SELECT question, answer FROM turns WHERE session_id = ?1 ORDER BY pos")?;
    s.ai_turns = q.query_map(params![id.0], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
    let mut q = conn.prepare("SELECT turn, file FROM captures WHERE session_id = ?1 ORDER BY pos")?;
    s.captures = q
        .query_map(params![id.0], |r| {
            Ok(SessionCapture { turn: usize::try_from(r.get::<_, i64>(0)?).unwrap_or(0), file: r.get(1)? })
        })?
        .collect::<Result<_, _>>()?;
    Ok(Some(s))
}

fn list_in(conn: &Connection) -> rusqlite::Result<Vec<SessionEntry>> {
    let mut q = conn.prepare(
        "SELECT id, mode, started_ms, ended_ms, preview FROM sessions ORDER BY started_ms DESC, id DESC",
    )?;
    q.query_map([], |r| {
        Ok(SessionEntry {
            id: SessionId(r.get(0)?),
            mode: ModeId(r.get(1)?),
            started_at: time_from(r.get(2)?),
            ended_at: time_from(r.get(3)?),
            preview: r.get(4)?,
        })
    })?
    .collect()
}

impl SessionRepository for SqliteSessionStore {
    fn save(&self, s: &Session) -> Result<(), AdapterError> {
        save_in(&mut *self.conn.lock().map_err(poisoned)?, s).map_err(db_err)
    }

    fn load(&self, id: &SessionId) -> Result<Option<Session>, AdapterError> {
        load_in(&*self.conn.lock().map_err(poisoned)?, id).map_err(db_err)
    }

    fn list(&self) -> Result<Vec<SessionEntry>, AdapterError> {
        list_in(&*self.conn.lock().map_err(poisoned)?).map_err(db_err)
    }

    fn delete(&self, id: &SessionId) -> Result<(), AdapterError> {
        let conn = self.conn.lock().map_err(poisoned)?;
        conn.execute("DELETE FROM sessions WHERE id = ?1", params![id.0]).map(|_| ()).map_err(db_err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, started_s: u64) -> Session {
        let mut s = Session::new(ModeId("meeting".into()));
        s.id = SessionId(id.into());
        s.started_at = Some(UNIX_EPOCH + Duration::from_secs(started_s));
        s.ended_at = Some(UNIX_EPOCH + Duration::from_secs(started_s + 60));
        s.transcript.push(Utterance {
            speaker: AudioChannel::Them,
            text: "¿Cuál es el precio?".into(),
            start: Duration::from_millis(1500),
            end: Duration::from_millis(3200),
        });
        s.transcript.push(Utterance {
            speaker: AudioChannel::Me,
            text: "Depende del plan.".into(),
            start: Duration::from_secs(4),
            end: Duration::from_secs(5),
        });
        s.ai_turns.push(("¿Qué digo?".into(), "Explica los planes.".into()));
        s.captures.push(SessionCapture { turn: 0, file: "c-1.webp".into() });
        s
    }

    #[test]
    fn saves_loads_lists_and_deletes() {
        let store = SqliteSessionStore::in_memory().unwrap();
        assert_eq!(store.location(), "(en memoria)");
        let mut a = session("a", 100);
        let b = session("b", 200);
        store.save(&a).unwrap();
        store.save(&b).unwrap();

        let back = store.load(&a.id).unwrap().unwrap();
        assert_eq!(back.transcript, a.transcript);
        assert_eq!(back.ai_turns, a.ai_turns);
        assert_eq!(back.captures, a.captures);
        assert_eq!(back.started_at, a.started_at);
        assert_eq!(back.state, SessionState::Stopped);
        assert!(store.load(&SessionId("nada".into())).unwrap().is_none());

        // Actualizar: el resumen se añade y los hijos no se duplican.
        a.summary = Some("Hablaron de precios.".into());
        store.save(&a).unwrap();
        let back = store.load(&a.id).unwrap().unwrap();
        assert_eq!(back.summary.as_deref(), Some("Hablaron de precios."));
        assert_eq!(back.transcript.utterances().len(), 2);
        assert_eq!(back.captures.len(), 1, "las capturas no se duplican al guardar otra vez");

        let list = store.list().unwrap();
        assert_eq!(list.iter().map(|e| e.id.0.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(list[1].preview, "Hablaron de precios.");
        assert_eq!(list[0].mode, ModeId("meeting".into()));

        store.delete(&b.id).unwrap();
        assert_eq!(store.list().unwrap().len(), 1);
        assert!(store.load(&b.id).unwrap().is_none());
    }

    #[test]
    fn survives_reopening_the_file_and_rejects_newer_schema() {
        let dir = std::env::temp_dir().join(format!("cluer-sqlite-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sessions.db");
        let _ = std::fs::remove_file(&path);
        {
            let store = SqliteSessionStore::open(&path).unwrap();
            store.save(&session("x", 1)).unwrap();
            assert!(store.location().ends_with("sessions.db"));
        }
        let store = SqliteSessionStore::open(&path).unwrap();
        assert_eq!(store.load(&SessionId("x".into())).unwrap().unwrap().ai_turns.len(), 1);
        drop(store);

        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1).unwrap();
        drop(conn);
        assert!(
            matches!(SqliteSessionStore::open(&path), Err(AdapterError::Backend(m)) if m.contains("más nueva"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn conversions_are_lossless_enough() {
        assert_eq!(from_ms(ms(Duration::from_millis(1234))), Duration::from_millis(1234));
        assert_eq!(from_ms(-5), Duration::ZERO);
        assert_eq!(time_from(None), None);
        assert_eq!(time_ms(None), None);
        assert_eq!(speaker_from(speaker_text(AudioChannel::Me)), AudioChannel::Me);
        assert_eq!(speaker_from("them"), AudioChannel::Them);
        assert!(db_err(rusqlite::Error::InvalidQuery).to_string().contains("SQLite"));
    }
}
