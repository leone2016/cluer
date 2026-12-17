//! Composition root de Cluer: el ÚNICO lugar que conoce las implementaciones concretas.
//! Cambiar un adaptador (p. ej. otro STT) = cambiar una línea aquí.

use cluer_application::SessionController;
use cluer_domain::ports::ModeRepository;
use cluer_storage::InMemoryStore;
use cluer_ui::AppDeps;

fn main() {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();

    let store = InMemoryStore::default();
    let modes = store.all().expect("modos");

    let mic = cluer_audio::microphone_source();
    let system = cluer_audio::system_audio_source();
    tracing::info!(mic = mic.backend_name(), system = system.backend_name(), "fuentes de audio");

    let deps = AppDeps {
        cloak: cluer_cloak::platform_cloak(),
        screen: cluer_screen::platform_capturer(),
        session: SessionController::new(vec![mic, system]),
        modes,
    };

    cluer_ui::run(deps);
}
