//! Ajustes → «Modelos en este equipo»: descargar, usar y borrar modelos de transcripción local.
//! Qué muestra cada fila lo decide `local_model_rows` (capa de aplicación, con tests).

use cluer_application::use_cases::settings::{LOCAL_STT, add_model, local_model_rows, local_saved};
use relm4::{ComponentSender, gtk::prelude::*};

use super::{AppModel, AppMsg};
use crate::settings_view::{self, Family, SettingsMsg, SettingsWidgets};

impl AppModel {
    /// Vuelve a leer qué modelos están descargados.
    pub(super) fn refresh_local(&mut self) {
        self.settings.local = self.deps.local_models.list();
        self.settings.local_rev += 1;
    }

    fn local_name(&self, id: &str) -> String {
        self.settings.local.iter().find(|m| m.id == id).map_or_else(|| id.to_owned(), |m| m.name.clone())
    }

    pub(super) fn download_local(&mut self, id: String, sender: &ComponentSender<Self>) {
        if self.settings.downloading.is_some() {
            return;
        }
        self.settings.local_note =
            format!("Descargando {}… puedes seguir usando Cluer.", self.local_name(&id));
        self.settings.downloading = Some((id.clone(), 0.0));
        self.settings.local_rev += 1;
        let store = self.deps.local_models.clone();
        let (s, p) = (sender.clone(), sender.clone());
        let pid = id.clone();
        let progress = Box::new(move |f: f32| {
            p.input(AppMsg::Settings(SettingsMsg::LocalProgress(pid.clone(), f)));
        });
        relm4::spawn(async move {
            let result = store.download(&id, progress).await.map_err(|e| e.to_string());
            s.input(AppMsg::Settings(SettingsMsg::LocalDone(id, result)));
        });
    }

    pub(super) fn local_progress(&mut self, id: String, progress: f32) {
        if self.settings.downloading.as_ref().is_some_and(|(d, _)| *d == id) {
            self.settings.downloading = Some((id, progress));
            self.settings.local_rev += 1;
        }
    }

    pub(super) fn local_done(&mut self, id: &str, result: Result<(), String>) {
        self.settings.downloading = None;
        let name = self.local_name(id);
        self.settings.local_note = match result {
            Ok(()) => format!("{name} descargado. Pulsa «Usar» para transcribir con él."),
            Err(e) => format!("No se pudo descargar {name}: {e}"),
        };
        self.refresh_local();
    }

    /// Lo añade a la lista de transcripción y lo hace el predeterminado.
    pub(super) fn use_local(&mut self, id: &str) {
        let m = local_saved(id);
        add_model(&mut self.settings.stt.saved, m.clone());
        self.settings.stt.rev += 1;
        self.set_default(Family::Stt, &m);
        self.settings.local_rev += 1;
        let name = self.local_name(id);
        self.saved_note(&format!("Listo: la próxima sesión transcribe en este equipo con {name}."));
    }

    /// Borra sus archivos y lo quita de la lista; si era el predeterminado, se pasa a otro.
    pub(super) fn remove_local(&mut self, id: &str) {
        if self.settings.downloading.as_ref().is_some_and(|(d, _)| d == id) {
            return;
        }
        let m = local_saved(id);
        if let Some(idx) = self.settings.stt.saved.iter().position(|s| *s == m) {
            self.remove_model(Family::Stt, idx);
        }
        // Sin otro modelo en la lista: vuelve a la transcripción en la nube.
        if self.deps.stt_settings.provider == LOCAL_STT && self.deps.stt_settings.model.as_deref() == Some(id)
        {
            self.deps.stt_settings.provider = cluer_domain::ports::SttSettings::default().provider;
            self.deps.stt_settings.model = None;
            self.settings.stt.rev += 1;
            self.saved_note("Se volvió a la transcripción en la nube.");
        }
        let name = self.local_name(id);
        self.settings.local_note = match self.deps.local_models.remove(id) {
            Ok(()) => format!("{name} eliminado de este equipo."),
            Err(e) => format!("No se pudo eliminar {name}: {e}"),
        };
        self.refresh_local();
    }

    pub(super) fn draw_local(&self, sw: &mut SettingsWidgets, sender: &ComponentSender<Self>) {
        let st = &self.settings;
        if sw.local_drawn != st.local_rev {
            settings_view::clear(&sw.local_rows);
            let downloading = st.downloading.as_ref().map(|(id, p)| (id.as_str(), *p));
            let default = self.current_default(Family::Stt);
            for row in local_model_rows(&st.local, downloading, default.as_ref()) {
                sw.local_rows.append(&settings_view::local_row(&row, sender));
            }
            sw.local_drawn = st.local_rev;
        }
        sw.local_note.set_label(&st.local_note);
    }
}
