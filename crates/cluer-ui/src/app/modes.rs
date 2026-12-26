//! Editor de modos (▦ → Editar modos…): lista, formulario, guardar, borrar o restablecer.

use cluer_application::use_cases::modes::{self, ModeDraft};
use cluer_domain::model::ModeId;
use relm4::ComponentSender;

use super::{AppModel, PanelView};
use crate::{
    modes_view::{self, ModesMsg},
    view::AppWidgets,
};

/// Formulario abierto: qué modo se edita (`None` = nuevo) y lo escrito hasta ahora.
#[derive(Debug, Clone)]
struct Editing {
    id: Option<ModeId>,
    draft: ModeDraft,
}

#[derive(Debug)]
pub(super) struct ModesState {
    editing: Option<Editing>,
    confirm_remove: bool,
    /// Cambia cuando hay que redibujar la página.
    pub(super) rev: u64,
    /// Cambia cuando cambia la lista de modos (hay que rehacer el menú ▦).
    pub(super) list_rev: u64,
}

impl Default for ModesState {
    fn default() -> Self {
        Self { editing: None, confirm_remove: false, rev: 1, list_rev: 0 }
    }
}

impl AppModel {
    pub(super) fn on_modes(&mut self, msg: ModesMsg) {
        self.modes.rev += 1;
        match msg {
            ModesMsg::Show => {
                self.view = PanelView::Modes;
                self.flags.panel_closed = false;
                self.modes.editing = None;
            }
            ModesMsg::Open(i) => {
                let current = i.and_then(|i| self.deps.modes.get(i));
                self.modes.editing = Some(Editing {
                    id: current.map(|m| m.id.clone()),
                    draft: current.map_or_else(ModeDraft::blank, ModeDraft::of),
                });
                self.modes.confirm_remove = false;
                self.notice.clear();
            }
            ModesMsg::Back => {
                self.modes.editing = None;
                self.notice.clear();
            }
            ModesMsg::AddDoc(mut draft, name, text) => {
                if let Err(e) = draft.add_doc(&name, &text) {
                    self.modes.rev -= 1; // sin redibujar: no se pierde lo escrito
                    return self.notify(e);
                }
                self.keep_draft(draft);
            }
            ModesMsg::RemoveDoc(mut draft, i) => {
                draft.remove_doc(i);
                self.keep_draft(draft);
            }
            ModesMsg::FileError(e) => {
                self.modes.rev -= 1; // sin redibujar: no se pierde lo escrito
                self.notify(e);
            }
            ModesMsg::Save(draft) => self.save_mode(&draft),
            ModesMsg::Remove => self.remove_mode(),
        }
    }

    fn keep_draft(&mut self, draft: ModeDraft) {
        if let Some(e) = &mut self.modes.editing {
            e.draft = draft;
        }
    }

    fn save_mode(&mut self, draft: &ModeDraft) {
        let Some(editing) = &self.modes.editing else { return };
        let mode = match modes::finish(editing.id.as_ref(), draft, &self.deps.modes) {
            Ok(m) => m,
            Err(e) => {
                self.modes.rev -= 1; // sin redibujar: no se pierde lo escrito
                return self.notify(e);
            }
        };
        if let Err(e) = self.deps.mode_repo.save(&mode) {
            self.modes.rev -= 1;
            return self.notify(format!("No se pudo guardar el modo: {e}"));
        }
        let name = mode.name.clone();
        self.reload_modes();
        self.modes.editing = None;
        self.notify(format!("Modo «{name}» guardado."));
    }

    fn remove_mode(&mut self) {
        let Some(id) = self.modes.editing.as_ref().and_then(|e| e.id.clone()) else { return };
        if !self.modes.confirm_remove {
            self.modes.confirm_remove = true;
            return;
        }
        self.modes.confirm_remove = false;
        if let Err(e) = self.deps.mode_repo.delete(&id) {
            return self.notify(format!("No se pudo borrar el modo: {e}"));
        }
        self.reload_modes();
        self.modes.editing = None;
    }

    /// Vuelve a leer los modos y mantiene elegido el que estaba (si se borró, el primero).
    fn reload_modes(&mut self) {
        let selected = self.deps.modes.get(self.mode_idx).map(|m| m.id.clone());
        match self.deps.mode_repo.all() {
            Ok(all) => self.deps.modes = all,
            Err(e) => return self.notify(format!("No se pudieron leer los modos: {e}")),
        }
        let find = |id: &ModeId| self.deps.modes.iter().position(|m| &m.id == id);
        self.mode_idx = selected.as_ref().and_then(find).unwrap_or(0);
        self.modes.list_rev += 1;
        if let Err(e) = self.save_config() {
            tracing::warn!(error = %e, "no se pudo recordar el modo");
        }
    }

    pub(super) fn draw_modes(&self, w: &mut AppWidgets, sender: &ComponentSender<Self>) {
        if w.modes_menu_drawn != self.modes.list_rev {
            let names: Vec<String> = self.deps.modes.iter().map(|m| m.name.clone()).collect();
            crate::view::fill_grid_menu(&w.modes_btn, &names, self.mode_idx, sender);
            w.modes_menu_drawn = self.modes.list_rev;
        }
        if self.view != PanelView::Modes || w.modes_drawn == self.modes.rev {
            return;
        }
        w.modes_drawn = self.modes.rev;
        match &self.modes.editing {
            None => modes_view::fill_list(&w.modes_box, &self.deps.modes, self.mode_idx, sender),
            Some(e) => {
                let current = e.id.as_ref().and_then(|id| self.deps.modes.iter().find(|m| &m.id == id));
                modes_view::fill_form(&w.modes_box, &e.draft, current, self.modes.confirm_remove, sender);
            }
        }
    }
}
