use std::{sync::Arc, time::Duration};

use cluer_application::{
    AutoSuggest, LiveTranscript, LlmCatalog, QuickAction, SessionController, SttCatalog, metered,
    start_transcription,
    use_cases::{
        onboarding::DataPlaces,
        overlay::{self, FoldButton},
        permissions::{self, PermissionRow},
        session::{STT_SAMPLE_RATE, SessionError},
    },
};
use cluer_domain::{
    model::{
        AudioChannel, AudioFrame, Mode, Screenshot, ScreenshotPolicy, Session, SessionCapture, SessionId,
        TranscriptEvent,
    },
    ports::{
        CaptureStore, CloakFeature, ConfigStore, GlobalHotkeys, HotkeyAction, LlmSettings, ModeRepository,
        Permission, PermissionChecker, ScreenCapturer, SessionRepository, SpeechToText, SttSettings, Support,
        WindowCloak,
    },
};
use futures::StreamExt;
use relm4::{
    ComponentParts, ComponentSender, SimpleComponent,
    gtk::{self, gdk, glib, prelude::*},
};

use crate::{
    ask,
    chat_view::{self, Turn},
    history_view::HistoryMsg,
    icons::{self, Icon},
    modes_view::ModesMsg,
    native_handle, permissions_view,
    pointer_watch::{self, ClickPass},
    settings_view::{Family, SettingsMsg},
    shortcuts_view::ShortcutsMsg,
    style, transcript_view,
    view::{self, AppWidgets, Drawn, set_class},
    welcome_view::WelcomeMsg,
};

mod captures;
mod history;
mod hotkeys;
mod local_models;
mod modes;
mod settings;
mod updates;
pub(crate) use updates::UpdateMsg;
mod welcome;

use history::HistoryState;
use hotkeys::ShortcutsState;
use modes::ModesState;
use settings::SettingsState;

/// El adaptador de macOS localiza la ventana por este título.
pub const WINDOW_TITLE: &str = "Cluer Overlay";

/// Dependencias inyectadas por el composition root.
#[derive(Debug)]
pub struct AppDeps {
    pub cloak: Arc<dyn WindowCloak>,
    pub screen: Arc<dyn ScreenCapturer>,
    pub session: SessionController,
    pub modes: Vec<Mode>,
    /// Dónde se guardan los modos propios y los de fábrica editados.
    pub mode_repo: Box<dyn ModeRepository>,
    /// Proveedores de transcripción y sus API keys.
    pub stt: SttCatalog,
    pub stt_settings: SttSettings,
    /// Modelos de transcripción que se descargan a este equipo.
    pub local_models: Arc<dyn cluer_domain::ports::LocalModelStore>,
    /// Proveedores del asistente y sus API keys.
    pub llm: LlmCatalog,
    pub llm_settings: LlmSettings,
    /// Permisos del sistema (micrófono, pantalla, audio del sistema).
    pub permissions: Box<dyn PermissionChecker>,
    /// Dónde se guardan los ajustes (sin secretos).
    pub config: Box<dyn ConfigStore>,
    /// Sesiones terminadas (historial).
    pub sessions: Box<dyn SessionRepository>,
    /// Capturas de las sesiones (archivos WebP).
    pub captures: Arc<dyn CaptureStore>,
    /// Id del modo con el que arrancar (el último usado).
    pub start_mode: Option<String>,
    /// Atajos de teclado globales.
    pub hotkeys: Box<dyn GlobalHotkeys>,
    /// Dónde se guarda cada cosa (para la introducción).
    pub places: DataPlaces,
    /// Versión de esta compilación (se ve en Ajustes).
    pub version: &'static str,
    /// Último release publicado (botón «Actualizar»).
    pub updates: Arc<dyn cluer_domain::ports::UpdateSource>,
}

/// Qué muestra el panel bajo la barra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelView {
    Answer,
    Transcript,
    Permissions,
    Settings,
    History,
    Shortcuts,
    Modes,
    /// Captura en grande (se vuelve a la vista anterior al cerrar).
    Image,
}

/// Interruptores de la barra.
#[derive(Debug, Clone, Copy)]
struct Flags {
    /// `true` = oculta en capturas y al compartir pantalla.
    invisible: bool,
    /// Adjuntar captura de pantalla al preguntar.
    with_screen: bool,
    /// El panel se cerró a mano; se vuelve a abrir con la siguiente pregunta o aviso.
    panel_closed: bool,
}

#[derive(Debug)]
pub struct AppModel {
    deps: AppDeps,
    /// Referencia a la ventana raíz (los widgets GTK son refcounted).
    window: gtk::Window,
    mode_idx: usize,
    running: bool,
    flags: Flags,
    view: PanelView,
    cloak_status: String,
    /// Estado informativo (modo, sesión, proveedor).
    status: String,
    /// Avisos y errores: abren el panel.
    notice: String,
    level_me: u8,
    level_them: u8,
    live: LiveTranscript,
    /// Cuándo sugerir solo, al oír una pregunta de "Ellos".
    auto: AutoSuggest,
    /// Conversación con el asistente; la última respuesta se completa en streaming.
    chat: Vec<Turn>,
    answering: bool,
    /// Los clics atraviesan el overlay.
    click_through: bool,
    /// Compartido con el vigilante del puntero (la parte transparente deja pasar clics).
    pass: ClickPass,
    /// Atajos globales (configurables).
    keys: ShortcutsState,
    /// Editor de modos.
    modes: ModesState,
    /// Estado de los permisos (se vuelve a leer al volver a la ventana).
    perm_rows: Vec<PermissionRow>,
    settings: SettingsState,
    history: HistoryState,
    /// Preguntas y respuestas de la sesión en curso (se guardan con ella).
    session_turns: Vec<(String, String)>,
    /// Sesión cuyo resumen se está escribiendo en el chat.
    pending_summary: Option<SessionId>,
    /// Sesión guardada que se está reanudando (lo nuevo se le suma al detener).
    resuming: Option<Session>,
    /// Capturas de la sesión en curso, enlazadas a sus preguntas.
    session_captures: Vec<SessionCapture>,
    /// Captura abierta en grande y la vista a la que se vuelve al cerrarla.
    viewer: Option<(gdk::Texture, PanelView)>,
    /// Proveedor y modelo de la última pregunta, para el pie del panel.
    assistant: String,
    /// Introducción de la primera vez (ventana aparte).
    welcome: welcome::WelcomeState,
    /// Versión nueva disponible (botón en el pie).
    update: Option<cluer_application::use_cases::updates::Update>,
}

#[derive(Debug)]
pub enum AppMsg {
    /// Versión nueva: comprobar, resultado y abrir la descarga.
    Update(updates::UpdateMsg),
    /// La ventana ya tiene superficie nativa: aplicar ocultación.
    Mapped,
    ToggleSession,
    /// Alterna entre invisible (oculta en capturas y en compartir pantalla) y visible.
    ToggleVisibility,
    /// Adjuntar o no la captura de pantalla al preguntar.
    ToggleScreen,
    /// Alterna el panel entre la respuesta y la transcripción.
    ToggleView,
    /// Plegar el panel o, si está plegado, desplegarlo.
    TogglePanel,
    /// Desplegar el panel (clic en el campo de texto).
    OpenPanel,
    ShowPermissions,
    ShowSettings,
    /// Acciones de la página de ajustes.
    Settings(SettingsMsg),
    /// Acciones de la página de historial.
    History(HistoryMsg),
    /// La captura que se acaba de mandar al asistente (para verla y guardarla).
    Captured(Screenshot),
    ShowImage(gdk::Texture),
    CloseImage,
    RequestPermission(Permission),
    OpenPermissionSettings(Permission),
    /// Volver a leer los permisos (al volver a Cluer o tras pedir uno).
    RefreshPermissions,
    /// Activar o desactivar que los clics atraviesen el overlay (botón o atajo global).
    ToggleClickThrough,
    /// Se pulsó un atajo global.
    Hotkey(HotkeyAction),
    /// Acciones de la página de atajos.
    Shortcuts(ShortcutsMsg),
    /// Acciones del editor de modos.
    Modes(ModesMsg),
    /// La introducción de la primera vez.
    Welcome(WelcomeMsg),
    /// Fin del click-through con tiempo (cuando no hay atajo global).
    EndClickThrough,
    /// Vaciar la conversación con el asistente.
    NewChat,
    /// Preguntar al asistente, con texto escrito o sin él.
    Ask(Option<String>),
    /// Acción rápida del menú (¿Qué digo?, seguimiento, resumen).
    Quick(QuickAction),
    ModeChanged(u32),
    /// Volumen 0–100 de un canal.
    Level(AudioChannel, u8),
    /// Aviso o error para la persona.
    Notice(String),
    Transcript(TranscriptEvent),
    AnswerToken(String),
    AnswerDone,
    AnswerFailed(String),
}

/// Barra de 8 celdas; se llena al 50 % de la escala (la voz rara vez pasa de ahí).
fn bar(level: u8) -> String {
    let n = (usize::from(level) * 8 / 50).min(8);
    format!("{}{}", "▮".repeat(n), "▯".repeat(8 - n))
}

fn support_icon(s: &Support) -> &'static str {
    match s {
        Support::Full => "✔",
        Support::Partial(_) => "◐",
        Support::Unsupported(_) => "✘",
    }
}

impl SimpleComponent for AppModel {
    type Input = AppMsg;
    type Output = ();
    type Init = AppDeps;
    type Root = gtk::Window;
    type Widgets = AppWidgets;

    fn init_root() -> Self::Root {
        gtk::Window::builder()
            .title(WINDOW_TITLE)
            .decorated(false)
            // Tamaño fijo: si la ventana se ajusta al contenido, en macOS solo se redibuja
            // la parte vieja al crecer. La zona libre es transparente.
            .resizable(true)
            .default_width(view::WINDOW_WIDTH)
            .default_height(view::WINDOW_HEIGHT)
            .css_classes(["cluer-overlay"])
            .build()
    }

    fn init(deps: Self::Init, window: Self::Root, sender: ComponentSender<Self>) -> ComponentParts<Self> {
        style::install();
        let names: Vec<String> = deps.modes.iter().map(|m| m.name.clone()).collect();
        let mode_idx = deps
            .start_mode
            .as_ref()
            .and_then(|id| deps.modes.iter().position(|m| &m.id.0 == id))
            .unwrap_or(0);
        let keys = ShortcutsState::default();
        let widgets = view::build(&window, &names, mode_idx, &keys.capturing, &sender);
        {
            let s = sender.clone();
            window.connect_map(move |_| s.input(AppMsg::Mapped));
        }
        {
            // Al volver a Cluer (p. ej. desde Ajustes del Sistema) se releen los permisos.
            let s = sender.clone();
            window.connect_is_active_notify(move |w| {
                if w.is_active() {
                    s.input(AppMsg::RefreshPermissions);
                }
            });
        }
        let model = AppModel {
            deps,
            window: window.clone(),
            mode_idx,
            running: false,
            flags: Flags { invisible: true, with_screen: true, panel_closed: false },
            view: PanelView::Answer,
            cloak_status: "Aplicando ocultación…".into(),
            status: "sesión detenida".into(),
            notice: String::new(),
            level_me: 0,
            level_them: 0,
            live: LiveTranscript::default(),
            auto: AutoSuggest::default(),
            chat: vec![],
            answering: false,
            click_through: false,
            pass: ClickPass::default(),
            keys,
            modes: ModesState::default(),
            perm_rows: vec![],
            settings: SettingsState::default(),
            history: HistoryState::default(),
            session_turns: vec![],
            pending_summary: None,
            resuming: None,
            session_captures: vec![],
            viewer: None,
            assistant: String::new(),
            welcome: welcome::WelcomeState::default(),
            update: None,
        };
        let mut model = model;
        pointer_watch::watch(&window, &widgets.frame, model.deps.cloak.clone(), &model.pass);
        pointer_watch::keep_on_top(&window, model.deps.cloak.clone());
        let saved = model.deps.config.load().ok();

        model.settings = SettingsState::load(
            saved.as_ref(),
            model.current_default(Family::Llm),
            model.current_default(Family::Stt),
        );
        model.settings.save_captures = saved.as_ref().is_none_or(|c| c.save_captures);
        model.keys.overrides = saved.as_ref().map(|c| c.hotkeys.clone()).unwrap_or_default();
        model.welcome.flow = saved.as_ref().is_none_or(|c| !c.onboarded).then(Default::default);
        model.apply_shortcuts(&sender);
        Self::schedule_update_checks(&sender);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: AppMsg, sender: ComponentSender<Self>) {
        match msg {
            AppMsg::Update(m) => self.on_update(m, &sender),
            AppMsg::Mapped => {
                self.apply_cloak();
                self.refresh_permissions();
                if self.welcome.flow.is_some() {
                    self.on_welcome(WelcomeMsg::Resume);
                } else if permissions::needs_attention(&self.perm_rows) {
                    self.view = PanelView::Permissions;
                }
            }
            AppMsg::ShowPermissions => {
                self.refresh_permissions();
                self.view = PanelView::Permissions;
                self.flags.panel_closed = false;
            }
            AppMsg::RequestPermission(p) => self.request_permission(p, &sender),
            AppMsg::OpenPermissionSettings(p) => {
                if let Err(e) = self.deps.permissions.open_settings(p) {
                    self.notify(e.to_string());
                }
            }
            AppMsg::RefreshPermissions => self.refresh_permissions(),
            AppMsg::ShowSettings => self.show_settings(),
            AppMsg::Settings(m) => self.on_settings(m, &sender),
            AppMsg::History(m) => self.on_history(m, &sender),
            AppMsg::Captured(shot) => self.on_captured(&shot, &sender),
            AppMsg::ShowImage(texture) => self.show_image(texture),
            AppMsg::CloseImage => self.close_image(),
            AppMsg::ModeChanged(i) => {
                self.mode_idx = usize::try_from(i).unwrap_or(0);
                self.modes.rev += 1;
                if let Err(e) = self.save_config() {
                    tracing::warn!(error = %e, "no se pudo recordar el modo");
                }
            }
            AppMsg::Notice(s) => self.notify(s),
            AppMsg::Transcript(ev) => self.on_transcript(ev, &sender),
            AppMsg::Level(AudioChannel::Me, l) => self.level_me = l,
            AppMsg::Level(AudioChannel::Them, l) => self.level_them = l,
            AppMsg::ToggleSession => self.toggle_session(&sender),
            AppMsg::ToggleVisibility => self.toggle_visibility(),
            AppMsg::ToggleScreen => self.flags.with_screen = !self.flags.with_screen,
            AppMsg::ToggleView => {
                self.flags.panel_closed = false;
                self.view = match self.view {
                    PanelView::Answer => PanelView::Transcript,
                    PanelView::Transcript
                    | PanelView::Permissions
                    | PanelView::Settings
                    | PanelView::History
                    | PanelView::Shortcuts
                    | PanelView::Modes
                    | PanelView::Image => PanelView::Answer,
                };
            }
            AppMsg::TogglePanel if self.flags.panel_closed => self.flags.panel_closed = false,
            AppMsg::TogglePanel => {
                self.flags.panel_closed = true;
                self.notice.clear();
            }
            AppMsg::OpenPanel => self.flags.panel_closed = false,
            AppMsg::Ask(q) => {
                let q = q.map(|q| q.trim().to_owned()).filter(|q| !q.is_empty());
                self.ask(q.clone().unwrap_or_default(), q, &sender);
            }
            AppMsg::Quick(a) => self.ask(a.label().into(), a.prompt().map(str::to_owned), &sender),
            AppMsg::ToggleClickThrough => self.set_click_through(!self.click_through, &sender),
            AppMsg::Hotkey(a) => self.on_hotkey(a, &sender),
            AppMsg::Shortcuts(m) => self.on_shortcuts(m, &sender),
            AppMsg::Modes(m) => self.on_modes(m),
            AppMsg::Welcome(m) => self.on_welcome(m),
            AppMsg::EndClickThrough => self.set_click_through(false, &sender),
            AppMsg::NewChat => {
                if !self.answering {
                    self.chat.clear();
                    self.notice.clear();
                    self.view = PanelView::Answer;
                }
            }
            AppMsg::AnswerToken(t) => {
                if let Some(turn) = self.chat.last_mut() {
                    turn.answer.push_str(&t);
                }
            }
            AppMsg::AnswerDone => self.answer_done(),
            AppMsg::AnswerFailed(e) => self.answer_failed(&e),
        }
        self.leave_shortcuts_if_hidden(&sender);
    }

    fn update_view(&self, w: &mut AppWidgets, sender: ComponentSender<Self>) {
        self.draw_bar(w);
        let transcript = self.view == PanelView::Transcript;
        let page = self.view != PanelView::Answer;
        let has_content = page || !self.chat.is_empty() || !self.notice.is_empty() || self.update.is_some();
        let (show, fold) = overlay::panel_state(self.flags.panel_closed, has_content);
        w.content.set_visible(show);
        w.back_btn.set_visible(fold.is_some());
        if let Some(f) = fold
            && w.drawn.fold != Some(f)
        {
            w.drawn.fold = Some(f);
            let (icon, tip) = match f {
                FoldButton::Fold => (Icon::ArrowLeft, "Plegar"),
                FoldButton::Unfold => (Icon::ArrowDown, "Desplegar"),
            };
            icons::set(&w.back_btn, icon, view::ICON);
            w.back_btn.set_tooltip_text(Some(tip));
        }
        w.stack.set_visible_child_name(match self.view {
            PanelView::Answer => "chat",
            PanelView::Transcript => "transcript",
            PanelView::Permissions => "permissions",
            PanelView::Settings => "settings",
            PanelView::History => "history",
            PanelView::Shortcuts => "shortcuts",
            PanelView::Modes => "modes",
            PanelView::Image => "image",
        });
        w.stack.set_visible(page || !self.chat.is_empty());
        w.header.set_visible(page);
        w.panel_title.set_label(match self.view {
            PanelView::Transcript => "TRANSCRIPCIÓN",
            PanelView::Settings => "AJUSTES",
            PanelView::History => "HISTORIAL",
            PanelView::Shortcuts => "ATAJOS DE TECLADO",
            PanelView::Modes => "MODOS",
            PanelView::Image => "CAPTURA",
            PanelView::Answer | PanelView::Permissions => "PERMISOS",
        });
        if self.view == PanelView::Settings {
            self.draw_settings(&mut w.settings, false, &sender);
        }
        if self.view == PanelView::History {
            self.draw_history(w, &sender);
        }
        if self.view == PanelView::Image {
            self.draw_viewer(w);
        }
        self.draw_welcome(&mut w.welcome, &sender);
        self.draw_shortcuts(w, &sender);
        self.draw_modes(w, &sender);
        w.levels.set_visible(transcript && self.running);
        if w.perm_drawn != self.perm_rows {
            permissions_view::fill(&w.perm_box, &self.perm_rows, &sender);
            w.perm_drawn.clone_from(&self.perm_rows);
        }
        w.levels.set_label(&format!("Yo {}  Ellos {}", bar(self.level_me), bar(self.level_them)));
        self.draw_chat(w, &sender);
        // Solo se rehacen las burbujas si cambió algo (el panel se redibuja con cada nivel de audio).
        let lines = self.live.lines(transcript_view::VISIBLE_LINES);
        if w.transcript_drawn != lines {
            transcript_view::fill(&w.transcript_box, &lines, "La transcripción aparecerá aquí.");
            w.transcript_drawn = lines;
            if transcript {
                // Tras colocar las burbujas nuevas, para que el final ya cuente en el scroll.
                let scroll = w.transcript_scroll.clone();
                glib::idle_add_local_once(move || scroll_to_end(&scroll));
            }
        }
        w.notice.set_visible(!self.notice.is_empty());
        w.notice.set_label(&self.notice);
        w.status.set_label(&format!("Modo: {} · {}{}", self.mode_name(), self.status, self.assistant));
        self.draw_update(w);
    }
}

/// Mantener visible lo último.
fn scroll_to_end(scroll: &gtk::ScrolledWindow) {
    let adj = scroll.vadjustment();
    adj.set_value(adj.upper());
}

impl AppModel {
    fn notify(&mut self, text: String) {
        self.notice = text;
        self.flags.panel_closed = false;
    }

    /// Dibuja los turnos nuevos y rehace solo la última respuesta si cambió.
    /// Íconos y clases de la barra; solo se redibujan si cambió su estado.
    fn draw_bar(&self, w: &mut AppWidgets) {
        let transcript = self.view == PanelView::Transcript;
        let now = Drawn {
            invisible: Some(self.flags.invisible),
            running: Some(self.running),
            with_screen: Some(self.flags.with_screen),
            transcript: Some(transcript),
            // El botón de plegar lo dibuja `update_view`.
            fold: w.drawn.fold,
        };
        if w.drawn.invisible != now.invisible {
            icons::set(
                &w.cloak_btn,
                if self.flags.invisible { Icon::Incognito } else { Icon::Eye },
                view::ICON,
            );
            w.cloak_btn.set_tooltip_text(Some(if self.flags.invisible {
                "Indetectable: no sale en capturas ni al compartir pantalla"
            } else {
                "Visible: sale en capturas y al compartir pantalla"
            }));
            set_class(&w.frame, "cloaked", self.flags.invisible);
            style::hide_tooltips(self.flags.invisible);
            set_class(&w.cloak_btn, "active", self.flags.invisible);
        }
        if w.drawn.running != now.running {
            icons::set(&w.session_btn, if self.running { Icon::Stop } else { Icon::Wave }, view::ICON);
            set_class(&w.session_btn, "live", self.running);
        }
        if w.drawn.with_screen != now.with_screen {
            icons::set(
                &w.screen_btn,
                if self.flags.with_screen { Icon::Screen } else { Icon::ScreenOff },
                view::ICON,
            );
            w.screen_btn.set_tooltip_text(Some(if self.flags.with_screen {
                "Se adjunta captura de pantalla al preguntar"
            } else {
                "Sin captura de pantalla: solo la conversación"
            }));
        }
        if w.drawn.transcript != now.transcript {
            view::set_view_button(&w.view_btn, transcript);
            set_class(&w.view_btn, "active", transcript);
        }
        w.drawn = now;
        w.new_chat_btn.set_visible(!self.chat.is_empty());
        w.new_chat_btn.set_sensitive(!self.answering);
        w.send_btn.set_sensitive(!self.answering);
        w.logo_btn.set_tooltip_text(Some(&self.cloak_status));
        set_class(&w.frame, "passthrough", self.click_through);
        w.modes_btn.set_tooltip_text(Some(&format!("Modo: {}", self.mode_name())));
    }

    fn mode_name(&self) -> &str {
        self.deps.modes.get(self.mode_idx).map_or("?", |m| m.name.as_str())
    }

    fn toggle_session(&mut self, sender: &ComponentSender<Self>) {
        if self.running {
            self.running = false;
            self.finish_session(sender);
            self.level_me = 0;
            self.level_them = 0;
            return;
        }
        let Some(mode) = self.deps.modes.get(self.mode_idx).map(|m| m.id.clone()) else {
            self.notify("No hay ningún modo seleccionado.".into());
            return;
        };
        // Se avisa pero no se bloquea: sin permiso, ese canal llega en silencio.
        let warn =
            permissions::missing(&*self.deps.permissions, &[Permission::Microphone, Permission::SystemAudio]);
        self.notice.clear();
        match self.deps.session.start(mode) {
            Ok(report) => {
                self.running = true;
                self.live = LiveTranscript::default();
                self.auto.reset();
                self.session_turns.clear();
                self.session_captures.clear();
                let failed: Vec<String> = report.failed.iter().map(|(c, e)| format!("{c:?}: {e}")).collect();
                let stt = match self.deps.stt.build(&self.deps.stt_settings) {
                    Ok(stt) => Some(stt),
                    Err(e) => {
                        self.notify(format!("Sin transcripción: {e}. Pon la API key en ▦ → Ajustes…"));
                        None
                    }
                };
                if let Some(stt) = &stt {
                    self.status = format!("transcribiendo con {}", stt.provider_id());
                    if !failed.is_empty() {
                        self.notify(format!("Sesión degradada. Fallos: {}", failed.join(" | ")));
                    }
                }
                if let Some(warn) = warn {
                    self.notify(warn);
                }
                for (ch, rx) in self.deps.session.take_frame_receivers() {
                    spawn_channel(ch, rx, stt.clone(), sender);
                }
            }
            Err(SessionError::NoAudio(errs)) => {
                self.notify(format!("Sin audio: {errs:?}"));
            }
            Err(e) => self.notify(e.to_string()),
        }
    }
}

/// Sin atajo global, el click-through se apaga solo pasado este tiempo
/// (si no, no habría forma de volver a hacer clic en Cluer).
const CLICK_THROUGH_FALLBACK: Duration = Duration::from_secs(10);

/// Error de transcripción de un canal: al registro y al panel, con el nombre del canal.
fn channel_error(sender: &ComponentSender<AppModel>, ch: AudioChannel, e: &impl std::fmt::Display) {
    let who = match ch {
        AudioChannel::Me => "Yo (micrófono)",
        AudioChannel::Them => "Ellos (audio del sistema)",
    };
    tracing::warn!(canal = who, error = %e, "fallo en la transcripción");
    sender.input(AppMsg::Notice(format!("Transcripción de {who}: {e}")));
}

/// Medidor + transcripción de un canal. El audio pasa por el medidor y sigue hacia el STT.
fn spawn_channel(
    ch: AudioChannel,
    rx: std::sync::mpsc::Receiver<AudioFrame>,
    stt: Option<Arc<dyn SpeechToText>>,
    sender: &ComponentSender<AppModel>,
) {
    let s = sender.clone();
    let frames = match metered(rx, move |level| s.input(AppMsg::Level(ch, level))) {
        Ok(frames) => frames,
        Err(e) => return sender.input(AppMsg::Notice(format!("Medidor {ch:?}: {e}"))),
    };
    let Some(stt) = stt else {
        // Sin STT: vaciar el canal para que el medidor siga funcionando.
        drop(std::thread::spawn(move || frames.iter().for_each(drop)));
        return;
    };
    let s = sender.clone();
    relm4::spawn(async move {
        match start_transcription(&stt, ch, STT_SAMPLE_RATE, frames).await {
            Ok(mut events) => {
                while let Some(ev) = events.next().await {
                    match ev {
                        Ok(ev) => s.input(AppMsg::Transcript(ev)),
                        Err(e) => channel_error(&s, ch, &e),
                    }
                }
            }
            Err(e) => channel_error(&s, ch, &e),
        }
    });
}

impl AppModel {
    fn apply_cloak(&mut self) {
        let wref = native_handle::window_ref(&self.window);
        let caps = self.deps.cloak.capabilities();
        let errors = self.deps.cloak.apply_overlay_defaults(&wref);
        let mut lines = vec![format!("Ocultación [{}] ventana={:?}", caps.platform, wref.raw)];
        for f in [
            CloakFeature::ExcludeFromCapture,
            CloakFeature::AlwaysOnTop,
            CloakFeature::HideFromTaskbar,
            CloakFeature::ClickThrough,
            CloakFeature::NoAnimations,
        ] {
            let sup = caps.support(f);
            let err =
                errors.iter().find(|(k, _)| *k == f).map(|(_, e)| format!(" → {e}")).unwrap_or_default();
            lines.push(format!("  {} {f:?}{err}", support_icon(&sup)));
        }
        self.cloak_status = lines.join("\n");
    }

    /// Pasa el evento a la transcripción y, si toca, sugiere qué responder sin que se pida.
    fn on_transcript(&mut self, ev: TranscriptEvent, sender: &ComponentSender<Self>) {
        let suggest = self
            .deps
            .modes
            .get(self.mode_idx)
            .is_some_and(|mode| self.auto.should_suggest(mode, &ev, self.answering));
        let heard = match &ev {
            TranscriptEvent::Final(u) => u.text.clone(),
            TranscriptEvent::Partial { .. } => String::new(),
        };
        self.live.apply(ev);
        if suggest {
            self.ask(format!("Sugerencia para: «{heard}»"), None, sender);
        }
    }

    /// `bubble` es lo que se ve en el chat; `question`, lo que se envía (`None` = "¿qué digo?").
    fn ask(&mut self, bubble: String, question: Option<String>, sender: &ComponentSender<Self>) {
        if self.answering {
            return;
        }
        let llm = match self.deps.llm.build(&self.deps.llm_settings) {
            Ok(llm) => llm,
            Err(e) => {
                self.notify(format!("Asistente: {e}. Pon la API key en ▦ → Ajustes…"));
                return;
            }
        };
        let Some(mut mode) = self.deps.modes.get(self.mode_idx).cloned() else {
            self.notify("No hay ningún modo seleccionado.".into());
            return;
        };
        if !self.flags.with_screen {
            mode.screenshot = ScreenshotPolicy::Never;
        } else if let Some(warn) =
            permissions::missing(&*self.deps.permissions, &[Permission::ScreenRecording])
        {
            // Sin permiso la captura falla igual: se pregunta solo con la conversación.
            mode.screenshot = ScreenshotPolicy::Never;
            self.notify(warn);
        }
        let history = chat_view::history(&self.chat);
        self.chat.push(Turn::new(bubble, "", mode.screenshot != ScreenshotPolicy::Never));
        self.notice.clear();
        self.assistant = format!(" · Asistente: {} ({})", llm.backend_name(), llm.model());
        self.answering = true;
        self.view = PanelView::Answer;
        self.flags.panel_closed = false;
        let q = ask::Question { mode, transcript: self.live.transcript().clone(), text: question, history };
        ask::spawn(self.deps.screen.clone(), llm, q, sender);
    }

    fn set_click_through(&mut self, on: bool, sender: &ComponentSender<Self>) {
        if on == self.click_through {
            return;
        }
        // En Linux lo aplica el vigilante con la región de entrada (también en Wayland).
        if !native_handle::USES_INPUT_REGION {
            let wref = native_handle::window_ref(&self.window);
            if let Err(e) = self.deps.cloak.set_click_through(&wref, on) {
                return self.notify(format!("Click-through: {e}"));
            }
            self.pass.applied.set(on);
        }
        self.click_through = on;
        self.pass.user.set(on);
        if on && self.shortcut(HotkeyAction::ToggleClickThrough).is_none() {
            let s = sender.clone();
            glib::timeout_add_local_once(CLICK_THROUGH_FALLBACK, move || s.input(AppMsg::EndClickThrough));
        }
    }

    fn refresh_permissions(&mut self) {
        self.perm_rows = permissions::rows(&*self.deps.permissions);
    }

    fn request_permission(&mut self, p: Permission, sender: &ComponentSender<Self>) {
        if let Err(e) = self.deps.permissions.request(p) {
            return self.notify(e.to_string());
        }
        // La respuesta llega cuando la persona contesta el aviso del sistema.
        let s = sender.clone();
        glib::timeout_add_local_once(Duration::from_secs(2), move || s.input(AppMsg::RefreshPermissions));
    }

    fn toggle_visibility(&mut self) {
        let wref = native_handle::window_ref(&self.window);
        let invisible = !self.flags.invisible;
        match self.deps.cloak.set_excluded_from_capture(&wref, invisible) {
            Ok(()) => self.flags.invisible = invisible,
            Err(e) => self.notify(format!("No se pudo cambiar la visibilidad: {e}")),
        }
    }
}
