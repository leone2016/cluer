//! Modos en `modes.toml` (`dirs::config_dir()/cluer`): los propios y los de fábrica editados.
//! Se puede editar a mano; un archivo con campos de menos sigue cargando.

use std::path::PathBuf;

use cluer_domain::{
    AdapterError,
    model::{Mode, ModeId, ScreenshotPolicy},
    ports::ModeRepository,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct File {
    modes: Vec<Entry>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Entry {
    id: String,
    name: String,
    prompt: String,
    auto_suggest: bool,
    /// `never`, `on_ask` o `always`.
    screenshot: String,
    docs: Vec<Doc>,
}

impl Default for Entry {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            prompt: String::new(),
            auto_suggest: false,
            screenshot: "on_ask".into(),
            docs: vec![],
        }
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
struct Doc {
    name: String,
    text: String,
}

fn policy_name(p: ScreenshotPolicy) -> &'static str {
    match p {
        ScreenshotPolicy::Never => "never",
        ScreenshotPolicy::OnAsk => "on_ask",
        ScreenshotPolicy::Always => "always",
    }
}

fn policy(name: &str) -> ScreenshotPolicy {
    match name {
        "never" => ScreenshotPolicy::Never,
        "always" => ScreenshotPolicy::Always,
        _ => ScreenshotPolicy::OnAsk,
    }
}

impl From<&Mode> for Entry {
    fn from(m: &Mode) -> Self {
        Entry {
            id: m.id.0.clone(),
            name: m.name.clone(),
            prompt: m.system_prompt.clone(),
            auto_suggest: m.auto_suggest,
            screenshot: policy_name(m.screenshot).into(),
            docs: m
                .context_docs
                .iter()
                .map(|(name, text)| Doc { name: name.clone(), text: text.clone() })
                .collect(),
        }
    }
}

impl From<Entry> for Mode {
    fn from(e: Entry) -> Self {
        Mode {
            id: ModeId(e.id),
            name: e.name,
            system_prompt: e.prompt,
            context_docs: e.docs.into_iter().map(|d| (d.name, d.text)).collect(),
            auto_suggest: e.auto_suggest,
            screenshot: policy(&e.screenshot),
        }
    }
}

fn backend(what: &str, e: impl std::fmt::Display) -> AdapterError {
    AdapterError::Backend(format!("{what}: {e}"))
}

#[derive(Debug, Clone)]
pub struct TomlModeStore {
    path: PathBuf,
}

impl TomlModeStore {
    /// `modes.toml` en la carpeta de configuración del usuario.
    pub fn platform() -> Result<Self, AdapterError> {
        let dir = dirs::config_dir()
            .ok_or_else(|| AdapterError::Unsupported("no hay carpeta de configuración del usuario".into()))?;
        Ok(Self::at(dir.join("cluer").join("modes.toml")))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// Dónde se guarda, para mostrarlo.
    pub fn location(&self) -> String {
        self.path.display().to_string()
    }

    /// Solo lo guardado (sin los de fábrica sin tocar). Las entradas sin id se ignoran.
    fn saved(&self) -> Result<Vec<Mode>, AdapterError> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(backend("no se pudieron leer los modos", e)),
        };
        let file: File = toml::from_str(&text).map_err(|e| backend("modes.toml no es válido", e))?;
        Ok(file.modes.into_iter().filter(|e| !e.id.is_empty()).map(Mode::from).collect())
    }

    fn write(&self, modes: &[Mode]) -> Result<(), AdapterError> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| backend("no se pudo crear la carpeta", e))?;
        }
        let file = File { modes: modes.iter().map(Entry::from).collect() };
        let text =
            toml::to_string_pretty(&file).map_err(|e| backend("no se pudieron escribir los modos", e))?;
        // Primero a un temporal y luego se renombra: nunca queda un archivo a medias.
        let tmp = self.path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| backend("no se pudieron guardar los modos", e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| backend("no se pudieron guardar los modos", e))
    }
}

impl ModeRepository for TomlModeStore {
    fn all(&self) -> Result<Vec<Mode>, AdapterError> {
        Ok(Mode::with_builtins(self.saved()?))
    }

    fn save(&self, m: &Mode) -> Result<(), AdapterError> {
        let mut modes = self.saved()?;
        match modes.iter_mut().find(|x| x.id == m.id) {
            Some(slot) => slot.clone_from(m),
            None => modes.push(m.clone()),
        }
        self.write(&modes)
    }

    fn delete(&self, id: &ModeId) -> Result<(), AdapterError> {
        let mut modes = self.saved()?;
        modes.retain(|m| &m.id != id);
        self.write(&modes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> TomlModeStore {
        let dir = std::env::temp_dir().join(format!("cluer-modes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        TomlModeStore::at(dir.join("sub").join("modes.toml"))
    }

    fn mine() -> Mode {
        Mode {
            id: ModeId("entrevista".into()),
            name: "Entrevista".into(),
            system_prompt: "Ayúdame en la entrevista.\nSé breve.".into(),
            context_docs: vec![("CV".into(), "Rust, 5 años\n\"comillas\"".into())],
            auto_suggest: true,
            screenshot: ScreenshotPolicy::Always,
        }
    }

    #[test]
    fn saves_edits_and_deletes() {
        let s = temp_store("crud");
        assert_eq!(s.all().unwrap(), Mode::builtins());
        s.save(&mine()).unwrap();
        let mut general = Mode::builtins().remove(0);
        general.screenshot = ScreenshotPolicy::Never;
        s.save(&general).unwrap();
        let all = s.all().unwrap();
        assert_eq!(all.len(), Mode::builtins().len() + 1);
        assert_eq!(all[0], general, "el de fábrica editado sigue primero");
        assert_eq!(all.last(), Some(&mine()));
        // Reemplazar por id.
        let renamed = Mode { name: "Entrevista técnica".into(), ..mine() };
        s.save(&renamed).unwrap();
        assert_eq!(s.all().unwrap().last(), Some(&renamed));
        // Borrar el de fábrica editado lo devuelve al original.
        s.delete(&general.id).unwrap();
        assert_eq!(s.all().unwrap()[0], Mode::builtins()[0]);
        s.delete(&renamed.id).unwrap();
        assert_eq!(s.all().unwrap(), Mode::builtins());
        let text = std::fs::read_to_string(&s.path).unwrap();
        assert!(!text.contains("entrevista"));
        assert!(s.location().ends_with("modes.toml"));
        assert!(TomlModeStore::platform().is_ok());
    }

    #[test]
    fn hand_edited_and_broken_files() {
        let s = temp_store("hand");
        std::fs::create_dir_all(s.path.parent().unwrap()).unwrap();
        let text =
            "[[modes]]\nid = \"x\"\nname = \"X\"\nscreenshot = \"never\"\n\n[[modes]]\nname = \"sin id\"\n";
        std::fs::write(&s.path, text).unwrap();
        let last = s.all().unwrap().pop().unwrap();
        assert_eq!(last.id, ModeId("x".into()));
        assert_eq!(last.screenshot, ScreenshotPolicy::Never);
        assert!(!last.auto_suggest && last.context_docs.is_empty());
        assert_eq!(s.all().unwrap().len(), Mode::builtins().len() + 1, "la entrada sin id se ignora");
        assert_eq!(policy("rara"), ScreenshotPolicy::OnAsk);
        std::fs::write(&s.path, "no es toml [").unwrap();
        assert!(matches!(s.all(), Err(AdapterError::Backend(m)) if m.contains("no es válido")));
        assert!(s.save(&mine()).is_err());
        let d = temp_store("dir");
        std::fs::create_dir_all(&d.path).unwrap();
        assert!(d.all().is_err());
    }

    #[test]
    fn unwritable_folder_fails() {
        let s = temp_store("ro");
        // El "directorio" es un archivo: no se puede crear la carpeta.
        std::fs::create_dir_all(s.path.parent().unwrap().parent().unwrap()).unwrap();
        std::fs::write(s.path.parent().unwrap(), "x").unwrap();
        assert!(s.save(&mine()).is_err());
    }
}
