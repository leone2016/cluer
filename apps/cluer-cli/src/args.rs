//! Interpretación de argumentos (sin dependencias, con tests).

use cluer_domain::ports::{LlmSettings, SttSettings};

#[derive(Debug, PartialEq)]
pub(crate) enum Source {
    Microphone,
    Wav(String),
}

/// Familia de proveedores sobre la que actúa un comando de claves.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Family {
    Stt,
    Llm,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Help,
    /// Estado de los permisos del sistema y cómo darlos.
    Permissions,
    ListProviders(Family),
    SaveKey(Family, String),
    DeleteKey(Family, String),
    Test {
        settings: SttSettings,
        source: Source,
    },
    Ask {
        settings: LlmSettings,
        question: String,
        screenshot: bool,
    },
}

pub(crate) const USAGE: &str = "\
uso: cluer-cli <stt|llm> <comando>  ·  cluer-cli permisos

  permisos                             estado de los permisos del sistema y cómo darlos

  Transcripción (stt) y asistente (llm):
  <stt|llm> proveedores                lista los proveedores y si tienen clave
  <stt|llm> guardar-clave <proveedor>  guarda la API key en el llavero del sistema (se pide sin mostrarla)
  <stt|llm> borrar-clave <proveedor>   borra la API key guardada

  stt probar [opciones]                transcribe en tiempo real hasta pulsar Ctrl+C
      --proveedor <id>                 por defecto: soniox
      --modelo <id>                    p. ej. whisper-small (local); por defecto: el recomendado
      --idiomas <es,en>                idiomas esperados, por defecto: es,en
      --wav <archivo>                  usa un archivo WAV en lugar del micrófono

  llm preguntar [opciones] <texto>     pregunta al asistente (con captura de pantalla)
      --proveedor <id>                 por defecto: el primero con clave guardada
      --modelo <nombre>                por defecto: el recomendado del proveedor
      --sin-captura                    no adjunta la pantalla
";

fn family(name: &str) -> Option<Family> {
    match name {
        "stt" => Some(Family::Stt),
        "llm" => Some(Family::Llm),
        _ => None,
    }
}

pub(crate) fn parse(args: &[String]) -> Result<Command, String> {
    let rest: Vec<&str> = args.iter().map(String::as_str).collect();
    let unknown = || format!("comando no reconocido: {}", args.join(" "));
    match rest.as_slice() {
        [] | ["ayuda" | "-h" | "--help" | "stt" | "llm"] => Ok(Command::Help),
        ["permisos"] => Ok(Command::Permissions),
        ["stt", "probar", opts @ ..] => parse_test(opts),
        ["llm", "preguntar", opts @ ..] => parse_ask(opts),
        [fam, cmd, more @ ..] => {
            let f = family(fam).ok_or_else(unknown)?;
            match (*cmd, more) {
                ("proveedores", []) => Ok(Command::ListProviders(f)),
                ("guardar-clave", [id]) => Ok(Command::SaveKey(f, (*id).to_string())),
                ("borrar-clave", [id]) => Ok(Command::DeleteKey(f, (*id).to_string())),
                _ => Err(unknown()),
            }
        }
        _ => Err(unknown()),
    }
}

fn parse_ask(opts: &[&str]) -> Result<Command, String> {
    let mut settings = LlmSettings::default();
    let mut screenshot = true;
    let mut words = vec![];
    let mut it = opts.iter();
    while let Some(arg) = it.next() {
        match *arg {
            "--sin-captura" => screenshot = false,
            "--proveedor" | "--modelo" => {
                let v = (*it.next().ok_or_else(|| format!("falta el valor de {arg}"))?).to_string();
                if *arg == "--proveedor" { settings.provider = Some(v) } else { settings.model = Some(v) }
            }
            other if other.starts_with("--") => return Err(format!("opción desconocida: {other}")),
            word => words.push(word),
        }
    }
    if words.is_empty() {
        return Err("falta la pregunta".into());
    }
    Ok(Command::Ask { settings, question: words.join(" "), screenshot })
}

fn parse_test(opts: &[&str]) -> Result<Command, String> {
    let mut settings = SttSettings::default();
    let mut source = Source::Microphone;
    let mut it = opts.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("falta el valor de {flag}"))?;
        match *flag {
            "--proveedor" => settings.provider = (*value).to_string(),
            "--modelo" => settings.model = Some((*value).to_string()),
            "--idiomas" => {
                settings.language_hints =
                    value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
            }
            "--wav" => source = Source::Wav((*value).to_string()),
            other => return Err(format!("opción desconocida: {other}")),
        }
    }
    Ok(Command::Test { settings, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Command, String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn parses_commands() {
        assert_eq!(p(""), Ok(Command::Help));
        assert_eq!(p("permisos"), Ok(Command::Permissions));
        assert!(p("permisos x").is_err());
        assert_eq!(p("stt proveedores"), Ok(Command::ListProviders(Family::Stt)));
        assert_eq!(p("llm proveedores"), Ok(Command::ListProviders(Family::Llm)));
        assert_eq!(p("stt guardar-clave soniox"), Ok(Command::SaveKey(Family::Stt, "soniox".into())));
        assert_eq!(p("llm borrar-clave gemini"), Ok(Command::DeleteKey(Family::Llm, "gemini".into())));
        assert!(p("stt volar").is_err());
        assert!(p("tts proveedores").is_err());
        assert!(p("llm guardar-clave").is_err());
        assert!(p("x").is_err());
    }

    #[test]
    fn parses_ask_options() {
        let Ok(Command::Ask { settings, question, screenshot }) =
            p("llm preguntar --proveedor deepseek --modelo m1 --sin-captura ¿qué hay en pantalla?")
        else {
            panic!("esperaba Ask");
        };
        assert_eq!(settings, LlmSettings { provider: Some("deepseek".into()), model: Some("m1".into()) });
        assert_eq!(question, "¿qué hay en pantalla?");
        assert!(!screenshot);
        assert!(matches!(p("llm preguntar hola"), Ok(Command::Ask { screenshot: true, .. })));
        assert!(p("llm preguntar").is_err());
        assert!(p("llm preguntar --modelo").is_err());
        assert!(p("llm preguntar --rapido hola").is_err());
    }

    #[test]
    fn parses_test_options() {
        let Ok(Command::Test { settings, source }) =
            p("stt probar --idiomas es,,pt --wav a.wav --proveedor x --modelo m")
        else {
            panic!("esperaba Test");
        };
        assert_eq!(settings.language_hints, ["es", "pt"]);
        assert_eq!(settings.provider, "x");
        assert_eq!(settings.model.as_deref(), Some("m"));
        assert_eq!(source, Source::Wav("a.wav".into()));
        assert!(matches!(p("stt probar"), Ok(Command::Test { source: Source::Microphone, .. })));
        assert!(p("stt probar --wav").is_err());
        assert!(p("stt probar --rapido si").is_err());
    }
}
