//! `cluer-cli`: gestionar API keys y probar la transcripción sin la interfaz gráfica.

mod args;
mod ask;
mod commands;
mod wav;

use std::{io::Write, process::ExitCode, sync::Arc, time::Duration};

use cluer_application::{LlmCatalog, SttCatalog};
use cluer_secrets::KeyringSecretStore;

use crate::args::{Command, Family};

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut out = std::io::stdout();
    match run(&argv, &mut out).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "error: {e}");
            ExitCode::FAILURE
        }
    }
}

async fn run(argv: &[String], out: &mut dyn Write) -> Result<(), String> {
    let command = args::parse(argv)?;
    if command == Command::Help {
        return write!(out, "{}", args::USAGE).map_err(|e| e.to_string());
    }
    let checker = cluer_permissions::platform_checker();
    if command == Command::Permissions {
        let report = cluer_application::use_cases::permissions::report(&*checker);
        return write!(out, "{report}").map_err(|e| e.to_string());
    }
    if let Some(warning) = commands::preflight(&*checker, &command) {
        writeln!(out, "{warning}").map_err(|e| e.to_string())?;
    }
    let secrets: Arc<KeyringSecretStore> =
        Arc::new(KeyringSecretStore::platform().map_err(|e| e.to_string())?);
    let catalog = SttCatalog::new(cluer_stt::providers(), secrets.clone());
    let llm = LlmCatalog::new(cluer_llm::providers(), secrets);
    match command {
        Command::Help | Command::Permissions => Ok(()),
        Command::ListProviders(Family::Stt) => commands::list(&catalog, out),
        Command::ListProviders(Family::Llm) => commands::list(&llm, out),
        Command::SaveKey(family, id) => {
            let key = commands::read_key(&mut std::io::stdin().lock())?;
            match family {
                Family::Stt => commands::save_key(&catalog, &id, &key, out),
                Family::Llm => commands::save_key(&llm, &id, &key, out),
            }
        }
        Command::DeleteKey(Family::Stt, id) => commands::delete_key(&catalog, &id, out),
        Command::DeleteKey(Family::Llm, id) => commands::delete_key(&llm, &id, out),
        Command::Ask { settings, question, screenshot } => {
            ask::ask(&llm, cluer_screen::platform_capturer(), &settings, &question, screenshot, out).await
        }
        Command::Test { settings, source } => {
            let stop = async {
                let _ = tokio::signal::ctrl_c().await;
            };
            commands::test(&catalog, &settings, &source, Duration::from_millis(100), stop, out).await
        }
    }
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn help_and_unknown_commands() {
        let mut out = vec![];
        super::run(&[], &mut out).await.unwrap();
        assert!(String::from_utf8(out).unwrap().contains("guardar-clave"));
        assert!(super::run(&["x".into()], &mut vec![]).await.is_err());
        let mut out = vec![];
        super::run(&["permisos".into()], &mut out).await.unwrap();
        assert_ne!(out, [] as [u8; 0]);
    }
}
