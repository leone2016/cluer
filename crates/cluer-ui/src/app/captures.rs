//! Capturas en la app: la que se acaba de mandar al asistente se muestra en el chat y, si hay
//! sesión y está activado, se guarda en WebP (en otro hilo: codificar tarda). El visor grande.
//! Las capturas nunca vuelven al asistente: el historial del chat viaja solo como texto.

use cluer_application::use_cases::history;
use cluer_domain::model::{Screenshot, SessionId};
use relm4::{
    ComponentSender,
    gtk::{self, gdk, prelude::*},
};

use super::{AppModel, AppMsg, PanelView, scroll_to_end};
use crate::{
    captures_view, chat_view,
    view::{AppWidgets, ChatDrawn},
};

impl AppModel {
    /// Sesión a la que pertenece una captura nueva: la reanudada o la que está en curso.
    fn capture_session(&self) -> Option<SessionId> {
        if !self.running {
            return None;
        }
        self.resuming
            .as_ref()
            .map(|s| s.id.clone())
            .or_else(|| self.deps.session.current().map(|s| s.id.clone()))
    }

    pub(super) fn on_captured(&mut self, shot: &Screenshot, sender: &ComponentSender<Self>) {
        let Some(texture) = captures_view::from_shot(shot) else { return };
        let session = self.capture_session().filter(|_| self.settings.save_captures);
        let Some(turn) = self.chat.last_mut() else { return };
        turn.capture = Some(texture);
        // Sin sesión (o con el guardado apagado) la captura solo se ve en el chat.
        let Some(session) = session else { return };
        let file = history::capture_file_name(shot.taken_at);
        turn.capture_file = Some(file.clone());
        let (store, shot, s) = (self.deps.captures.clone(), shot.clone(), sender.clone());
        std::thread::spawn(move || {
            if let Err(e) = store.save(&session, &file, &shot) {
                s.input(AppMsg::Notice(format!("No se pudo guardar la captura: {e}")));
            }
        });
    }

    /// Captura guardada → textura (o `None` si el archivo ya no está).
    pub(super) fn load_capture(&self, session: &SessionId, file: &str) -> Option<gdk::Texture> {
        match self.deps.captures.load(session, file) {
            Ok(img) => captures_view::from_rgba(img),
            Err(e) => {
                tracing::warn!(error = %e, "captura no disponible");
                None
            }
        }
    }

    pub(super) fn show_image(&mut self, texture: gdk::Texture) {
        let back = match self.view {
            PanelView::Image => self.viewer.as_ref().map_or(PanelView::Answer, |(_, v)| *v),
            other => other,
        };
        self.viewer = Some((texture, back));
        self.view = PanelView::Image;
        self.flags.panel_closed = false;
    }

    pub(super) fn close_image(&mut self) {
        if let Some((_, back)) = self.viewer.take() {
            self.view = back;
        }
    }

    pub(super) fn draw_viewer(&self, w: &AppWidgets) {
        let Some((texture, _)) = &self.viewer else { return };
        let current: Option<gdk::Paintable> = w.image_pic.paintable();
        if current.as_ref() != Some(texture.upcast_ref()) {
            w.image_pic.set_paintable(Some(texture));
        }
    }

    pub(super) fn draw_chat(&self, w: &mut AppWidgets, sender: &ComponentSender<Self>) {
        let d = &mut w.chat;
        if self.chat.len() < d.turns {
            while let Some(c) = w.chat_box.first_child() {
                w.chat_box.remove(&c);
            }
            *d = ChatDrawn::default();
        }
        let mut changed = false;
        for turn in self.chat.iter().skip(d.turns) {
            let question = chat_view::question(turn);
            if let Some(texture) = &turn.capture {
                chat_view::add_capture(&question, texture, sender);
            }
            w.chat_box.append(&question);
            let answer = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
            w.chat_box.append(&answer);
            d.last_answer = Some(answer);
            d.capture_shown = turn.capture.is_some();
            d.last_question = Some(question);
            d.answer_len = usize::MAX;
            changed = true;
        }
        d.turns = self.chat.len();
        // La captura llega un momento después de la pregunta.
        if let (Some(texture), Some(question)) =
            (self.chat.last().and_then(|t| t.capture.as_ref()), &d.last_question)
            && !d.capture_shown
        {
            chat_view::add_capture(question, texture, sender);
            d.capture_shown = true;
        }
        if let (Some(turn), Some(answer)) = (self.chat.last(), &d.last_answer)
            && (turn.answer.len() != d.answer_len || self.answering != d.thinking)
        {
            chat_view::fill_answer(answer, &turn.answer, self.answering);
            d.answer_len = turn.answer.len();
            d.thinking = self.answering;
            changed = true;
        }
        if changed && self.answering {
            let scroll = w.chat_scroll.clone();
            gtk::glib::idle_add_local_once(move || scroll_to_end(&scroll));
        }
    }
}
