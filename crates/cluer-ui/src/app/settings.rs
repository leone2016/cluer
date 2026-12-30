//! Ajustes en tiempo de ejecución: lista de modelos del asistente y de la transcripción con su
//! predeterminado, API keys, modelos buscados en la web, saldo de cada proveedor e idiomas.
//! Todo se guarda en `config.toml` (sin claves) y la siguiente pregunta (o sesión) ya lo usa.

use cluer_application::use_cases::settings::{
    add_model, format_languages, model_label, parse_languages, position, remove_model, seed, selectable,
};
use cluer_domain::{
    model::Secret,
    ports::{AccountInfo, AppConfig, ModelInfo, ProviderInfo, SavedModel},
};
use relm4::{ComponentSender, gtk::prelude::*};

use super::{AppModel, AppMsg, PanelView};
use crate::{
    settings_view::SettingsWidgets,
    settings_view::{self, Family, FamilyWidgets, SettingsMsg},
};

/// Estado de una familia (asistente o transcripción).
#[derive(Debug, Default)]
pub(crate) struct FamilyState {
    providers: Vec<ProviderInfo>,
    pub(super) saved: Vec<SavedModel>,
    form_open: bool,
    /// Proveedor elegido en el formulario.
    form_idx: usize,
    has_key: bool,
    found: Vec<ModelInfo>,
    searching: bool,
    form_note: String,
    /// Saldo por proveedor: nombre y líneas (o error).
    accounts: Vec<(String, Result<Vec<String>, String>)>,
    /// Sube cuando hay que volver a dibujar la lista, los modelos o el saldo.
    pub(super) rev: u64,
}

/// Lo que muestra la página de ajustes.
#[derive(Debug, Default)]
pub(crate) struct SettingsState {
    llm: FamilyState,
    pub(super) stt: FamilyState,
    /// Resultado de la última acción ("Guardado", error…).
    note: String,
    /// Sube cada vez que se abre la página: entonces se rellena el formulario.
    rev: u64,
    /// Guardar las capturas en el historial.
    pub(super) save_captures: bool,
    /// Modelos locales de transcripción (catálogo y si están descargados).
    pub(super) local: Vec<cluer_domain::ports::LocalModelInfo>,
    /// Modelo que se está descargando y su avance (0..1).
    pub(super) downloading: Option<(String, f32)>,
    pub(super) local_note: String,
    /// Sube cuando hay que volver a dibujar la lista de modelos locales.
    pub(super) local_rev: u64,
}

impl SettingsState {
    /// Listas guardadas; quien venía de la versión sin listas empieza con su predeterminado.
    pub(super) fn load(
        config: Option<&AppConfig>,
        llm_default: Option<SavedModel>,
        stt_default: Option<SavedModel>,
    ) -> Self {
        let mut st = Self::default();
        if let Some(c) = config {
            st.llm.saved.clone_from(&c.llm_models);
            st.stt.saved.clone_from(&c.stt_models);
        }
        seed(&mut st.llm.saved, llm_default);
        seed(&mut st.stt.saved, stt_default);
        st
    }
}

fn key_text(info: Option<&ProviderInfo>, has_key: bool) -> String {
    match info {
        None => "Sin proveedores disponibles.".into(),
        Some(p) if !p.needs_api_key => "No necesita API key.".into(),
        Some(p) if has_key => format!("✓ Clave guardada en el llavero · {}", p.website),
        Some(p) => format!("Sin clave · consíguela en {}", p.website),
    }
}

fn model_text(m: &ModelInfo) -> String {
    match &m.name {
        Some(name) if name != &m.id => format!("{} — {name}", m.id),
        _ => m.id.clone(),
    }
}

impl AppModel {
    pub(super) fn family(&mut self, f: Family) -> &mut FamilyState {
        match f {
            Family::Llm => &mut self.settings.llm,
            Family::Stt => &mut self.settings.stt,
        }
    }

    /// Modelo predeterminado actual de la familia (con el modelo recomendado si no se eligió).
    pub(super) fn current_default(&self, f: Family) -> Option<SavedModel> {
        match f {
            Family::Llm => {
                let provider = self.deps.llm_settings.provider.clone()?;
                let model = self
                    .deps
                    .llm_settings
                    .model
                    .clone()
                    .or_else(|| self.deps.llm.default_model(&provider).ok().map(str::to_owned))?;
                Some(SavedModel { provider, model })
            }
            Family::Stt => {
                let provider = self.deps.stt_settings.provider.clone();
                let model = self
                    .deps
                    .stt_settings
                    .model
                    .clone()
                    .or_else(|| self.deps.stt.default_model(&provider).ok().map(str::to_owned))?;
                Some(SavedModel { provider, model })
            }
        }
    }

    pub(super) fn set_default(&mut self, f: Family, m: &SavedModel) {
        match f {
            Family::Llm => {
                self.deps.llm_settings.provider = Some(m.provider.clone());
                self.deps.llm_settings.model = Some(m.model.clone());
            }
            Family::Stt => {
                self.deps.stt_settings.provider.clone_from(&m.provider);
                self.deps.stt_settings.model = Some(m.model.clone());
            }
        }
    }

    pub(super) fn show_settings(&mut self) {
        let llm = selectable(self.deps.llm.list());
        let stt = selectable(self.deps.stt.list());
        let llm_idx = position(&llm, self.deps.llm_settings.provider.as_deref());
        let stt_idx = position(&stt, Some(&self.deps.stt_settings.provider));
        for (f, providers, idx) in [(Family::Llm, llm, llm_idx), (Family::Stt, stt, stt_idx)] {
            let fs = self.family(f);
            fs.providers = providers;
            fs.form_idx = idx;
            fs.form_open = false;
            fs.found.clear();
            fs.form_note.clear();
            fs.rev += 1;
            self.refresh_key(f);
        }
        self.settings.note.clear();
        self.settings.rev += 1;
        self.refresh_local();
        self.view = PanelView::Settings;
        self.flags.panel_closed = false;
    }

    fn form_provider(&self, f: Family) -> Option<&'static str> {
        let fs = match f {
            Family::Llm => &self.settings.llm,
            Family::Stt => &self.settings.stt,
        };
        fs.providers.get(fs.form_idx).map(|p| p.id)
    }

    fn has_key(&self, f: Family, id: &str) -> bool {
        match f {
            Family::Llm => self.deps.llm.has_api_key(id),
            Family::Stt => self.deps.stt.has_api_key(id),
        }
        .unwrap_or(false)
    }

    fn refresh_key(&mut self, f: Family) {
        let has = self.form_provider(f).is_some_and(|id| self.has_key(f, id));
        self.family(f).has_key = has;
    }

    pub(super) fn on_settings(&mut self, msg: SettingsMsg, sender: &ComponentSender<Self>) {
        match msg {
            SettingsMsg::OpenForm(f) => {
                let fs = self.family(f);
                fs.form_open = true;
                fs.form_note.clear();
            }
            SettingsMsg::CloseForm(f) => self.family(f).form_open = false,
            SettingsMsg::Provider(f, idx) => {
                let idx = usize::try_from(idx).unwrap_or(0);
                let fs = self.family(f);
                if fs.form_idx != idx {
                    fs.form_idx = idx;
                    fs.found.clear();
                    fs.form_note.clear();
                    fs.rev += 1;
                }
                self.refresh_key(f);
            }
            SettingsMsg::SaveKey(f, key) => self.save_key(f, &key),
            SettingsMsg::DeleteKey(f) => self.delete_key(f),
            SettingsMsg::FetchModels(f) => self.fetch_models(f, sender),
            SettingsMsg::ModelsFound(f, result) => {
                let fs = self.family(f);
                fs.searching = false;
                match result {
                    Ok(models) => {
                        fs.form_note = if models.is_empty() {
                            "No llegó ningún modelo: escribe el id a mano.".into()
                        } else {
                            format!(
                                "{} modelos encontrados. Elige uno (puedes escribir para buscar).",
                                models.len()
                            )
                        };
                        fs.found = models;
                    }
                    Err(e) => fs.form_note = format!("No se pudo buscar: {e}. Escribe el id a mano."),
                }
                fs.rev += 1;
            }
            SettingsMsg::AddModel { family, picked, typed } => self.add_model(family, picked, &typed),
            SettingsMsg::SetDefault(f, idx) => {
                let picked = match f {
                    Family::Llm => self.settings.llm.saved.get(idx).cloned(),
                    Family::Stt => self.settings.stt.saved.get(idx).cloned(),
                };
                if let Some(m) = picked {
                    self.set_default(f, &m);
                    self.family(f).rev += 1;
                    self.saved_note(match f {
                        Family::Llm => "Listo: la próxima pregunta usa este modelo.",
                        Family::Stt => "Listo: la próxima sesión usa este modelo.",
                    });
                }
            }
            SettingsMsg::Remove(f, idx) => self.remove_model(f, idx),
            SettingsMsg::FetchAccounts(f) => self.fetch_accounts(f, sender),
            SettingsMsg::AccountFound(f, name, result) => {
                let fs = self.family(f);
                if let Some(slot) = fs.accounts.iter_mut().find(|(n, _)| *n == name) {
                    slot.1 = result;
                }
                fs.rev += 1;
            }
            SettingsMsg::SaveCaptures(on) => {
                if on != self.settings.save_captures {
                    self.settings.save_captures = on;
                    self.saved_note(if on {
                        "Las capturas se guardarán en el historial."
                    } else {
                        "Las capturas ya no se guardan (las que ya están se conservan)."
                    });
                }
            }
            SettingsMsg::LocalDownload(id) => self.download_local(id, sender),
            SettingsMsg::LocalProgress(id, p) => self.local_progress(id, p),
            SettingsMsg::LocalDone(id, result) => self.local_done(&id, result),
            SettingsMsg::LocalUse(id) => self.use_local(&id),
            SettingsMsg::LocalRemove(id) => self.remove_local(&id),
            SettingsMsg::SaveLanguages(text) => {
                let langs = parse_languages(&text);
                if langs.is_empty() {
                    self.settings.note = "Escribe al menos un idioma (por ejemplo: es, en).".into();
                } else {
                    self.deps.stt_settings.language_hints = langs;
                    self.saved_note("Idiomas guardados: se usan desde la próxima sesión.");
                }
            }
        }
    }

    pub(super) fn saved_note(&mut self, ok: &str) {
        self.settings.note = match self.save_config() {
            Ok(()) => ok.into(),
            Err(e) => format!("Se aplicó, pero no se pudo guardar en disco: {e}"),
        };
    }

    fn save_key(&mut self, f: Family, key: &Secret) {
        let Some(id) = self.form_provider(f) else { return };
        let result = match f {
            Family::Llm => self.deps.llm.save_api_key(id, key),
            Family::Stt => self.deps.stt.save_api_key(id, key),
        };
        self.family(f).form_note = match result {
            Ok(()) => format!("Clave de {id} guardada en el llavero. Ahora puedes buscar sus modelos."),
            Err(e) => format!("No se guardó la clave: {e}"),
        };
        self.refresh_key(f);
    }

    fn delete_key(&mut self, f: Family) {
        let Some(id) = self.form_provider(f) else { return };
        let result = match f {
            Family::Llm => self.deps.llm.delete_api_key(id),
            Family::Stt => self.deps.stt.delete_api_key(id),
        };
        self.family(f).form_note = match result {
            Ok(()) => format!("Clave de {id} borrada."),
            Err(e) => format!("No se borró la clave: {e}"),
        };
        self.refresh_key(f);
    }

    fn fetch_models(&mut self, f: Family, sender: &ComponentSender<Self>) {
        let Some(id) = self.form_provider(f) else { return };
        let fs = self.family(f);
        fs.searching = true;
        fs.form_note = "Buscando modelos…".into();
        let s = sender.clone();
        let done = move |r: Result<Vec<ModelInfo>, String>| {
            s.input(AppMsg::Settings(SettingsMsg::ModelsFound(f, r)));
        };
        match f {
            Family::Llm => {
                let cat = self.deps.llm.clone();
                relm4::spawn(async move { done(cat.models(id).await.map_err(|e| e.to_string())) });
            }
            Family::Stt => {
                let cat = self.deps.stt.clone();
                relm4::spawn(async move { done(cat.models(id).await.map_err(|e| e.to_string())) });
            }
        }
    }

    fn add_model(&mut self, f: Family, picked: u32, typed: &str) {
        let Some(provider) = self.form_provider(f) else { return };
        let fs = self.family(f);
        let typed = typed.trim();
        let model = if typed.is_empty() {
            usize::try_from(picked).ok().and_then(|i| fs.found.get(i)).map(|m| m.id.clone())
        } else {
            Some(typed.to_owned())
        };
        let Some(model) = model else {
            fs.form_note = "Busca los modelos y elige uno, o escribe su id.".into();
            return;
        };
        let m = SavedModel { provider: provider.to_owned(), model };
        let first = fs.saved.is_empty();
        if !add_model(&mut fs.saved, m.clone()) {
            fs.form_note = "Ese modelo ya está en la lista.".into();
            return;
        }
        fs.form_open = false;
        fs.rev += 1;
        if first {
            self.set_default(f, &m);
        }
        self.saved_note("Modelo añadido. Pulsa «Usar» para hacerlo el predeterminado.");
    }

    pub(super) fn remove_model(&mut self, f: Family, idx: usize) {
        let current = self.current_default(f);
        let fs = self.family(f);
        let Some(next) = remove_model(&mut fs.saved, idx, current.as_ref()) else { return };
        fs.rev += 1;
        match (next, f) {
            (Some(m), _) => self.set_default(f, &m),
            // Lista vacía: el asistente vuelve a "el primero con API key".
            (None, Family::Llm) => {
                self.deps.llm_settings.provider = None;
                self.deps.llm_settings.model = None;
            }
            (None, Family::Stt) => {}
        }
        self.saved_note("Quitado de la lista (la API key sigue en el llavero).");
    }

    fn fetch_accounts(&mut self, f: Family, sender: &ComponentSender<Self>) {
        let mut ids: Vec<&'static str> = vec![];
        let fs = match f {
            Family::Llm => &self.settings.llm,
            Family::Stt => &self.settings.stt,
        };
        for p in &fs.providers {
            if fs.saved.iter().any(|m| m.provider == p.id) && !ids.contains(&p.id) {
                ids.push(p.id);
            }
        }
        let names: Vec<(&'static str, &'static str)> =
            fs.providers.iter().filter(|p| ids.contains(&p.id)).map(|p| (p.id, p.name)).collect();
        let fs = self.family(f);
        fs.rev += 1;
        fs.accounts = names.iter().map(|(_, n)| ((*n).to_owned(), Ok(vec!["Consultando…".into()]))).collect();
        if names.is_empty() {
            fs.accounts = vec![("Saldo".into(), Err("añade antes un modelo a la lista".into()))];
        }
        for (id, name) in names {
            let s = sender.clone();
            let done = move |r: Result<AccountInfo, String>| {
                let r = r.map(|a| a.lines);
                s.input(AppMsg::Settings(SettingsMsg::AccountFound(f, name.to_owned(), r)));
            };
            match f {
                Family::Llm => {
                    let cat = self.deps.llm.clone();
                    relm4::spawn(async move { done(cat.account(id).await.map_err(|e| e.to_string())) });
                }
                Family::Stt => {
                    let cat = self.deps.stt.clone();
                    relm4::spawn(async move { done(cat.account(id).await.map_err(|e| e.to_string())) });
                }
            }
        }
    }

    /// Guarda la configuración actual (sin secretos).
    pub(super) fn save_config(&self) -> Result<(), cluer_domain::AdapterError> {
        let config = AppConfig {
            llm: self.deps.llm_settings.clone(),
            llm_models: self.settings.llm.saved.clone(),
            stt: self.deps.stt_settings.clone(),
            stt_models: self.settings.stt.saved.clone(),
            mode: self.deps.modes.get(self.mode_idx).map(|m| m.id.0.clone()),
            save_captures: self.settings.save_captures,
            hotkeys: self.keys.overrides.clone(),
            onboarded: self.welcome.flow.is_none(),
        };
        self.deps.config.save(&config)
    }

    fn draw_family(&self, f: Family, fw: &mut FamilyWidgets, sender: &ComponentSender<Self>) {
        let fs = match f {
            Family::Llm => &self.settings.llm,
            Family::Stt => &self.settings.stt,
        };
        if fw.drawn != fs.rev {
            settings_view::clear(&fw.saved);
            let default = self.current_default(f);
            for (i, m) in fs.saved.iter().enumerate() {
                let label = model_label(&fs.providers, m);
                let row = settings_view::saved_row(&label, default.as_ref() == Some(m), f, i, sender);
                fw.saved.append(&row);
            }
            if fs.saved.is_empty() {
                let empty = match f {
                    Family::Llm => {
                        "Sin modelos: se usa el primer proveedor con API key. Pulsa «+ Añadir modelo»."
                    }
                    Family::Stt => "Sin modelos guardados. Pulsa «+ Añadir modelo».",
                };
                fw.saved.append(&settings_view::small(empty, "cluer-status"));
            }
            let models: Vec<String> = fs.found.iter().map(model_text).collect();
            settings_view::set_options(&fw.model_names, &models);
            fw.models.set_selected(0);
            settings_view::clear(&fw.accounts);
            for (name, result) in &fs.accounts {
                let (text, class) = match result {
                    Ok(lines) => (format!("{name}: {}", lines.join(" · ")), "cluer-ok"),
                    Err(e) => (format!("{name}: {e}"), "cluer-warn"),
                };
                fw.accounts.append(&settings_view::small(&text, class));
            }
            fw.drawn = fs.rev;
        }
        fw.form.set_visible(fs.form_open);
        fw.add.set_visible(!fs.form_open);
        fw.key_state.set_label(&key_text(fs.providers.get(fs.form_idx), fs.has_key));
        fw.search.set_sensitive(!fs.searching);
        fw.form_note.set_label(&fs.form_note);
    }

    /// Dibuja unos ajustes: los del panel o los de la ventana de introducción (`in_welcome`).
    pub(super) fn draw_settings(
        &self,
        sw: &mut SettingsWidgets,
        in_welcome: bool,
        sender: &ComponentSender<Self>,
    ) {
        let st = &self.settings;
        if sw.filled != st.rev {
            for (fs, fw) in [(&st.llm, &sw.llm), (&st.stt, &sw.stt)] {
                let names: Vec<String> = fs.providers.iter().map(|p| p.name.to_owned()).collect();
                settings_view::set_options(&fw.providers, &names);
                fw.provider.set_selected(u32::try_from(fs.form_idx).unwrap_or(0));
            }
            sw.languages.set_text(&format_languages(&self.deps.stt_settings.language_hints));
            sw.save_captures.set_active(self.settings.save_captures);
            sw.location.set_label(&format!("Se guarda en {} (sin las claves).", self.deps.config.location()));
            sw.version.set_label(&format!("Cluer {}", self.deps.version));
            sw.filled = st.rev;
        }
        self.draw_family(Family::Llm, &mut sw.llm, sender);
        self.draw_family(Family::Stt, &mut sw.stt, sender);
        self.draw_local(sw, sender);
        sw.welcome_back.set_visible(in_welcome);
        sw.welcome_again.set_visible(!in_welcome);
        sw.note.set_label(&st.note);
    }
}
