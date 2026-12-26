//! Fin de sesión (guardar + resumen en el chat) y página de historial.

use cluer_application::use_cases::history::{self, SUMMARY_TITLE};
use cluer_domain::model::{Session, SessionCapture, SessionEntry, SessionId};
use relm4::{
    ComponentSender,
    gtk::{gdk, prelude::*},
};

use super::{AppModel, PanelView};
use crate::{
    ask,
    chat_view::Turn,
    history_view::{self, DetailTab, HistoryMsg},
    view::AppWidgets,
};

/// Lo que muestra la página de historial.
#[derive(Debug)]
pub(crate) struct HistoryState {
    entries: Result<Vec<SessionEntry>, String>,
    open: Option<Session>,
    tab: DetailTab,
    confirm_delete: bool,
    /// Sube cuando hay que volver a dibujar la página.
    rev: u64,
}

impl Default for HistoryState {
    fn default() -> Self {
        Self { entries: Ok(vec![]), open: None, tab: DetailTab::Summary, confirm_delete: false, rev: 0 }
    }
}

impl AppModel {
    /// Detiene la sesión, la guarda (si se habló o preguntó algo) y pide el resumen.
    pub(super) fn finish_session(&mut self, sender: &ComponentSender<Self>) {
        let session = match self.deps.session.stop() {
            Ok(s) => s,
            Err(e) => return self.notify(e.to_string()),
        };
        let turns = std::mem::take(&mut self.session_turns);
        let captures = std::mem::take(&mut self.session_captures);
        let session = history::finish(session, self.live.transcript(), turns, captures);
        // Reanudada: se suma a la original (mismo id) en vez de crear otra.
        let session = match self.resuming.take() {
            Some(previous) => history::resume_merge(previous, session),
            None => session,
        };
        match history::save_finished(&*self.deps.sessions, &session) {
            Ok(false) => self.status = "sesión detenida (sin conversación: no se guardó)".into(),
            Ok(true) => {
                self.status = "sesión guardada en ▦ → Historial".into();
                self.summarize(&session, sender);
            }
            Err(e) => self.notify(format!("No se pudo guardar la sesión: {e}")),
        }
    }

    /// El resumen se escribe en el chat, como una respuesta más, y se guarda al terminar.
    fn summarize(&mut self, session: &Session, sender: &ComponentSender<Self>) {
        let Some(mode) = self.deps.modes.get(self.mode_idx) else { return };
        let Some(req) = history::summary_request(mode, session) else { return };
        if self.answering {
            return self.notify(
                "Sesión guardada. El resumen no se hizo porque el asistente estaba respondiendo.".into(),
            );
        }
        let llm = match self.deps.llm.build(&self.deps.llm_settings) {
            Ok(llm) => llm,
            Err(e) => return self.notify(format!("Sesión guardada sin resumen: {e}")),
        };
        self.chat.push(Turn::new(SUMMARY_TITLE, "", false));
        self.assistant = format!(" · Asistente: {} ({})", llm.backend_name(), llm.model());
        self.answering = true;
        self.pending_summary = Some(session.id.clone());
        self.view = PanelView::Answer;
        self.flags.panel_closed = false;
        ask::stream(llm, req, sender);
    }

    /// Una respuesta terminó: si era el resumen se guarda; si no, cuenta como turno de la sesión.
    pub(super) fn answer_done(&mut self) {
        self.answering = false;
        let Some(turn) = self.chat.last() else { return };
        if let Some(id) = self.pending_summary.take() {
            if let Err(e) = history::attach_summary(&*self.deps.sessions, &id, &turn.answer) {
                self.notify(format!("No se pudo guardar el resumen: {e}"));
            }
        } else if self.running {
            if let Some(file) = &turn.capture_file {
                let turn_idx = self.session_turns.len();
                self.session_captures.push(SessionCapture { turn: turn_idx, file: file.clone() });
            }
            self.session_turns.push((turn.question.clone(), turn.answer.clone()));
        }
    }

    /// Si falla el resumen, la sesión ya está guardada; solo se avisa.
    pub(super) fn answer_failed(&mut self, e: &str) {
        self.answering = false;
        if self.pending_summary.take().is_some() {
            self.notify(format!(
                "No se pudo hacer el resumen ({e}). La sesión quedó guardada en el historial."
            ));
        } else {
            self.notify(format!("El asistente falló: {e}"));
        }
    }

    fn reload_history(&mut self) {
        self.history.entries = history::entries(&*self.deps.sessions);
        self.history.rev += 1;
    }

    pub(super) fn on_history(&mut self, msg: HistoryMsg, sender: &ComponentSender<Self>) {
        let was_confirming = self.history.confirm_delete;
        self.history.confirm_delete = matches!(&msg, HistoryMsg::Delete(_)) && !was_confirming;
        match msg {
            HistoryMsg::Show => {
                self.history.open = None;
                self.view = PanelView::History;
                self.flags.panel_closed = false;
            }
            HistoryMsg::Open(id) => match self.deps.sessions.load(&id) {
                Ok(s) => {
                    self.history.open = s;
                    self.history.tab = DetailTab::Summary;
                }
                Err(e) => self.notify(format!("No se pudo abrir la sesión: {e}")),
            },
            HistoryMsg::Back => self.history.open = None,
            HistoryMsg::Tab(tab) => self.history.tab = tab,
            HistoryMsg::Resume(id) => self.resume(&id, sender),
            // Primer clic: pide confirmación (botón rojo). Segundo: borra.
            HistoryMsg::Delete(id) if was_confirming => {
                if let Err(e) = self.deps.sessions.delete(&id) {
                    self.notify(format!("No se pudo borrar: {e}"));
                } else if let Err(e) = self.deps.captures.delete_session(&id) {
                    self.notify(format!("Sesión borrada, pero no sus capturas: {e}"));
                }
                self.history.open = None;
            }
            HistoryMsg::Delete(_) => {}
        }
        if self.history.open.is_none() {
            self.reload_history();
        }
        self.history.rev += 1;
    }

    /// Reanuda una sesión guardada: su chat vuelve al panel y empieza a escuchar.
    /// Al detener, lo nuevo se suma a ella (ver [`history::resume_merge`]).
    fn resume(&mut self, id: &SessionId, sender: &ComponentSender<Self>) {
        if self.running {
            return self.notify("Ya hay una sesión en curso: detenla antes de reanudar otra.".into());
        }
        let previous = match self.deps.sessions.load(id) {
            Ok(Some(s)) => s,
            Ok(None) => return self.notify("Esa sesión ya no existe.".into()),
            Err(e) => return self.notify(format!("No se pudo abrir la sesión: {e}")),
        };
        // Las capturas vuelven al chat para verlas; al asistente solo le llega el texto.
        self.chat = previous
            .ai_turns
            .iter()
            .enumerate()
            .map(|(i, (q, a))| {
                let mut turn = Turn::new(q.clone(), a.clone(), false);
                turn.capture =
                    previous.captures_of(i).next().and_then(|c| self.load_capture(&previous.id, &c.file));
                turn
            })
            .collect();
        let when = history_view::when(previous.started_at);
        self.resuming = Some(previous);
        self.history.open = None;
        self.view = PanelView::Answer;
        self.toggle_session(sender);
        if self.running {
            self.status = format!("reanudando la sesión del {when}");
        } else {
            // No arrancó (sin audio…): no queda nada a medias.
            self.resuming = None;
        }
    }

    pub(super) fn draw_history(&self, w: &mut AppWidgets, sender: &ComponentSender<Self>) {
        if w.history_drawn == self.history.rev {
            return;
        }
        let name = |id: &str| {
            self.deps.modes.iter().find(|m| m.id.0 == id).map_or_else(|| id.to_owned(), |m| m.name.clone())
        };
        w.history_bar.set_visible(self.history.open.is_some());
        if let Some(s) = &self.history.open {
            history_view::fill_bar(&w.history_bar, s, self.history.tab, self.history.confirm_delete, sender);
        }
        match &self.history.open {
            Some(s) => {
                // Las capturas se leen solo al abrir la pestaña Preguntas.
                let captures = |turn: usize| -> Vec<gdk::Texture> {
                    s.captures_of(turn).filter_map(|c| self.load_capture(&s.id, &c.file)).collect()
                };
                history_view::fill_detail(
                    &w.history_box,
                    s,
                    &name(&s.mode.0),
                    self.history.tab,
                    &captures,
                    sender,
                );
            }
            None => history_view::fill_list(&w.history_box, &self.history.entries, &name, sender),
        }
        w.history_drawn = self.history.rev;
    }
}
