//! Composition root de Cluer: el ÚNICO lugar que conoce las implementaciones concretas.
//! Cambiar un adaptador (p. ej. otro STT) = cambiar una línea aquí.

use std::sync::Arc;

use cluer_application::{LlmCatalog, SessionController, SttCatalog};
use cluer_domain::ports::{LlmSettings, ModeRepository, SttSettings};
use cluer_secrets::KeyringSecretStore;
use cluer_storage::InMemoryStore;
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

    let deps = AppDeps {
        cloak: cluer_cloak::platform_cloak(),
        screen: cluer_screen::platform_capturer(),
        session: SessionController::new(vec![mic, system]),
        modes,
        stt: SttCatalog::new(cluer_stt::providers(), secrets.clone()),
        llm: LlmCatalog::new(cluer_llm::providers(), secrets),
        llm_settings: LlmSettings::default(),
        stt_settings: SttSettings::default(),
        hotkeys: Box::new(cluer_hotkeys::GlobalHotkeyService::new()),
        permissions: cluer_permissions::platform_checker(),
    };

    cluer_ui::run(deps);
    std::process::ExitCode::SUCCESS
}
