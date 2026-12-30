//! Configuración en `config.toml` (`dirs::config_dir()/cluer`). Nunca guarda secretos.

use std::{collections::BTreeMap, path::PathBuf};

use cluer_domain::{
    AdapterError,
    ports::{AppConfig, ConfigStore, HotkeyAction, HotkeyBinding, LlmSettings, SavedModel, SttSettings},
};
use serde::{Deserialize, Serialize};

/// Forma del archivo. Todo es opcional: un archivo viejo o editado a mano sigue cargando.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct File {
    mode: Option<String>,
    assistant: Family,
    transcription: Family,
    history: History,
    /// `[shortcuts]`: id de la acción → teclas (`""` = desactivado). Solo los cambiados.
    shortcuts: BTreeMap<String, String>,
    welcome: Welcome,
}

/// `[welcome]`: la introducción de la primera vez.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Welcome {
    done: bool,
}

/// `[history]`.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct History {
    save_captures: bool,
}

impl Default for History {
    fn default() -> Self {
        Self { save_captures: true }
    }
}

/// Una familia (asistente o transcripción): predeterminado + lista guardada.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Family {
    provider: Option<String>,
    model: Option<String>,
    languages: Option<Vec<String>>,
    saved: Vec<Saved>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Saved {
    provider: String,
    model: String,
}

fn to_saved(list: &[SavedModel]) -> Vec<Saved> {
    list.iter().map(|m| Saved { provider: m.provider.clone(), model: m.model.clone() }).collect()
}

fn from_saved(list: Vec<Saved>) -> Vec<SavedModel> {
    list.into_iter().map(|m| SavedModel { provider: m.provider, model: m.model }).collect()
}

impl From<&AppConfig> for File {
    fn from(c: &AppConfig) -> Self {
        File {
            mode: c.mode.clone(),
            assistant: Family {
                provider: c.llm.provider.clone(),
                model: c.llm.model.clone(),
                languages: None,
                saved: to_saved(&c.llm_models),
            },
            transcription: Family {
                provider: Some(c.stt.provider.clone()),
                model: c.stt.model.clone(),
                languages: Some(c.stt.language_hints.clone()),
                saved: to_saved(&c.stt_models),
            },
            history: History { save_captures: c.save_captures },
            shortcuts: c.hotkeys.iter().map(|b| (b.action.id().to_owned(), b.keys.clone())).collect(),
            welcome: Welcome { done: c.onboarded },
        }
    }
}

impl From<File> for AppConfig {
    fn from(f: File) -> Self {
        let stt_default = SttSettings::default();
        AppConfig {
            mode: f.mode,
            llm: LlmSettings { provider: f.assistant.provider, model: f.assistant.model },
            llm_models: from_saved(f.assistant.saved),
            stt: SttSettings {
                provider: f.transcription.provider.unwrap_or(stt_default.provider),
                model: f.transcription.model,
                language_hints: f.transcription.languages.unwrap_or(stt_default.language_hints),
            },
            stt_models: from_saved(f.transcription.saved),
            save_captures: f.history.save_captures,
            // Una acción que esta versión no conoce se ignora.
            hotkeys: f
                .shortcuts
                .into_iter()
                .filter_map(|(id, keys)| {
                    HotkeyAction::from_id(&id).map(|action| HotkeyBinding { action, keys })
                })
                .collect(),
            onboarded: f.welcome.done,
        }
    }
}

fn backend(what: &str, e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("{what}: {e}"))
}

#[derive(Debug, Clone)]
pub struct TomlConfigStore {
    path: PathBuf,
}

impl TomlConfigStore {
    /// `config.toml` en la carpeta de configuración del usuario.
    pub fn platform() -> Result<Self, AdapterError> {
        let dir = dirs::config_dir()
            .ok_or_else(|| AdapterError::Unsupported("no hay carpeta de configuración del usuario".into()))?;
        Ok(Self::at(dir.join("cluer").join("config.toml")))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }
}

impl ConfigStore for TomlConfigStore {
    fn load(&self) -> Result<AppConfig, AdapterError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AppConfig::default()),
            Err(e) => return Err(backend("no se pudo leer la configuración", e)),
        };
        let file: File = toml::from_str(&text).map_err(|e| backend("config.toml no es válido", e))?;
        Ok(file.into())
    }

    fn save(&self, config: &AppConfig) -> Result<(), AdapterError> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| backend("no se pudo crear la carpeta", e))?;
        }
        let text =
            toml::to_string_pretty(&File::from(config)).map_err(|e| backend("no se pudo escribir", e))?;
        // Primero a un temporal y luego se renombra: nunca queda un archivo a medias.
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| backend("no se pudo guardar la configuración", e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| backend("no se pudo guardar la configuración", e))
    }

    fn location(&self) -> String {
        self.path.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> TomlConfigStore {
        let dir = std::env::temp_dir().join(format!("cluer-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        TomlConfigStore::at(dir.join("sub").join("config.toml"))
    }

    #[test]
    fn missing_file_gives_defaults_and_round_trips() {
        let s = temp_store("roundtrip");
        assert_eq!(s.load().unwrap(), AppConfig::default());
        let c = AppConfig {
            llm: LlmSettings { provider: Some("gemini".into()), model: Some("gemini-x".into()) },
            stt: SttSettings {
                provider: "soniox".into(),
                model: Some("stt-rt-v5".into()),
                language_hints: vec!["es".into(), "pt".into()],
            },
            mode: Some("meeting".into()),
            llm_models: vec![SavedModel { provider: "gemini".into(), model: "gemini-x".into() }],
            stt_models: vec![SavedModel { provider: "soniox".into(), model: "stt-rt-v5".into() }],
            save_captures: false,
            hotkeys: vec![
                HotkeyBinding { action: HotkeyAction::Ask, keys: "Alt+CmdOrCtrl+Enter".into() },
                HotkeyBinding { action: HotkeyAction::NewChat, keys: String::new() },
            ],
            onboarded: true,
        };
        s.save(&c).unwrap();
        assert_eq!(s.load().unwrap(), c);
        let text = std::fs::read_to_string(&s.path).unwrap();
        assert!(text.contains("[assistant]") && text.contains("provider = \"gemini\""));
        assert!(text.contains("[[assistant.saved]]"));
        assert!(text.contains("save_captures = false"));
        assert!(text.contains("[shortcuts]") && text.contains("new_chat = \"\""));
        assert!(text.contains("[welcome]") && text.contains("done = true"));
        assert!(!text.to_lowercase().contains("api"));
        assert!(s.location().ends_with("config.toml"));
    }

    #[test]
    fn partial_and_broken_files() {
        let s = temp_store("partial");
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        std::fs::write(&s.path, "[assistant]\nmodel = \"m\"\n").unwrap();
        let c = s.load().unwrap();
        assert_eq!(c.llm.model.as_deref(), Some("m"));
        assert!(!c.onboarded, "un archivo sin [welcome] muestra la introducción");
        assert_eq!(c.stt, SttSettings::default());
        assert!(c.save_captures, "sin [history], las capturas se guardan");
        std::fs::write(&s.path, "[shortcuts]\nask = \"Alt+KeyA\"\nfuture_action = \"Alt+KeyB\"\n").unwrap();
        let c = s.load().unwrap();
        assert_eq!(c.hotkeys, vec![HotkeyBinding { action: HotkeyAction::Ask, keys: "Alt+KeyA".into() }]);
        std::fs::write(&s.path, "esto no es toml [").unwrap();
        assert!(matches!(s.load(), Err(AdapterError::Backend(m)) if m.contains("no es válido")));
        // Un directorio en lugar de archivo no se puede leer.
        let d = temp_store("dir");
        std::fs::create_dir_all(&d.path).unwrap();
        assert!(d.load().is_err());
        assert!(d.save(&AppConfig::default()).is_err());
        assert!(TomlConfigStore::platform().is_ok());
    }
}
