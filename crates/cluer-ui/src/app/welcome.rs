//! La introducción de la primera vez, en su propia ventana: moverse por los pasos, ir a Ajustes
//! (dentro de la misma ventana) y volver, y dibujar cada paso. Mientras está abierta, el overlay
//! se esconde. Qué se dice lo calcula `use_cases::onboarding` (con tests).

use cluer_application::use_cases::{
    onboarding::{Move, Welcome, WelcomeStep, data_lines, provider_names, setup_status},
    permissions,
};
use cluer_domain::ports::{ProviderInfo, ProviderKind};
use relm4::{ComponentSender, gtk::prelude::*};

use super::{AppModel, PanelView};

/// Estado de la ventana de introducción.
#[derive(Debug, Default)]
pub(crate) struct WelcomeState {
    /// Introducción en curso (`None` = ya se vio).
    pub(super) flow: Option<Welcome>,
    /// Se está en los Ajustes de la ventana.
    configuring: bool,
    rev: u64,
}
use crate::{
    permissions_view,
    settings_view::Family,
    welcome_view::{self, WelcomeMsg, WelcomeWidgets},
};

impl AppModel {
    pub(super) fn on_welcome(&mut self, msg: WelcomeMsg) {
        self.welcome.rev += 1;
        match msg {
            WelcomeMsg::Start => {
                self.welcome.flow = Some(Welcome::default());
                self.welcome.configuring = false;
            }
            WelcomeMsg::Resume => self.welcome.configuring = false,
            WelcomeMsg::Configure => {
                self.show_settings();
                // `show_settings` es la del panel: aquí la vista del overlay no cambia.
                self.view = PanelView::Answer;
                self.welcome.configuring = true;
            }
            WelcomeMsg::Forward | WelcomeMsg::Back | WelcomeMsg::Skip | WelcomeMsg::Close => {
                let Some(w) = self.welcome.flow.as_mut() else { return };
                let moved = match msg {
                    WelcomeMsg::Back => w.back(),
                    WelcomeMsg::Skip | WelcomeMsg::Close => w.skip(),
                    _ => w.forward(),
                };
                self.welcome.configuring = false;
                match moved {
                    Move::To(WelcomeStep::Permissions) => self.refresh_permissions(),
                    Move::To(_) => {}
                    Move::Finished => self.finish_welcome(),
                }
            }
        }
    }

    /// Fin: se recuerda y vuelve el overlay (en permisos, si falta alguno).
    fn finish_welcome(&mut self) {
        self.welcome.flow = None;
        if let Err(e) = self.save_config() {
            tracing::warn!(error = %e, "no se pudo recordar que ya se vio la introducción");
        }
        self.refresh_permissions();
        self.view = if permissions::needs_attention(&self.perm_rows) {
            PanelView::Permissions
        } else {
            PanelView::Answer
        };
    }

    fn provider(list: &[ProviderInfo], id: Option<&str>) -> Option<ProviderInfo> {
        list.iter().find(|p| Some(p.id) == id).cloned()
    }

    /// Proveedor elegido, su modelo y si tiene la API key.
    fn chosen(&self, f: Family) -> (Option<ProviderInfo>, Option<String>, bool) {
        let current = self.current_default(f);
        let id = current.as_ref().map(|m| m.provider.as_str());
        let (info, key) = match f {
            Family::Llm => {
                (Self::provider(&self.deps.llm.list(), id), id.map(|i| self.deps.llm.has_api_key(i)))
            }
            Family::Stt => {
                (Self::provider(&self.deps.stt.list(), id), id.map(|i| self.deps.stt.has_api_key(i)))
            }
        };
        (info, current.map(|m| m.model), key.and_then(Result::ok).unwrap_or(false))
    }

    pub(super) fn draw_welcome(&self, w: &mut WelcomeWidgets, sender: &ComponentSender<Self>) {
        // Una ventana u otra: la introducción o el overlay.
        let open = self.welcome.flow.is_some();
        if w.window.is_visible() != open {
            w.window.set_visible(open);
            self.window.set_visible(!open);
            if open {
                w.window.present();
            }
        }
        let Some(state) = &self.welcome.flow else { return };
        w.stack.set_visible_child_name(if self.welcome.configuring { "settings" } else { "steps" });
        if self.welcome.configuring {
            self.draw_settings(&mut w.settings, true, sender);
        }
        let step = state.step();
        let perms_changed = step == WelcomeStep::Permissions && w.perms != self.perm_rows;
        if w.drawn == self.welcome.rev && !perms_changed {
            return;
        }
        w.drawn = self.welcome.rev;
        w.perms.clone_from(&self.perm_rows);
        w.position.set_label(&state.position());
        w.title.set_label(step.title());
        w.back.set_visible(state.can_go_back());
        w.skip.set_visible(!state.is_last());
        w.next.set_label(if state.is_last() { "Empezar" } else { "Siguiente" });
        welcome_view::clear_body(w);
        match step {
            WelcomeStep::Intro => intro(w),
            WelcomeStep::Data => {
                let (llm, _, _) = self.chosen(Family::Llm);
                let (stt, _, _) = self.chosen(Family::Stt);
                welcome_view::text(
                    w,
                    "Cluer no tiene servidor propio ni telemetría: solo habla con los proveedores que tú eliges, y con Hugging Face si descargas un modelo. Con tu configuración de ahora:",
                );
                for line in
                    data_lines(llm.as_ref(), stt.as_ref(), self.settings.save_captures, &self.deps.places)
                {
                    welcome_view::data_line(w, &line);
                }
                welcome_view::text(w, "Todo esto se puede cambiar en cualquier momento en Ajustes.");
            }
            WelcomeStep::Permissions => {
                welcome_view::text(
                    w,
                    "Cluer necesita estos permisos del sistema. Puedes darlos ahora o más tarde desde el botón de permisos; sin ellos, solo esa parte deja de funcionar.",
                );
                permissions_view::fill(&welcome_view::slot(w), &self.perm_rows, sender);
            }
            WelcomeStep::Assistant => {
                let list = self.deps.llm.list();
                welcome_view::text(
                    w,
                    "Es el modelo que responde tus preguntas y sugiere qué decir. Lo eliges en Ajustes → Asistente, y puedes guardar varios y cambiar cuando quieras.",
                );
                welcome_view::point(
                    w,
                    "En la nube",
                    &format!(
                        "{}. Los más capaces y rápidos. Cada uno necesita tu API key, que se consigue en la web del proveedor: pagas tú lo que uses, directamente a ellos.",
                        provider_names(&list, ProviderKind::Cloud)
                    ),
                );
                welcome_view::point(
                    w,
                    "En este equipo",
                    &format!(
                        "{}: gratis y privado. Necesita tenerlo instalado y un equipo con memoria suficiente; con un modelo de visión también ve la pantalla.",
                        provider_names(&list, ProviderKind::Local)
                    ),
                );
                let (info, model, key) = self.chosen(Family::Llm);
                let (text, ready) = setup_status(info.as_ref(), model.as_deref(), key);
                welcome_view::status(w, &text, ready, "Configurar el asistente", sender);
            }
            WelcomeStep::Transcription => {
                welcome_view::text(
                    w,
                    "Convierte en texto, durante una sesión, lo que dices tú (Yo) y lo que dicen los demás (Ellos). El asistente lo usa para entender la conversación.",
                );
                welcome_view::point(
                    w,
                    "En la nube: Soniox (predeterminado)",
                    "Tiempo real, muy preciso y con muchos idiomas a la vez. Necesita tu API key de Soniox.",
                );
                let local: Vec<String> = self
                    .deps
                    .local_models
                    .list()
                    .iter()
                    .map(|m| {
                        format!(
                            "{} ({} MB{})",
                            m.name,
                            m.size_mb,
                            if m.installed { ", descargado" } else { "" }
                        )
                    })
                    .collect();
                welcome_view::point(
                    w,
                    "En este equipo",
                    &format!(
                        "{}. Sin internet ni API key: el audio no sale del equipo. Cluer no trae ninguno; se descargan una vez en Ajustes → Modelos en este equipo.",
                        local.join(", ")
                    ),
                );
                let (info, model, key) = self.chosen(Family::Stt);
                let (text, ready) = setup_status(info.as_ref(), model.as_deref(), key);
                welcome_view::status(w, &text, ready, "Configurar la transcripción", sender);
            }
        }
    }
}

fn intro(w: &WelcomeWidgets) {
    welcome_view::text(
        w,
        "Cluer es un asistente que vive en una barra flotante, encima de tus otras ventanas (aparece al terminar esta introducción). En modo indetectable no sale en capturas ni al compartir pantalla.",
    );
    welcome_view::point(
        w,
        "Pregunta",
        "Escribe en la barra o usa las acciones rápidas (¿Qué digo?, resumen…). Si el botón de pantalla está activo, el asistente ve lo que tienes delante.",
    );
    welcome_view::point(
        w,
        "Sesión",
        "El botón de onda empieza a transcribir tu reunión o entrevista. Cuando alguien te hace una pregunta, Cluer te sugiere la respuesta.",
    );
    welcome_view::point(
        w,
        "Modos",
        "Instrucciones para cada situación (reunión, entrevista, ventas…). Puedes crear los tuyos.",
    );
    welcome_view::point(
        w,
        "Historial",
        "Cada sesión se guarda en este equipo con su transcripción, preguntas y capturas.",
    );
    welcome_view::text(
        w,
        "En un par de minutos te explicamos qué pasa con tus datos y dejamos lista la configuración.",
    );
}
