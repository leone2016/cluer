//! Caso de uso "Start/Stop session": arranca las fuentes de audio (mic + sistema)
//! y gestiona el ciclo de vida de la sesión. La conexión audio → STT se añade en la etapa 4.

use std::{
    sync::{Arc, mpsc::Receiver},
    time::SystemTime,
};

use cluer_domain::{
    AdapterError,
    model::{AudioChannel, AudioFrame, ModeId, Session, SessionState},
    ports::{AudioSource, AudioStream},
};

pub const STT_SAMPLE_RATE: u32 = 16_000;

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("ya hay una sesión en curso")]
    AlreadyRunning,
    #[error("no hay sesión en curso")]
    NotRunning,
    #[error("no se pudo iniciar ninguna fuente de audio: {0:?}")]
    NoAudio(Vec<(AudioChannel, AdapterError)>),
}

#[derive(Debug)]
pub struct SessionController {
    sources: Vec<Arc<dyn AudioSource>>,
    session: Option<Session>,
    streams: Vec<(AudioChannel, AudioStream)>,
}

/// Resultado de iniciar: qué canales arrancaron y cuáles fallaron (sesión degradada).
#[derive(Debug)]
pub struct StartReport {
    pub started: Vec<AudioChannel>,
    pub failed: Vec<(AudioChannel, AdapterError)>,
}

impl SessionController {
    pub fn new(sources: Vec<Arc<dyn AudioSource>>) -> Self {
        Self { sources, session: None, streams: vec![] }
    }

    pub fn current(&self) -> Option<&Session> {
        self.session.as_ref()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.session.as_ref().map(|s| s.state), Some(SessionState::Running))
    }

    pub fn start(&mut self, mode: ModeId) -> Result<StartReport, SessionError> {
        if self.is_running() {
            return Err(SessionError::AlreadyRunning);
        }
        let mut started = vec![];
        let mut failed = vec![];
        for src in &self.sources {
            match src.start(STT_SAMPLE_RATE) {
                Ok(stream) => {
                    started.push(src.channel());
                    self.streams.push((src.channel(), stream));
                }
                Err(e) => failed.push((src.channel(), e)),
            }
        }
        if started.is_empty() {
            return Err(SessionError::NoAudio(failed));
        }
        let mut s = Session::new(mode);
        s.state = SessionState::Running;
        s.started_at = Some(SystemTime::now());
        self.session = Some(s);
        Ok(StartReport { started, failed })
    }

    /// Entrega los receptores de audio para que la capa de transcripción (o la UI) los consuma.
    /// El controlador conserva los streams para poder detenerlos en `stop()`.
    pub fn take_frame_receivers(&mut self) -> Vec<(AudioChannel, Receiver<AudioFrame>)> {
        self.streams.iter_mut().filter_map(|(ch, st)| st.take_frames().map(|rx| (*ch, rx))).collect()
    }

    pub fn stop(&mut self) -> Result<Session, SessionError> {
        let mut s = self.session.take().ok_or(SessionError::NotRunning)?;
        for (_, st) in self.streams.drain(..) {
            st.stop();
        }
        s.state = SessionState::Stopped;
        s.ended_at = Some(SystemTime::now());
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    };

    #[derive(Debug)]
    struct FakeSource {
        ch: AudioChannel,
        ok: bool,
        stopped: Arc<AtomicBool>,
    }
    impl AudioSource for FakeSource {
        fn channel(&self) -> AudioChannel {
            self.ch
        }
        fn backend_name(&self) -> &'static str {
            "fake"
        }
        fn start(&self, _: u32) -> Result<AudioStream, AdapterError> {
            if !self.ok {
                return Err(AdapterError::PermissionDenied("mic".into()));
            }
            let (_tx, rx) = mpsc::channel();
            let flag = self.stopped.clone();
            Ok(AudioStream::new(rx, move || flag.store(true, Ordering::SeqCst)))
        }
    }

    fn src(ch: AudioChannel, ok: bool) -> (Arc<dyn AudioSource>, Arc<AtomicBool>) {
        let f = Arc::new(AtomicBool::new(false));
        (Arc::new(FakeSource { ch, ok, stopped: f.clone() }), f)
    }

    #[test]
    fn start_stop_lifecycle() {
        let (me, me_stopped) = src(AudioChannel::Me, true);
        let (them, _) = src(AudioChannel::Them, true);
        let mut c = SessionController::new(vec![me, them]);
        let r = c.start(ModeId("general".into())).unwrap();
        assert_eq!(r.started.len(), 2);
        assert!(matches!(c.start(ModeId("general".into())), Err(SessionError::AlreadyRunning)));
        let s = c.stop().unwrap();
        assert_eq!(s.state, SessionState::Stopped);
        assert!(me_stopped.load(Ordering::SeqCst));
    }

    #[test]
    fn degraded_when_one_source_fails() {
        let (me, _) = src(AudioChannel::Me, false);
        let (them, _) = src(AudioChannel::Them, true);
        let mut c = SessionController::new(vec![me, them]);
        let r = c.start(ModeId("general".into())).unwrap();
        assert_eq!(r.started, vec![AudioChannel::Them]);
        assert_eq!(r.failed.len(), 1);
    }

    #[test]
    fn stop_without_session_and_current() {
        let (me, _) = src(AudioChannel::Me, true);
        let mut c = SessionController::new(vec![me]);
        assert!(c.current().is_none());
        assert!(matches!(c.stop(), Err(SessionError::NotRunning)));
        c.start(ModeId("general".into())).unwrap();
        assert!(c.current().is_some());
        assert_eq!(c.take_frame_receivers().len(), 1);
        assert!(c.take_frame_receivers().is_empty());
        assert!(SessionError::AlreadyRunning.to_string().contains("en curso"));
    }

    #[test]
    fn fails_when_no_audio() {
        let (me, _) = src(AudioChannel::Me, false);
        let mut c = SessionController::new(vec![me]);
        assert!(matches!(c.start(ModeId("general".into())), Err(SessionError::NoAudio(_))));
    }
}
