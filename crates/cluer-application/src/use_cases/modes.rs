//! Editor de modos: borrador del formulario, validación e ids estables.

use cluer_domain::model::{Mode, ModeId, ScreenshotPolicy};

/// Largo máximo del nombre (cabe en el menú).
pub const NAME_MAX_CHARS: usize = 40;
/// Largo máximo de un documento de contexto: va entero en cada pregunta.
pub const DOC_MAX_CHARS: usize = 60_000;

/// Opciones de captura, en el orden del desplegable.
pub const SCREENSHOT_CHOICES: [ScreenshotPolicy; 3] =
    [ScreenshotPolicy::Never, ScreenshotPolicy::OnAsk, ScreenshotPolicy::Always];

pub fn screenshot_label(p: ScreenshotPolicy) -> &'static str {
    match p {
        ScreenshotPolicy::Never => "Nunca",
        ScreenshotPolicy::OnAsk => "Al preguntar",
        ScreenshotPolicy::Always => "Siempre (también en las sugerencias)",
    }
}

/// Lo que hay en el formulario (sin id: lo pone `finish`).
#[derive(Debug, Clone, PartialEq)]
pub struct ModeDraft {
    pub name: String,
    pub system_prompt: String,
    pub docs: Vec<(String, String)>,
    pub auto_suggest: bool,
    pub screenshot: ScreenshotPolicy,
}

impl ModeDraft {
    /// Formulario vacío para un modo nuevo.
    pub fn blank() -> Self {
        Self {
            name: String::new(),
            system_prompt: String::new(),
            docs: vec![],
            auto_suggest: false,
            screenshot: ScreenshotPolicy::OnAsk,
        }
    }

    pub fn of(m: &Mode) -> Self {
        Self {
            name: m.name.clone(),
            system_prompt: m.system_prompt.clone(),
            docs: m.context_docs.clone(),
            auto_suggest: m.auto_suggest,
            screenshot: m.screenshot,
        }
    }

    /// Añade un documento; falla si falta el nombre o el texto, o si es demasiado largo.
    pub fn add_doc(&mut self, name: &str, text: &str) -> Result<(), String> {
        let (name, text) = (name.trim(), text.trim());
        if name.is_empty() || text.is_empty() {
            return Err("El documento necesita un nombre y un texto.".into());
        }
        let len = text.chars().count();
        if len > DOC_MAX_CHARS {
            return Err(format!(
                "El documento es demasiado largo ({len} caracteres; máximo {DOC_MAX_CHARS}): va entero en cada pregunta."
            ));
        }
        self.docs.push((name.to_owned(), text.to_owned()));
        Ok(())
    }

    pub fn remove_doc(&mut self, i: usize) {
        if i < self.docs.len() {
            self.docs.remove(i);
        }
    }
}

/// Extensiones que se pueden cargar como documento (texto plano). PDF y DOCX, más adelante.
pub const DOC_FILE_EXTENSIONS: [&str; 4] = ["txt", "md", "markdown", "text"];

/// Un archivo elegido por el usuario → (nombre, texto) del documento. El nombre es el del archivo
/// sin extensión. Se rechaza lo que no es texto UTF-8 o es demasiado grande para ir en cada pregunta.
pub fn doc_from_file(file_name: &str, bytes: &[u8]) -> Result<(String, String), String> {
    let path = std::path::Path::new(file_name);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !DOC_FILE_EXTENSIONS.contains(&ext.as_str()) {
        return Err(format!("Por ahora solo se pueden cargar archivos .txt y .md (este es {file_name:?})."));
    }
    // Cada carácter ocupa como mucho 4 bytes: más de eso seguro que no cabe.
    if bytes.len() > 4 * DOC_MAX_CHARS {
        return Err(format!(
            "El archivo es demasiado grande (máximo {DOC_MAX_CHARS} caracteres): va entero en cada pregunta."
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| format!("{file_name:?} no es texto UTF-8."))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or(file_name).trim().to_owned();
    Ok((name, text.to_owned()))
}

/// Texto corto bajo un documento: `1 234 caracteres`.
pub fn doc_size(text: &str) -> String {
    let n = text.chars().count();
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(c);
    }
    format!("{grouped} {}", if n == 1 { "carácter" } else { "caracteres" })
}

/// Id a partir del nombre: minúsculas, sin acentos ni símbolos, sin repetir otro.
pub fn new_id(name: &str, existing: &[Mode]) -> ModeId {
    let mut slug = String::new();
    for c in name.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || !slug.ends_with('-') {
            slug.push(c);
        }
    }
    let base = match slug.trim_matches('-') {
        "" => "modo".to_owned(),
        s => s.to_owned(),
    };
    let taken =
        |id: &str| existing.iter().any(|m| m.id.0 == id) || Mode::builtin(&ModeId(id.into())).is_some();
    let mut id = base.clone();
    let mut n = 2;
    while taken(&id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    ModeId(id)
}

/// Valida el borrador y lo convierte en modo. `id` = el que se edita (`None` = nuevo).
pub fn finish(id: Option<&ModeId>, draft: &ModeDraft, existing: &[Mode]) -> Result<Mode, String> {
    let name = draft.name.trim();
    if name.is_empty() {
        return Err("Ponle un nombre al modo.".into());
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(format!("El nombre es demasiado largo (máximo {NAME_MAX_CHARS} caracteres)."));
    }
    if draft.system_prompt.trim().is_empty() {
        return Err("Escribe las instrucciones del modo: qué debe hacer el asistente.".into());
    }
    let same_name = existing.iter().any(|m| Some(&m.id) != id && m.name.trim().eq_ignore_ascii_case(name));
    if same_name {
        return Err(format!("Ya hay un modo llamado «{name}»."));
    }
    Ok(Mode {
        id: id.cloned().unwrap_or_else(|| new_id(name, existing)),
        name: name.to_owned(),
        system_prompt: draft.system_prompt.trim().to_owned(),
        context_docs: draft.docs.clone(),
        auto_suggest: draft.auto_suggest,
        screenshot: draft.screenshot,
    })
}

/// Qué se puede hacer con un modo además de guardarlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    /// Propio: se borra.
    Delete,
    /// De fábrica cambiado: vuelve al original.
    Reset,
    /// De fábrica sin cambios (o nuevo): nada.
    None,
}

pub fn removal(m: Option<&Mode>) -> Removal {
    match m {
        None => Removal::None,
        Some(m) => match Mode::builtin(&m.id) {
            None => Removal::Delete,
            Some(original) if &original != m => Removal::Reset,
            Some(_) => Removal::None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(name: &str) -> ModeDraft {
        ModeDraft { name: name.into(), system_prompt: "Ayuda".into(), ..ModeDraft::blank() }
    }

    #[test]
    fn ids_are_clean_and_unique() {
        let all = Mode::builtins();
        assert_eq!(new_id("Entrevista Técnica!", &all), ModeId("entrevista-tecnica".into()));
        assert_eq!(new_id("  ¿Ñandú?  ", &all), ModeId("nandu".into()));
        assert_eq!(new_id("***", &all), ModeId("modo".into()));
        assert_eq!(new_id("General", &all), ModeId("general-2".into()));
        let mut more = all.clone();
        more.push(Mode { id: ModeId("general-2".into()), ..all[0].clone() });
        assert_eq!(new_id("general", &more), ModeId("general-3".into()));
        // Aunque no estén en la lista, los ids de fábrica están reservados.
        assert_eq!(new_id("Sales", &[]), ModeId("sales-2".into()));
    }

    #[test]
    fn finish_validates() {
        let all = Mode::builtins();
        assert!(finish(None, &draft("  "), &all).unwrap_err().contains("nombre"));
        assert!(finish(None, &draft(&"x".repeat(41)), &all).unwrap_err().contains("largo"));
        let no_prompt = ModeDraft { system_prompt: " ".into(), ..draft("Nuevo") };
        assert!(finish(None, &no_prompt, &all).unwrap_err().contains("instrucciones"));
        assert!(finish(None, &draft("reunión"), &all).unwrap_err().contains("Ya hay"));
        assert!(finish(None, &draft("ventas"), &all).unwrap_err().contains("Ya hay"));
        // Editar uno sin cambiarle el nombre no choca consigo mismo.
        let sales = &all[2];
        let edited = finish(Some(&sales.id), &ModeDraft::of(sales), &all).unwrap();
        assert_eq!(&edited, sales);
        let new = finish(None, &ModeDraft { auto_suggest: true, ..draft(" Entrevista ") }, &all).unwrap();
        assert_eq!(
            (new.id.0.as_str(), new.name.as_str(), new.auto_suggest),
            ("entrevista", "Entrevista", true)
        );
    }

    #[test]
    fn docs_are_checked() {
        let mut d = ModeDraft::blank();
        assert!(d.add_doc(" ", "texto").is_err());
        assert!(d.add_doc("CV", "  ").is_err());
        assert!(d.add_doc("CV", &"a".repeat(DOC_MAX_CHARS + 1)).unwrap_err().contains("largo"));
        d.add_doc(" CV ", " Rust ").unwrap();
        assert_eq!(d.docs, [("CV".to_owned(), "Rust".to_owned())]);
        d.remove_doc(5);
        assert_eq!(d.docs.len(), 1);
        d.remove_doc(0);
        assert_eq!(d.docs.len(), 0);
    }

    #[test]
    fn sizes_and_labels() {
        assert_eq!(doc_size("a"), "1 carácter");
        assert_eq!(doc_size(&"a".repeat(1234)), "1 234 caracteres");
        assert_eq!(doc_size(&"a".repeat(123_456)), "123 456 caracteres");
        assert_eq!(doc_size(""), "0 caracteres");
        for p in SCREENSHOT_CHOICES {
            assert_ne!(screenshot_label(p).len(), 0);
        }
    }

    #[test]
    fn removal_depends_on_origin() {
        let general = Mode::builtins().remove(0);
        assert_eq!(removal(None), Removal::None);
        assert_eq!(removal(Some(&general)), Removal::None);
        let edited = Mode { name: "Otro".into(), ..general.clone() };
        assert_eq!(removal(Some(&edited)), Removal::Reset);
        let mine = Mode { id: ModeId("mio".into()), ..general };
        assert_eq!(removal(Some(&mine)), Removal::Delete);
    }

    #[test]
    fn documents_load_from_text_files() {
        let (name, text) = doc_from_file("CV Ana.md", "\u{feff}# Ana\nRust".as_bytes()).unwrap();
        assert_eq!((name.as_str(), text.as_str()), ("CV Ana", "# Ana\nRust"));
        assert_eq!(doc_from_file("notas.TXT", b"hola").unwrap().0, "notas");
        assert!(doc_from_file("informe.pdf", b"%PDF").unwrap_err().contains(".txt"));
        assert!(doc_from_file("sin_extension", b"x").is_err());
        assert!(doc_from_file("raro.txt", &[0xff, 0xfe, 0x00]).unwrap_err().contains("UTF-8"));
        assert!(
            doc_from_file("enorme.md", &vec![b'a'; 4 * DOC_MAX_CHARS + 1]).unwrap_err().contains("grande")
        );
        // Pasa el filtro de bytes pero no el de caracteres: lo rechaza `add_doc` al añadirlo.
        let (n, t) = doc_from_file("largo.txt", &vec![b'a'; DOC_MAX_CHARS + 1]).unwrap();
        assert!(ModeDraft::blank().add_doc(&n, &t).is_err());
    }
}
