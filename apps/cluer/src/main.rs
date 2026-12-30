//! Composition root de Cluer: el ÚNICO lugar que conoce las implementaciones concretas.
//! Cambiar un adaptador (p. ej. otro STT) = cambiar una línea aquí.

// Windows: la versión final es una app de ventana, sin consola negra detrás. En desarrollo
// (`cargo run`, sin --release) se deja la consola para ver los logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::sync::Arc;

use cluer_application::{
    LlmCatalog, SessionController, SttCatalog,
    use_cases::onboarding::{DataPlaces, secrets_place},
};
use cluer_domain::ports::{AppConfig, ConfigStore, ModeRepository};
use cluer_secrets::KeyringSecretStore;
use cluer_storage::{FileCaptureStore, InMemoryStore, SqliteSessionStore, TomlConfigStore, TomlModeStore};
use cluer_ui::AppDeps;

#[cfg(target_os = "macos")]
mod bundle;

/// Versión del build: el tag del release (`CLUER_VERSION`, lo pone `cargo xtask bundle` o el
/// workflow de release) o, en desarrollo, la del workspace con `-dev`.
const VERSION: &str = match option_env!("CLUER_VERSION") {
    Some(v) => v,
    None => concat!(env!("CARGO_PKG_VERSION"), "-dev"),
};

fn main() -> std::process::ExitCode {
    // Lo primero, antes de crear hilos: dentro de Cluer.app, GTK usa los recursos del bundle.
    #[cfg(target_os = "macos")]
    let bundled = bundle::prepare();
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    #[cfg(target_os = "macos")]
    match bundled {
        Some(Ok(res)) => tracing::info!(recursos = %res.display(), "arrancando desde Cluer.app"),
        Some(Err(e)) => tracing::error!(error = %e, "Cluer.app incompleta: los iconos pueden no verse"),
        None => {}
    }

    // Sin icono en el Dock desde el principio, antes de que exista la ventana: en macOS solo las
    // apps "accesorio" pueden mostrarse sobre otra app a pantalla completa, y se decide al mostrarla.
    let cloak: Arc<dyn cluer_domain::ports::WindowCloak> = Arc::from(cluer_cloak::platform_cloak());
    let nowhere =
        cluer_domain::ports::WindowRef { title: String::new(), raw: cluer_domain::ports::RawWindow::Unknown };
    if let Err(e) = cloak.set_hidden_from_taskbar(&nowhere, true) {
        tracing::debug!(error = %e, "no se pudo ocultar del Dock al arrancar");
    }

    let mode_repo: Box<dyn ModeRepository> = match TomlModeStore::platform() {
        Ok(s) => {
            tracing::info!(path = %s.location(), "modos");
            Box::new(s)
        }
        Err(e) => {
            tracing::error!(error = %e, "sin carpeta para los modos: se guardan solo en memoria");
            Box::new(InMemoryStore::default())
        }
    };
    let modes = mode_repo.all().unwrap_or_else(|e| {
        // Un modes.toml roto no impide arrancar: se usan los de fábrica.
        tracing::error!(error = %e, "no se pudieron cargar los modos");
        cluer_domain::model::Mode::builtins()
    });

    let mic = cluer_audio::microphone_source();
    let system = cluer_audio::system_audio_source();
    tracing::info!(mic = mic.backend_name(), system = system.backend_name(), "fuentes de audio");

    let secrets = match KeyringSecretStore::platform() {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tracing::error!(error = %e, "no hay llavero del sistema para las API keys");
            return std::process::ExitCode::FAILURE;
        }
    };

    // Ajustes guardados (sin secretos). Si el archivo está roto, se arranca con los de fábrica.
    let config_store = match TomlConfigStore::platform() {
        Ok(s) => s,
        Err(e) => {
            tracing::error!(error = %e, "no hay carpeta de configuración");
            return std::process::ExitCode::FAILURE;
        }
    };
    let config = config_store.load().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "config.toml ilegible; se usan los ajustes de fábrica");
        AppConfig::default()
    });

    // Historial de sesiones. Si la base no abre, se sigue sin guardar (avisado en el log).
    let mut history_place = "(no se guarda: la base no abrió)".to_owned();
    let sessions: Box<dyn cluer_domain::ports::SessionRepository> = match SqliteSessionStore::platform() {
        Ok(db) => {
            history_place = db.location();
            tracing::info!(path = %db.location(), "historial de sesiones");
            Box::new(db)
        }
        Err(e) => {
            tracing::error!(error = %e, "no se pudo abrir el historial; las sesiones no se guardarán al cerrar");
            Box::new(InMemoryStore::default())
        }
    };

    // Capturas de las sesiones (WebP). Sin carpeta de datos, van a una temporal.
    let captures = FileCaptureStore::platform().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "sin carpeta de datos; las capturas van a una carpeta temporal");
        FileCaptureStore::at(std::env::temp_dir().join("cluer-captures"))
    });

    tracing::info!(version = VERSION, "Cluer");
    let places = DataPlaces {
        config: config_store.location(),
        history: history_place,
        captures: captures.location().display().to_string(),
        models: cluer_stt::local_models::default_dir()
            .map_or_else(|| "(sin carpeta de datos)".into(), |d| d.display().to_string()),
        secrets: secrets_place(std::env::consts::OS).to_owned(),
    };
    let deps = AppDeps {
        cloak,
        screen: cluer_screen::platform_capturer(),
        session: SessionController::new(vec![mic, system]),
        modes,
        mode_repo,
        stt: SttCatalog::new(cluer_stt::providers(), secrets.clone()),
        local_models: Arc::new(cluer_stt::ModelStore::default()),
        llm: LlmCatalog::new(cluer_llm::providers(), secrets),
        llm_settings: config.llm,
        stt_settings: config.stt,
        hotkeys: cluer_hotkeys::platform(),
        permissions: cluer_permissions::platform_checker(),
        config: Box::new(config_store),
        sessions,
        captures: Arc::new(captures),
        start_mode: config.mode,
        places,
        version: VERSION,
        updates: Arc::new(cluer_updates::GithubReleases::default()),
    };

    cluer_ui::run(deps);
    std::process::ExitCode::SUCCESS
}
