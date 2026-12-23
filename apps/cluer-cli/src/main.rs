//! `cluer-cli`: gestionar API keys y probar la transcripción sin la interfaz gráfica.

mod args;
mod commands;
mod wav;

use std::{io::Write, process::ExitCode, sync::Arc, time::Duration};

use cluer_application::SttCatalog;
use cluer_secrets::KeyringSecretStore;

use crate::args::Command;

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
    let secrets = KeyringSecretStore::platform().map_err(|e| e.to_string())?;
    let catalog = SttCatalog::new(cluer_stt::providers(), Arc::new(secrets));
    match command {
        Command::Help => Ok(()),
        Command::ListProviders => commands::list(&catalog, out),
        Command::SaveKey(id) => {
            let key = commands::read_key(&mut std::io::stdin().lock())?;
            commands::save_key(&catalog, &id, &key, out)
        }
        Command::DeleteKey(id) => commands::delete_key(&catalog, &id, out),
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
    }
}
