//! Composition root de Cluer: el ÚNICO lugar que conoce las implementaciones concretas.
//! Cambiar un adaptador (p. ej. otro STT) = cambiar una línea aquí.

use std::sync::Arc;

use cluer_application::{LlmCatalog, SessionController, SttCatalog};
use cluer_domain::ports::{AppConfig, ConfigStore, ModeRepository};
use cluer_secrets::KeyringSecretStore;
use cluer_storage::{InMemoryStore, TomlConfigStore};
use cluer_ui::AppDeps;

fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();

    let store = InMemoryStore::default();
    let modes = match store.all() {
        Ok(modes) => modes,
        Err(e) => {
            tracing::error!(error = %e, "no se pudieron cargar los modos");
            return std::process::ExitCode::FAILURE;
        }
    };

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

    let deps = AppDeps {
        cloak: cluer_cloak::platform_cloak(),
        screen: cluer_screen::platform_capturer(),
        session: SessionController::new(vec![mic, system]),
        modes,
        stt: SttCatalog::new(cluer_stt::providers(), secrets.clone()),
        llm: LlmCatalog::new(cluer_llm::providers(), secrets),
        llm_settings: config.llm,
        stt_settings: config.stt,
        hotkeys: Box::new(cluer_hotkeys::GlobalHotkeyService::new()),
        permissions: cluer_permissions::platform_checker(),
        config: Box::new(config_store),
        start_mode: config.mode,
    };

    cluer_ui::run(deps);
    std::process::ExitCode::SUCCESS
}
