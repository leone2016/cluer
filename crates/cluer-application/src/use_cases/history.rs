//! Al terminar una sesión: completarla con lo que pasó, pedir el resumen al LLM y guardarla.
//! El historial (lista, detalle, borrar) usa el mismo [`SessionRepository`].

use std::time::{Duration, SystemTime};

use cluer_domain::{
    AdapterError,
    model::{Mode, Session, SessionCapture, SessionEntry, SessionId, Transcript},
    ports::{LlmRequest, SessionRepository},
};

/// Tope de texto que se manda para el resumen (~15 k tokens). Si la sesión es más larga,
/// se manda el final, que es lo que suele tener las conclusiones.
pub const SUMMARY_MAX_CHARS: usize = 60_000;

/// Texto del globo del chat que muestra el resumen.
pub const SUMMARY_TITLE: &str = "📝 Resumen de la sesión";

const SUMMARY_SYSTEM: &str = "Eres el asistente de Cluer. Te paso la transcripción de una sesión \
(«Yo» es la persona usuaria, «Ellos» los demás) y lo que preguntó al asistente. Escribe en el idioma \
de la conversación, breve y concreto, en Markdown con estas secciones:\n\
## Resumen\n2 a 4 frases sobre de qué se habló y a qué se llegó.\n\
## Puntos clave\nViñetas con datos, cifras, decisiones y dudas que quedaron abiertas.\n\
## Acciones\nViñetas «- [ ] quién: qué (cuándo, si se dijo)». Si no hay, escribe «Sin acciones pendientes».\n\
No inventes nada que no esté en la transcripción.";

/// Completa la sesión que devolvió el controlador con la transcripción, el chat y sus capturas.
pub fn finish(
    mut session: Session,
    transcript: &Transcript,
    turns: Vec<(String, String)>,
    captures: Vec<SessionCapture>,
) -> Session {
    session.transcript = transcript.clone();
    session.ai_turns = turns;
    session.captures = captures;
    session
}

/// Nombre del archivo de una captura: único por milisegundo y sin caracteres raros.
pub fn capture_file_name(taken_at: SystemTime) -> String {
    let ms = taken_at.duration_since(SystemTime::UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis();
    format!("c-{ms}.webp")
}

/// Pausa que se deja en la transcripción entre la sesión original y la reanudada.
pub const RESUME_GAP: Duration = Duration::from_secs(1);

/// Une una sesión reanudada a la original: misma sesión (id, inicio), con lo nuevo al final.
/// Los tiempos de la parte nueva se corren para que sigan a los anteriores. El resumen viejo
/// se conserva hasta que llegue el nuevo (si el nuevo falla, al menos queda ese).
pub fn resume_merge(mut previous: Session, run: Session) -> Session {
    let offset = previous.transcript.utterances().last().map_or(Duration::ZERO, |u| u.end + RESUME_GAP);
    for u in run.transcript.utterances() {
        let mut u = u.clone();
        u.start += offset;
        u.end += offset;
        previous.transcript.push(u);
    }
    // Las capturas nuevas apuntan a preguntas que ahora van detrás de las anteriores.
    let shift = previous.ai_turns.len();
    previous.captures.extend(run.captures.into_iter().map(|c| SessionCapture { turn: c.turn + shift, ..c }));
    previous.ai_turns.extend(run.ai_turns);
    previous.ended_at = run.ended_at;
    previous.state = run.state;
    previous
}

/// Últimos `max` caracteres del texto, empezando en una línea entera si se corta.
fn tail(text: &str, max: usize) -> String {
    let total = text.chars().count();
    if total <= max {
        return text.to_owned();
    }
    let rest: String = text.chars().skip(total - max).collect();
    let rest = rest.split_once('\n').map_or(rest.as_str(), |(_, after)| after);
    format!("[…se omite el principio de la sesión…]\n{rest}")
}

/// Petición del resumen, o `None` si no se dijo nada (no hay nada que resumir).
pub fn summary_request(mode: &Mode, session: &Session) -> Option<LlmRequest> {
    if session.transcript.is_empty() {
        return None;
    }
    let mut user = format!("Modo: {}\n\nTRANSCRIPCIÓN:\n", mode.name);
    user.push_str(&tail(&Transcript::render(session.transcript.utterances()), SUMMARY_MAX_CHARS));
    if !session.ai_turns.is_empty() {
        user.push_str("\n\nPREGUNTAS AL ASISTENTE:\n");
        for (q, a) in &session.ai_turns {
            user.push_str("- ");
            user.push_str(q);
            user.push_str("\n  → ");
            user.push_str(a.lines().next().unwrap_or_default());
            user.push('\n');
        }
    }
    Some(LlmRequest {
        system: SUMMARY_SYSTEM.into(),
        history: vec![],
        user,
        images: vec![],
        max_tokens: 1024,
    })
}

/// Duración legible: «45 s», «12 min», «1 h 05 min».
pub fn duration_label(start: Option<SystemTime>, end: Option<SystemTime>) -> String {
    let (Some(start), Some(end)) = (start, end) else { return String::new() };
    let secs = end.duration_since(start).unwrap_or(Duration::ZERO).as_secs();
    match secs {
        0..60 => format!("{secs} s"),
        60..3600 => format!("{} min", secs / 60),
        _ => format!("{} h {:02} min", secs / 3600, secs % 3600 / 60),
    }
}

/// Guarda una sesión terminada si tiene algo; devuelve si se guardó.
pub fn save_finished(repo: &dyn SessionRepository, session: &Session) -> Result<bool, AdapterError> {
    if session.is_empty() {
        return Ok(false);
    }
    repo.save(session)?;
    Ok(true)
}

/// Añade el resumen a una sesión ya guardada.
pub fn attach_summary(
    repo: &dyn SessionRepository,
    id: &SessionId,
    summary: &str,
) -> Result<(), AdapterError> {
    let summary = summary.trim();
    if summary.is_empty() {
        return Ok(());
    }
    let Some(mut s) = repo.load(id)? else {
        return Err(AdapterError::Backend("la sesión ya no existe (¿se borró?)".into()));
    };
    s.summary = Some(summary.to_owned());
    repo.save(&s)
}

/// Lista del historial; si falla, el error queda en texto para la UI.
pub fn entries(repo: &dyn SessionRepository) -> Result<Vec<SessionEntry>, String> {
    repo.list().map_err(|e| format!("No se pudo leer el historial: {e}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use cluer_domain::model::{AudioChannel, ModeId, Utterance};

    use super::*;

    #[derive(Debug, Default)]
    struct Repo(Mutex<Vec<Session>>);
    impl SessionRepository for Repo {
        fn save(&self, s: &Session) -> Result<(), AdapterError> {
            let mut v = self.0.lock().unwrap();
            v.retain(|x| x.id != s.id);
            v.push(s.clone());
            Ok(())
        }
        fn load(&self, id: &SessionId) -> Result<Option<Session>, AdapterError> {
            Ok(self.0.lock().unwrap().iter().find(|s| &s.id == id).cloned())
        }
        fn list(&self) -> Result<Vec<SessionEntry>, AdapterError> {
            Err(AdapterError::Backend("disco roto".into()))
        }
        fn delete(&self, _: &SessionId) -> Result<(), AdapterError> {
            Ok(())
        }
    }

    fn said(text: &str) -> Utterance {
        Utterance {
            speaker: AudioChannel::Them,
            text: text.into(),
            start: Duration::ZERO,
            end: Duration::ZERO,
        }
    }

    fn mode() -> Mode {
        Mode::builtins().remove(0)
    }

    #[test]
    fn finishing_and_saving() {
        let repo = Repo::default();
        let empty = finish(Session::new(ModeId("g".into())), &Transcript::default(), vec![], vec![]);
        assert!(!save_finished(&repo, &empty).unwrap());
        assert!(summary_request(&mode(), &empty).is_none());

        let mut t = Transcript::default();
        t.push(said("Cerramos el trato el lunes"));
        let s = finish(
            Session::new(ModeId("g".into())),
            &t,
            vec![("¿Qué digo?".into(), "Que sí.\nY más".into())],
            vec![SessionCapture { turn: 0, file: "c-1.webp".into() }],
        );
        assert_eq!(s.captures.len(), 1);
        assert!(save_finished(&repo, &s).unwrap());

        let req = summary_request(&mode(), &s).unwrap();
        assert!(req.system.contains("## Acciones"));
        assert!(req.user.contains("Ellos: Cerramos el trato el lunes"));
        assert!(req.user.contains("- ¿Qué digo?\n  → Que sí.\n"));
        assert!(req.images.is_empty() && req.history.is_empty());

        attach_summary(&repo, &s.id, "  ## Resumen\nTrato cerrado  ").unwrap();
        assert_eq!(repo.load(&s.id).unwrap().unwrap().summary.as_deref(), Some("## Resumen\nTrato cerrado"));
        attach_summary(&repo, &s.id, "   ").unwrap();
        assert!(attach_summary(&repo, &SessionId("x".into()), "algo").is_err());
        assert!(entries(&repo).unwrap_err().contains("disco roto"));
    }

    #[test]
    fn resuming_appends_to_the_original_session() {
        let mut first = Session::new(ModeId("g".into()));
        first.started_at = Some(SystemTime::UNIX_EPOCH);
        first.transcript.push(Utterance {
            speaker: AudioChannel::Them,
            text: "antes".into(),
            start: Duration::ZERO,
            end: Duration::from_secs(10),
        });
        first.ai_turns.push(("q1".into(), "a1".into()));
        first.captures.push(SessionCapture { turn: 0, file: "c-1.webp".into() });
        first.summary = Some("viejo".into());

        let mut run = Session::new(ModeId("g".into()));
        run.ended_at = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(99));
        run.transcript.push(Utterance {
            speaker: AudioChannel::Me,
            text: "después".into(),
            start: Duration::from_secs(2),
            end: Duration::from_secs(3),
        });
        run.ai_turns.push(("q2".into(), "a2".into()));
        run.captures.push(SessionCapture { turn: 0, file: "c-2.webp".into() });

        let id = first.id.clone();
        let merged = resume_merge(first, run);
        assert_eq!(merged.id, id);
        assert_eq!(merged.started_at, Some(SystemTime::UNIX_EPOCH));
        assert_eq!(merged.ended_at, Some(SystemTime::UNIX_EPOCH + Duration::from_secs(99)));
        let u = merged.transcript.utterances();
        assert_eq!(u.len(), 2);
        assert_eq!(u[1].start, Duration::from_secs(13));
        assert_eq!(u[1].end, Duration::from_secs(14));
        assert_eq!(merged.ai_turns.len(), 2);
        assert_eq!(merged.captures_of(1).map(|c| c.file.as_str()).collect::<Vec<_>>(), ["c-2.webp"]);
        assert_eq!(merged.captures_of(0).count(), 1);
        assert_eq!(merged.summary.as_deref(), Some("viejo"));

        // Original sin transcripción: lo nuevo empieza en 0.
        let mut run = Session::new(ModeId("g".into()));
        run.transcript.push(said("hola"));
        let merged = resume_merge(Session::new(ModeId("g".into())), run);
        assert_eq!(merged.transcript.utterances()[0].start, Duration::ZERO);
    }

    #[test]
    fn long_sessions_send_the_end() {
        let text = "línea uno\nlínea dos\nlínea tres";
        assert_eq!(tail(text, 100), text);
        let cut = tail(text, 12);
        assert!(cut.starts_with("[…se omite"));
        assert!(cut.ends_with("\nlínea tres"));
    }

    #[test]
    fn capture_names_are_simple_and_unique_per_ms() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_millis(1_766_000_000_123);
        assert_eq!(capture_file_name(t), "c-1766000000123.webp");
        assert_ne!(capture_file_name(t), capture_file_name(t + Duration::from_millis(1)));
    }

    #[test]
    fn durations() {
        let t0 = SystemTime::UNIX_EPOCH;
        let at = |s| Some(t0 + Duration::from_secs(s));
        assert_eq!(duration_label(at(0), at(45)), "45 s");
        assert_eq!(duration_label(at(0), at(12 * 60 + 5)), "12 min");
        assert_eq!(duration_label(at(0), at(3600 + 5 * 60)), "1 h 05 min");
        assert_eq!(duration_label(at(10), at(0)), "0 s");
        assert_eq!(duration_label(None, at(0)), "");
    }
}
