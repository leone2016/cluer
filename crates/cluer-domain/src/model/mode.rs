/// Identificador estable de un modo (p. ej. `"general"`, `"interview"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModeId(pub String);

/// Cuándo adjuntar captura de pantalla a la petición del LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenshotPolicy {
    Never,
    OnAsk,
    Always,
}

/// Perfil de contexto: prompt de sistema + documentos + reglas de disparo.
#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub id: ModeId,
    pub name: String,
    pub system_prompt: String,
    /// Documentos de contexto (CV, descripción del puesto, notas de producto…).
    pub context_docs: Vec<(String, String)>,
    /// Sugerir automáticamente cuando el interlocutor hace una pregunta.
    pub auto_suggest: bool,
    pub screenshot: ScreenshotPolicy,
}

impl Mode {
    /// Modos incluidos de fábrica. Los del usuario se cargan desde `ModeRepository`.
    pub fn builtins() -> Vec<Mode> {
        vec![
            Mode {
                id: ModeId("general".into()),
                name: "General".into(),
                system_prompt: "Eres un asistente conciso. Responde a lo que aparece en pantalla \
                                o a la última pregunta de la conversación."
                    .into(),
                context_docs: vec![],
                auto_suggest: false,
                screenshot: ScreenshotPolicy::OnAsk,
            },
            Mode {
                id: ModeId("meeting".into()),
                name: "Reunión".into(),
                system_prompt: "Ayudas al usuario en una reunión: resume, extrae acciones y \
                                sugiere qué decir a continuación."
                    .into(),
                context_docs: vec![],
                auto_suggest: true,
                screenshot: ScreenshotPolicy::Never,
            },
            Mode {
                id: ModeId("sales".into()),
                name: "Ventas".into(),
                system_prompt: "Ayudas en una llamada de ventas: responde objeciones con datos \
                                del contexto y propone la siguiente pregunta."
                    .into(),
                context_docs: vec![],
                auto_suggest: true,
                screenshot: ScreenshotPolicy::OnAsk,
            },
        ]
    }

    /// El modo de fábrica con ese id, si lo es.
    pub fn builtin(id: &ModeId) -> Option<Mode> {
        Mode::builtins().into_iter().find(|m| &m.id == id)
    }

    /// Lista completa: los de fábrica (o su versión editada, en su sitio) y después los propios.
    pub fn with_builtins(saved: Vec<Mode>) -> Vec<Mode> {
        let mut saved = saved;
        let mut all: Vec<Mode> = Mode::builtins()
            .into_iter()
            .map(|b| match saved.iter().position(|m| m.id == b.id) {
                Some(i) => saved.remove(i),
                None => b,
            })
            .collect();
        all.extend(saved);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_builtins_keep_their_place() {
        let mut meeting = Mode::builtin(&ModeId("meeting".into())).unwrap();
        meeting.name = "Juntas".into();
        let mine = Mode { id: ModeId("mio".into()), name: "Mío".into(), ..meeting.clone() };
        let all = Mode::with_builtins(vec![mine.clone(), meeting.clone()]);
        let names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["General", "Juntas", "Ventas", "Mío"]);
        assert_eq!(Mode::with_builtins(vec![]), Mode::builtins());
        assert!(Mode::builtin(&ModeId("mio".into())).is_none());
    }
}
