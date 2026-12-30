//! Introducción de la primera vez: los pasos (máquina de estados pura) y los textos que dicen
//! a quién llega cada dato y dónde se guarda, calculados con la configuración del momento.
//!
//! «Tus datos» no se puede saltar: «Saltar» desde la bienvenida lleva ahí, y solo después de
//! verla termina la introducción. Los permisos no bloquean: el sistema no se puede forzar y cada
//! uno se puede dar después.

use cluer_domain::ports::{ProviderInfo, ProviderKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WelcomeStep {
    Intro,
    Data,
    Permissions,
    Assistant,
    Transcription,
}

impl WelcomeStep {
    pub const ALL: [Self; 5] =
        [Self::Intro, Self::Data, Self::Permissions, Self::Assistant, Self::Transcription];

    pub fn title(self) -> &'static str {
        match self {
            Self::Intro => "Te damos la bienvenida a Cluer",
            Self::Data => "Tus datos: qué sale de este equipo y qué se queda",
            Self::Permissions => "Permisos",
            Self::Assistant => "El asistente (modelo de lenguaje)",
            Self::Transcription => "La transcripción",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }
}

/// Resultado de moverse por la introducción.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    To(WelcomeStep),
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome {
    step: WelcomeStep,
    data_seen: bool,
}

impl Default for Welcome {
    fn default() -> Self {
        Self { step: WelcomeStep::Intro, data_seen: false }
    }
}

impl Welcome {
    pub fn step(&self) -> WelcomeStep {
        self.step
    }

    /// «Paso 2 de 5».
    pub fn position(&self) -> String {
        format!("Paso {} de {}", self.step.index() + 1, WelcomeStep::ALL.len())
    }

    pub fn can_go_back(&self) -> bool {
        self.step != WelcomeStep::Intro
    }

    pub fn is_last(&self) -> bool {
        self.step == WelcomeStep::Transcription
    }

    fn go(&mut self, step: WelcomeStep) -> Move {
        self.step = step;
        self.data_seen |= step == WelcomeStep::Data;
        Move::To(step)
    }

    pub fn forward(&mut self) -> Move {
        match WelcomeStep::ALL.get(self.step.index() + 1) {
            Some(&s) => self.go(s),
            None => Move::Finished,
        }
    }

    pub fn back(&mut self) -> Move {
        let prev = self.step.index().checked_sub(1).and_then(|i| WelcomeStep::ALL.get(i));
        self.go(prev.copied().unwrap_or(WelcomeStep::Intro))
    }

    /// Saltar nunca pasa de largo «Tus datos».
    pub fn skip(&mut self) -> Move {
        if self.data_seen { Move::Finished } else { self.go(WelcomeStep::Data) }
    }
}

/// Dónde guarda Cluer cada cosa en este equipo (rutas para mostrar).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataPlaces {
    pub config: String,
    pub history: String,
    pub captures: String,
    pub models: String,
    /// Dónde van las API keys (llavero del sistema).
    pub secrets: String,
}

/// El almacén cifrado del sistema donde van las API keys, según `std::env::consts::OS`.
pub fn secrets_place(os: &str) -> &'static str {
    match os {
        "macos" => "el Llavero de macOS (servicio «app.cluer.Cluer»)",
        "windows" => "el Administrador de credenciales de Windows",
        "linux" => "el llavero del escritorio (Secret Service: GNOME Keyring o KWallet)",
        _ => "el almacén de secretos del sistema",
    }
}

/// Un apartado de «Tus datos».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLine {
    pub title: &'static str,
    pub text: String,
    /// `true` si con esta configuración el dato no sale del equipo.
    pub stays_here: bool,
}

/// Qué pasa con cada dato con el asistente `llm` y la transcripción `stt` de ahora.
pub fn data_lines(
    llm: Option<&ProviderInfo>,
    stt: Option<&ProviderInfo>,
    save_captures: bool,
    places: &DataPlaces,
) -> Vec<DataLine> {
    let local = |p: Option<&ProviderInfo>| p.is_some_and(|p| p.kind == ProviderKind::Local);
    let screen = match llm {
        Some(p) if p.kind == ProviderKind::Local => format!(
            "Se toman solo al preguntar (con el botón de pantalla activo) y las lee {} en este equipo: \
             no salen de él.",
            p.name
        ),
        Some(p) => format!(
            "Se toman solo al preguntar (con el botón de pantalla activo) y se envían a {} junto con tu \
             pregunta y la conversación reciente. Puedes preguntar sin captura.",
            p.name
        ),
        None => "Se toman solo al preguntar. Mientras no elijas asistente no se envían a nadie.".into(),
    };
    let audio = match stt {
        Some(p) if p.kind == ProviderKind::Local => format!(
            "El micrófono (Yo) y el audio del sistema (Ellos) se transcriben en este equipo con {}: el \
             audio no sale de él.",
            p.name
        ),
        Some(p) => format!(
            "Durante una sesión, el micrófono (Yo) y el audio del sistema (Ellos) se envían en directo a {}, \
             que devuelve el texto.",
            p.name
        ),
        None => "Solo se escucha durante una sesión.".into(),
    };
    let captures = if save_captures {
        format!("Las capturas enviadas, en {}.", places.captures)
    } else {
        "Las capturas no se guardan (se cambia en Ajustes → Historial).".into()
    };
    vec![
        DataLine { title: "Capturas de pantalla", text: screen, stays_here: llm.is_none() || local(llm) },
        DataLine {
            title: "Audio y transcripción",
            text: format!("{audio} Cluer nunca guarda el audio."),
            stays_here: stt.is_none() || local(stt),
        },
        DataLine {
            title: "Historial",
            text: format!(
                "Transcripciones, preguntas y respuestas se guardan solo en este equipo, en {}. {captures}",
                places.history
            ),
            stays_here: true,
        },
        DataLine {
            title: "API keys",
            text: format!(
                "Cifradas en {}. Nunca en archivos ni en los registros, y cada una solo viaja a su proveedor.",
                places.secrets
            ),
            stays_here: true,
        },
        DataLine {
            title: "Ajustes y modelos locales",
            text: format!(
                "Los ajustes (sin claves) en {}. Los modelos que descargues, en {}.",
                places.config, places.models
            ),
            stays_here: true,
        },
        DataLine {
            title: "Versiones nuevas",
            text:
                "Al abrir y cada 6 horas, Cluer pregunta a GitHub cuál es la última versión. No envía nada \
                   tuyo; si hay una nueva, aparece «Actualizar» y descargarla la decides tú."
                    .into(),
            stays_here: true,
        },
    ]
}

/// Cómo está configurado un proveedor ahora (p. ej. «Ahora: `DeepSeek` · chat (nube) — ✔ API key guardada»).
pub fn setup_status(provider: Option<&ProviderInfo>, model: Option<&str>, has_key: bool) -> (String, bool) {
    let Some(p) = provider else {
        return ("Todavía no hay ninguno elegido.".into(), false);
    };
    let name = model.map_or_else(|| p.name.to_owned(), |m| format!("{} · {m}", p.name));
    let place = if p.kind == ProviderKind::Local { "en este equipo" } else { "nube" };
    let (key, ready) = match (p.needs_api_key, has_key) {
        (false, _) => ("sin API key", true),
        (true, true) => ("✔ API key guardada", true),
        (true, false) => ("✘ falta la API key", false),
    };
    (format!("Ahora: {name} ({place}) — {key}"), ready)
}

/// Nombres de los proveedores disponibles de un tipo (p. ej. «`OpenAI`, Anthropic y Gemini»).
pub fn provider_names(list: &[ProviderInfo], kind: ProviderKind) -> String {
    let names: Vec<&str> = list.iter().filter(|p| p.kind == kind && p.available).map(|p| p.name).collect();
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [init @ .., tail] => format!("{} y {tail}", init.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &'static str, kind: ProviderKind, needs_api_key: bool) -> ProviderInfo {
        ProviderInfo { id: "x", name, kind, needs_api_key, website: "", available: true }
    }

    #[test]
    fn steps_move_and_skip_never_passes_the_data_page() {
        let mut w = Welcome::default();
        assert_eq!(w.position(), "Paso 1 de 5");
        assert!(!w.can_go_back());
        assert_eq!(w.skip(), Move::To(WelcomeStep::Data), "saltar lleva a «Tus datos»");
        assert_eq!(w.skip(), Move::Finished, "ya vista: ahora sí termina");

        let mut w = Welcome::default();
        assert_eq!(w.forward(), Move::To(WelcomeStep::Data));
        assert_eq!(w.forward(), Move::To(WelcomeStep::Permissions));
        assert!(w.can_go_back());
        assert_eq!(w.back(), Move::To(WelcomeStep::Data));
        assert_eq!(w.back(), Move::To(WelcomeStep::Intro));
        assert_eq!(w.back(), Move::To(WelcomeStep::Intro), "no hay nada antes");
        for _ in 0..4 {
            w.forward();
        }
        assert!(w.is_last());
        assert_eq!(w.position(), "Paso 5 de 5");
        assert_eq!(w.step().title(), "La transcripción");
        assert_eq!(w.forward(), Move::Finished);
        assert!(WelcomeStep::ALL.iter().all(|s| !s.title().is_empty()));
    }

    #[test]
    fn data_lines_follow_the_providers() {
        let places = DataPlaces {
            config: "/c".into(),
            history: "/h.db".into(),
            captures: "/cap".into(),
            models: "/m".into(),
            secrets: "el Llavero".into(),
        };
        let cloud = info("DeepSeek", ProviderKind::Cloud, true);
        let soniox = info("Soniox", ProviderKind::Cloud, true);
        let lines = data_lines(Some(&cloud), Some(&soniox), true, &places);
        assert_eq!(lines.len(), 6);
        assert!(lines[5].text.contains("GitHub") && lines[5].text.contains("No envía nada"));
        assert!(lines[0].text.contains("se envían a DeepSeek") && !lines[0].stays_here);
        assert!(
            lines[1].text.contains("en directo a Soniox") && lines[1].text.contains("nunca guarda el audio")
        );
        assert!(!lines[1].stays_here);
        assert!(lines[2].text.contains("/h.db") && lines[2].text.contains("/cap"));
        assert!(lines[3].text.contains("el Llavero"));
        assert!(lines[4].text.contains("/c") && lines[4].text.contains("/m"));
        assert!(lines[2..].iter().all(|l| l.stays_here));

        let ollama = info("Ollama", ProviderKind::Local, false);
        let parakeet = info("Modelo local", ProviderKind::Local, false);
        let lines = data_lines(Some(&ollama), Some(&parakeet), false, &places);
        assert!(lines[0].text.contains("las lee Ollama en este equipo") && lines[0].stays_here);
        assert!(lines[1].text.contains("en este equipo con Modelo local") && lines[1].stays_here);
        assert!(lines[2].text.contains("no se guardan"));

        let lines = data_lines(None, None, true, &places);
        assert!(lines[0].text.contains("Mientras no elijas") && lines[0].stays_here);
        assert!(lines[1].text.starts_with("Solo se escucha") && lines[1].stays_here);
    }

    #[test]
    fn statuses_places_and_names() {
        let cloud = info("DeepSeek", ProviderKind::Cloud, true);
        assert_eq!(
            setup_status(Some(&cloud), Some("chat"), true),
            ("Ahora: DeepSeek · chat (nube) — ✔ API key guardada".into(), true)
        );
        assert_eq!(
            setup_status(Some(&cloud), None, false),
            ("Ahora: DeepSeek (nube) — ✘ falta la API key".into(), false)
        );
        let local = info("Ollama", ProviderKind::Local, false);
        assert!(setup_status(Some(&local), Some("llama3.2"), false).1);
        assert!(setup_status(Some(&local), None, false).0.contains("en este equipo"));
        assert_eq!(setup_status(None, None, false), ("Todavía no hay ninguno elegido.".into(), false));

        for os in ["macos", "windows", "linux", "freebsd"] {
            assert_ne!(secrets_place(os).len(), 0);
        }
        assert!(secrets_place("macos").contains("app.cluer.Cluer"));

        let mut off = info("Viejo", ProviderKind::Cloud, true);
        off.available = false;
        let list = [
            info("OpenAI", ProviderKind::Cloud, true),
            local.clone(),
            info("Anthropic", ProviderKind::Cloud, true),
            off,
            info("Gemini", ProviderKind::Cloud, true),
        ];
        assert_eq!(provider_names(&list, ProviderKind::Cloud), "OpenAI, Anthropic y Gemini");
        assert_eq!(provider_names(&list, ProviderKind::Local), "Ollama");
        assert_eq!(provider_names(&[], ProviderKind::Local), "");
    }
}
