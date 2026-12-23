//! Interpretación de argumentos (sin dependencias, con tests).

use cluer_domain::ports::SttSettings;

#[derive(Debug, PartialEq)]
pub(crate) enum Source {
    Microphone,
    Wav(String),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Help,
    ListProviders,
    SaveKey(String),
    DeleteKey(String),
    Test { settings: SttSettings, source: Source },
}

pub(crate) const USAGE: &str = "\
uso: cluer-cli stt <comando>

  proveedores                    lista los proveedores de transcripción
  guardar-clave <proveedor>      guarda la API key en el llavero del sistema (se pide sin mostrarla)
  borrar-clave <proveedor>       borra la API key guardada
  probar [opciones]              transcribe en tiempo real hasta pulsar Ctrl+C
      --proveedor <id>           por defecto: soniox
      --idiomas <es,en>          idiomas esperados, por defecto: es,en
      --wav <archivo>            usa un archivo WAV en lugar del micrófono
";

pub(crate) fn parse(args: &[String]) -> Result<Command, String> {
    let rest: Vec<&str> = args.iter().map(String::as_str).collect();
    match rest.as_slice() {
        [] | ["ayuda" | "-h" | "--help" | "stt"] => Ok(Command::Help),
        ["stt", "proveedores"] => Ok(Command::ListProviders),
        ["stt", "guardar-clave", id] => Ok(Command::SaveKey((*id).to_string())),
        ["stt", "borrar-clave", id] => Ok(Command::DeleteKey((*id).to_string())),
        ["stt", "probar", opts @ ..] => parse_test(opts),
        _ => Err(format!("comando no reconocido: {}", args.join(" "))),
    }
}

fn parse_test(opts: &[&str]) -> Result<Command, String> {
    let mut settings = SttSettings::default();
    let mut source = Source::Microphone;
    let mut it = opts.iter();
    while let Some(flag) = it.next() {
        let value = it.next().ok_or_else(|| format!("falta el valor de {flag}"))?;
        match *flag {
            "--proveedor" => settings.provider = (*value).to_string(),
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
        assert_eq!(p("stt proveedores"), Ok(Command::ListProviders));
        assert_eq!(p("stt guardar-clave soniox"), Ok(Command::SaveKey("soniox".into())));
        assert_eq!(p("stt borrar-clave soniox"), Ok(Command::DeleteKey("soniox".into())));
        assert!(p("stt volar").is_err());
    }

    #[test]
    fn parses_test_options() {
        let Ok(Command::Test { settings, source }) =
            p("stt probar --idiomas es,,pt --wav a.wav --proveedor x")
        else {
            panic!("esperaba Test");
        };
        assert_eq!(settings.language_hints, ["es", "pt"]);
        assert_eq!(settings.provider, "x");
        assert_eq!(source, Source::Wav("a.wav".into()));
        assert!(matches!(p("stt probar"), Ok(Command::Test { source: Source::Microphone, .. })));
        assert!(p("stt probar --wav").is_err());
        assert!(p("stt probar --rapido si").is_err());
    }
}
