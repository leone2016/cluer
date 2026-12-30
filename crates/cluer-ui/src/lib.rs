//! # cluer-ui
//!
//! Overlay de Cluer con GTK4 + Relm4. Recibe todas sus dependencias ya construidas
//! (`AppDeps`) desde el composition root (`apps/cluer`), así que no conoce ningún adaptador concreto.

mod app;
mod ask;
mod captures_view;
mod chat_view;
mod history_view;
mod icons;
mod markdown;
mod modes_view;
mod native_handle;
mod permissions_view;
mod pointer_watch;
mod settings_view;
mod shortcuts_view;
mod style;
mod transcript_view;
mod view;
mod welcome_view;

pub use app::{AppDeps, AppModel, WINDOW_TITLE};

pub fn run(deps: AppDeps) {
    let app = relm4::RelmApp::new("app.cluer.Cluer");
    app.run::<AppModel>(deps);
}
