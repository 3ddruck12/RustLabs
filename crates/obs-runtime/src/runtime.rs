use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::RuntimeError;
use crate::session::Session;
use crate::types::{
    CapabilitiesSnapshot, GameWindow, RecordingInfo, RuntimeConfig, StreamSettings,
    VideoEncoderChoice,
};

enum WorkerMsg {
    Job(Box<dyn FnOnce(&mut Session) + Send>),
    Shutdown,
}

/// Handle to the thread that owns libobs. Command handlers call this and never touch libobs.
pub struct ObsRuntime {
    tx: Option<Sender<WorkerMsg>>,
    join: Option<JoinHandle<()>>,
    poisoned: Arc<AtomicBool>,
}

impl ObsRuntime {
    pub fn start(config: RuntimeConfig) -> Result<Self, RuntimeError> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let poisoned = Arc::new(AtomicBool::new(false));
        let worker_poison = Arc::clone(&poisoned);
        let join = thread::Builder::new()
            .name("obs-runtime".into())
            .spawn(move || worker(config, rx, ready_tx, worker_poison))
            .map_err(|err| {
                RuntimeError::message(format!("Couldn't start the streaming engine thread: {err}"))
            })?;

        match ready_rx.recv_timeout(Duration::from_secs(90)) {
            Ok(Ok(())) => Ok(Self {
                tx: Some(tx),
                join: Some(join),
                poisoned,
            }),
            Ok(Err(err)) => {
                let _ = join.join();
                Err(err)
            }
            Err(_) => {
                let _ = tx.send(WorkerMsg::Shutdown);
                let _ = join.join();
                Err(RuntimeError::Timeout)
            }
        }
    }

    pub fn capabilities(&self) -> Result<CapabilitiesSnapshot, RuntimeError> {
        self.call(Duration::from_secs(30), |session| session.capabilities())
    }

    pub fn game_windows(&self) -> Result<Vec<GameWindow>, RuntimeError> {
        self.call(Duration::from_secs(15), |session| session.game_windows())
    }

    pub fn record_display(
        &self,
        path: &Path,
        seconds: u64,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let info = self.start_display_recording(path, encoder)?;
        thread::sleep(Duration::from_secs(seconds));
        self.stop_recording()?;
        Ok(info)
    }

    pub fn record_browser(
        &self,
        url: &str,
        path: &Path,
        seconds: u64,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let url = url.to_string();
        let path = path.to_path_buf();
        let info = self.call(Duration::from_secs(60), move |session| {
            session.start_browser_recording(&url, &path, encoder)
        })?;
        thread::sleep(Duration::from_secs(seconds));
        self.stop_recording()?;
        Ok(info)
    }

    pub fn record_game(
        &self,
        query: &str,
        path: &Path,
        seconds: u64,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let query = query.to_string();
        let path = path.to_path_buf();
        let info = self.call(Duration::from_secs(30), move |session| {
            session.start_game_recording(&query, &path, encoder)
        })?;
        thread::sleep(Duration::from_secs(seconds));
        self.stop_recording()?;
        Ok(info)
    }

    pub fn start_display_recording(
        &self,
        path: &Path,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let path = path.to_path_buf();
        self.call(Duration::from_secs(30), move |session| {
            session.start_display_recording(&path, encoder)
        })
    }

    pub fn stop_recording(&self) -> Result<(), RuntimeError> {
        self.call(Duration::from_secs(30), |session| session.stop_recording())
    }

    pub fn start_display_stream(&self, settings: StreamSettings<'_>) -> Result<(), RuntimeError> {
        let server = settings.server.to_string();
        let key = settings.key.to_string();
        let video_bitrate_kbps = settings.video_bitrate_kbps;
        let prefer_hardware = settings.prefer_hardware;
        self.call(Duration::from_secs(30), move |session| {
            session.start_stream(StreamSettings {
                server: &server,
                key: &key,
                video_bitrate_kbps,
                prefer_hardware,
            })
        })
    }

    pub fn stop_stream(&self) -> Result<(), RuntimeError> {
        self.call(Duration::from_secs(30), |session| session.stop_stream())
    }

    /// `hwnd` is the native preview popup. `width` and `height` are physical pixels.
    pub fn update_preview(
        &self,
        hwnd: isize,
        width: u32,
        height: u32,
        visible: bool,
    ) -> Result<(), RuntimeError> {
        self.call(Duration::from_secs(30), move |session| {
            session.update_preview(hwnd, width, height, visible)
        })
    }

    pub fn shutdown(&mut self) -> Result<(), RuntimeError> {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(WorkerMsg::Shutdown);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        Ok(())
    }

    fn call<T: Send + 'static>(
        &self,
        timeout: Duration,
        job: impl FnOnce(&mut Session) -> Result<T, RuntimeError> + Send + 'static,
    ) -> Result<T, RuntimeError> {
        if self.poisoned.load(Ordering::SeqCst) {
            return Err(RuntimeError::message(
                "The streaming engine crashed. Restart RustLabs.",
            ));
        }
        let Some(tx) = &self.tx else {
            return Err(RuntimeError::Stopped);
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        let poisoned = Arc::clone(&self.poisoned);
        let wrapped = Box::new(move |session: &mut Session| {
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| job(session)));
            let mapped = match result {
                Ok(value) => value,
                Err(_) => {
                    poisoned.store(true, Ordering::SeqCst);
                    Err(RuntimeError::message(
                        "The streaming engine crashed while handling that request.",
                    ))
                }
            };
            let _ = reply_tx.send(mapped);
        });
        tx.send(WorkerMsg::Job(wrapped))
            .map_err(|_| RuntimeError::Stopped)?;
        match reply_rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(RuntimeError::Timeout),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(RuntimeError::Stopped),
        }
    }
}

impl Drop for ObsRuntime {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn worker(
    config: RuntimeConfig,
    rx: Receiver<WorkerMsg>,
    ready_tx: Sender<Result<(), RuntimeError>>,
    poisoned: Arc<AtomicBool>,
) {
    let mut session = match Session::start(&config) {
        Ok(session) => session,
        Err(err) => {
            let _ = ready_tx.send(Err(err));
            return;
        }
    };
    if ready_tx.send(Ok(())).is_err() {
        return;
    }
    while let Ok(message) = rx.recv() {
        match message {
            WorkerMsg::Shutdown => break,
            WorkerMsg::Job(job) => {
                job(&mut session);
                if poisoned.load(Ordering::SeqCst) {
                    break;
                }
            }
        }
    }
}
