//! Versión nueva: se mira al arrancar y cada `CHECK_EVERY`; si el último release publicado es
//! más nuevo que este build, el pie del panel muestra «Actualizar a …», que abre su descarga.

use std::time::Duration;

use cluer_application::use_cases::updates::{self, Update};
use relm4::{
    ComponentSender,
    gtk::{glib, prelude::*},
};

use super::{AppModel, AppMsg};
use crate::view::AppWidgets;

#[derive(Debug)]
pub enum UpdateMsg {
    Check,
    Found(Option<Update>),
    Open,
}

impl AppModel {
    /// Primera comprobación (unos segundos después de abrir, para no frenar el arranque) y
    /// luego cada `CHECK_EVERY`.
    pub(super) fn schedule_update_checks(sender: &ComponentSender<Self>) {
        let s = sender.clone();
        glib::timeout_add_local_once(Duration::from_secs(5), move || {
            s.input(AppMsg::Update(UpdateMsg::Check));
        });
        let s = sender.clone();
        glib::timeout_add_local(updates::CHECK_EVERY, move || {
            s.input(AppMsg::Update(UpdateMsg::Check));
            glib::ControlFlow::Continue
        });
    }

    pub(super) fn draw_update(&self, w: &AppWidgets) {
        w.update_btn.set_visible(self.update.is_some());
        if let Some(u) = &self.update {
            w.update_btn.set_label(&u.button);
            w.update_btn.set_tooltip_text(Some(&format!("Abre la descarga de {}", u.tag)));
        }
    }

    pub(super) fn on_update(&mut self, msg: UpdateMsg, sender: &ComponentSender<Self>) {
        match msg {
            UpdateMsg::Check => {
                let (source, current, s) = (self.deps.updates.clone(), self.deps.version, sender.clone());
                relm4::spawn(async move {
                    match source.latest().await {
                        Ok(release) => {
                            let found = release.and_then(|r| {
                                updates::available(current, &r, std::env::consts::OS, std::env::consts::ARCH)
                            });
                            s.input(AppMsg::Update(UpdateMsg::Found(found)));
                        }
                        // Sin red o GitHub con límite: se vuelve a probar en la próxima vuelta.
                        Err(e) => tracing::debug!(error = %e, "comprobación de versión nueva"),
                    }
                });
            }
            UpdateMsg::Found(found) => {
                if let Some(u) = &found
                    && self.update.as_ref() != Some(u)
                {
                    tracing::info!(tag = %u.tag, "hay una versión nueva");
                }
                self.update = found;
            }
            UpdateMsg::Open => {
                let Some(u) = &self.update else { return };
                if let Err(e) = self.deps.updates.open(&u.url) {
                    self.notice = format!("{e}. Descárgala desde {}", u.url);
                }
            }
        }
    }
}
