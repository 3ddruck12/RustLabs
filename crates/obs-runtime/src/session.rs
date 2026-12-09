use std::path::{Path, PathBuf};

use libobs_simple::output::simple::ManagedSimpleOutput;
use libobs_simple::output::simple::{
    HardwareCodec, HardwarePreset, ObsContextSimpleExt, OutputFormat, X264Preset,
};
use libobs_simple::output::streaming::ObsContextStreamingExt;
use libobs_simple::sources::windows::{
    GameCaptureSourceBuilder, MonitorCaptureSourceBuilder, ObsDisplayCaptureMethod,
    ObsGameCaptureMode, WindowSearchMode,
};
use libobs_wrapper::context::ObsContext;
use libobs_wrapper::data::output::{ObsOutputRef, ObsOutputTrait};
use libobs_wrapper::data::video::ObsVideoInfoBuilder;
use libobs_wrapper::data::ObsDataSetters;
use libobs_wrapper::display::{
    ObsDisplayCreationData, ObsDisplayRef, ObsWindowHandle, PreviewTarget, ShowHideTrait,
    WindowPositionTrait,
};
use libobs_wrapper::scenes::{ObsSceneRef, SceneItemTrait};
use libobs_wrapper::sources::ObsSourceBuilder;
use libobs_wrapper::utils::{ObsPath, StartupInfo};

use crate::error::{engine, RuntimeError};
use crate::logger::TracingObsLogger;
use crate::types::{
    CapabilitiesSnapshot, EncoderInfo, GameWindow, RecordingInfo, RuntimeConfig, StreamSettings,
    VideoEncoderChoice,
};

/// Owns the libobs context. Only the dedicated runtime thread touches this.
pub(crate) struct Session {
    preview: Option<ObsDisplayRef>,
    display_scene: Option<ObsSceneRef>,
    recording: Option<ManagedSimpleOutput>,
    stream: Option<ObsOutputRef>,
    context: ObsContext,
}

impl Session {
    pub(crate) fn start(config: &RuntimeConfig) -> Result<Self, RuntimeError> {
        std::fs::create_dir_all(&config.module_config_dir).map_err(|err| {
            RuntimeError::message(format!(
                "Couldn't create the OBS module config folder: {err}"
            ))
        })?;

        let video = ObsVideoInfoBuilder::new()
            .base_width(config.width)
            .base_height(config.height)
            .output_width(config.width)
            .output_height(config.height)
            .fps_num(config.fps)
            .fps_den(1)
            .build();

        let module_config = config.module_config_dir.to_string_lossy().to_string();
        let startup = StartupInfo::new()
            .set_video_info(video)
            .set_logger(Box::new(TracingObsLogger))
            .set_module_config_path(ObsPath::new(&module_config));

        let context = startup.start().map_err(engine)?;
        tracing::info!(
            width = config.width,
            height = config.height,
            fps = config.fps,
            "libobs is running"
        );
        Ok(Self {
            preview: None,
            display_scene: None,
            recording: None,
            stream: None,
            context,
        })
    }

    pub(crate) fn capabilities(&self) -> Result<CapabilitiesSnapshot, RuntimeError> {
        let capabilities = self.context.capabilities().map_err(engine)?;
        let encoders = capabilities
            .encoders()
            .iter()
            .map(|encoder| EncoderInfo {
                id: encoder.id().to_string(),
                kind: format!("{:?}", encoder.kind()),
                codec: format!("{:?}", encoder.codec()),
            })
            .collect();
        let source_ids = capabilities
            .source_types()
            .iter()
            .map(|source| source.id().to_string())
            .collect();
        let preferred_h264 = capabilities
            .select_video_encoder()
            .codec("h264")
            .prefer_hardware()
            .best_available()
            .map(|encoder| encoder.id().to_string());
        Ok(CapabilitiesSnapshot {
            encoders,
            source_ids,
            preferred_h264,
        })
    }

    pub(crate) fn game_windows(&self) -> Result<Vec<GameWindow>, RuntimeError> {
        let windows = GameCaptureSourceBuilder::get_windows(WindowSearchMode::ExcludeMinimized)
            .map_err(engine)?;
        Ok(windows
            .into_iter()
            .map(|window| GameWindow {
                title: window.title.unwrap_or_default(),
                product_name: window.product_name.unwrap_or_default(),
                executable: window.full_exe,
                pid: window.pid,
            })
            .collect())
    }

    pub(crate) fn start_display_recording(
        &mut self,
        path: &Path,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        self.ensure_display_scene()?;
        self.start_recording(path, encoder, "display-record")
    }

    pub(crate) fn start_browser_recording(
        &mut self,
        url: &str,
        path: &Path,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let source_type = self
            .context
            .source_type("browser_source")
            .map_err(engine)?
            .ok_or_else(|| {
                RuntimeError::message(
                    "Browser sources are not available. Run scripts/fetch-obs with --with-browser.",
                )
            })?;
        let mut settings = source_type.default_settings_mut().map_err(engine)?;
        settings
            .set_string("url", url)
            .map_err(engine)?
            .set_int("width", 1280)
            .map_err(engine)?
            .set_int("height", 720)
            .map_err(engine)?;
        let mut scene = self.context.scene("Browser", Some(0)).map_err(engine)?;
        let source = self
            .context
            .create_source(&source_type, "Alert Box", Some(settings))
            .map_err(engine)?;
        let item = scene.add(source).map_err(engine)?;
        item.fit_source_to_screen().map_err(engine)?;
        self.start_recording(path, encoder, "browser-record")
    }

    pub(crate) fn start_game_recording(
        &mut self,
        query: &str,
        path: &Path,
        encoder: VideoEncoderChoice,
    ) -> Result<RecordingInfo, RuntimeError> {
        let windows = GameCaptureSourceBuilder::get_windows(WindowSearchMode::ExcludeMinimized)
            .map_err(engine)?;
        let matched = windows.iter().find(|window| {
            let query = query.to_ascii_lowercase();
            let title = window.title.as_deref().unwrap_or("");
            let product = window.product_name.as_deref().unwrap_or("");
            title.to_ascii_lowercase().contains(&query)
                || product.to_ascii_lowercase().contains(&query)
                || window.full_exe.to_ascii_lowercase().contains(&query)
        });
        let Some(matched) = matched else {
            let visible: Vec<String> = windows
                .iter()
                .map(|window| {
                    window
                        .title
                        .clone()
                        .filter(|title| !title.is_empty())
                        .or_else(|| window.product_name.clone())
                        .unwrap_or_else(|| window.full_exe.clone())
                })
                .filter(|label| !label.is_empty())
                .collect();
            let detail = if visible.is_empty() {
                "No game windows are visible. Launch the game in fullscreen or borderless, then try its window title.".to_string()
            } else {
                format!(
                    "No game window matched \"{query}\". Visible game windows: {}.",
                    visible.join(", ")
                )
            };
            return Err(RuntimeError::message(detail));
        };
        tracing::info!(
            title = matched.title.as_deref().unwrap_or(""),
            pid = matched.pid,
            "capturing game window"
        );
        let mut scene = self.context.scene("Game", Some(0)).map_err(engine)?;
        let item = self
            .context
            .source_builder::<GameCaptureSourceBuilder, _>("Game Capture")
            .map_err(engine)?
            .set_capture_mode(ObsGameCaptureMode::CaptureSpecificWindow)
            .set_window(matched)
            .add_to_scene(&mut scene)
            .map_err(engine)?;
        item.fit_source_to_screen().map_err(engine)?;
        self.start_recording(path, encoder, "game-record")
    }

    pub(crate) fn stop_recording(&mut self) -> Result<(), RuntimeError> {
        let Some(recording) = self.recording.take() else {
            return Err(RuntimeError::message("There is no recording to stop."));
        };
        recording.stop().map_err(engine)?;
        Ok(())
    }

    pub(crate) fn start_stream(
        &mut self,
        settings: StreamSettings<'_>,
    ) -> Result<(), RuntimeError> {
        if self.stream.is_some() {
            self.stop_stream()?;
        }
        self.ensure_display_scene()?;
        let output = self
            .context
            .simple_rtmp_stream("rustlabs-stream", settings.server, settings.key)
            .video_bitrate(settings.video_bitrate_kbps)
            .audio_bitrate(160)
            .prefer_hardware_video(settings.prefer_hardware)
            .build()
            .map_err(engine)?;
        output.start().map_err(engine)?;
        self.stream = Some(output);
        tracing::info!(server = settings.server, "stream started");
        Ok(())
    }

    pub(crate) fn stop_stream(&mut self) -> Result<(), RuntimeError> {
        let Some(output) = self.stream.take() else {
            return Err(RuntimeError::message("There is no stream to stop."));
        };
        output.stop().map_err(engine)?;
        tracing::info!("stream stopped");
        Ok(())
    }

    /// Binds the display-capture scene to a native window and keeps that preview sized in physical pixels.
    ///
    /// `hwnd` is the popup that OBS draws into. It must stay alive until the session drops.
    pub(crate) fn update_preview(
        &mut self,
        hwnd: isize,
        width: u32,
        height: u32,
        visible: bool,
    ) -> Result<(), RuntimeError> {
        if self.preview.is_none() {
            if hwnd == 0 {
                return Err(RuntimeError::message("The preview window is not ready."));
            }
            let scene = self.ensure_display_scene()?;
            // The popup is created on the UI thread and destroyed only after this session drops.
            let handle = unsafe { ObsWindowHandle::new_from_handle(hwnd as *mut std::ffi::c_void) };
            let data = ObsDisplayCreationData::new(handle, 0, 0, width.max(1), height.max(1))
                .set_create_child(false);
            let display = self.context.display(data).map_err(engine)?;
            display
                .set_target(PreviewTarget::Scene(scene))
                .map_err(engine)?;
            self.preview = Some(display);
            tracing::info!(width, height, "preview display created");
        }

        let display = self.preview.as_mut().expect("preview was just inserted");
        if visible && width > 0 && height > 0 {
            display.set_size(width, height).map_err(engine)?;
            display.show().map_err(engine)?;
        } else {
            display.hide().map_err(engine)?;
        }
        Ok(())
    }

    fn ensure_display_scene(&mut self) -> Result<ObsSceneRef, RuntimeError> {
        if let Some(scene) = &self.display_scene {
            return Ok(scene.clone());
        }
        let monitors = MonitorCaptureSourceBuilder::get_monitors().map_err(engine)?;
        let Some(monitor) = monitors.first() else {
            return Err(RuntimeError::message("No display was found to capture."));
        };
        let mut scene = self.context.scene("Display", Some(0)).map_err(engine)?;
        let item = self
            .context
            .source_builder::<MonitorCaptureSourceBuilder, _>("Display Capture")
            .map_err(engine)?
            .set_monitor(monitor)
            .set_capture_method(ObsDisplayCaptureMethod::MethodDXGI)
            .add_to_scene(&mut scene)
            .map_err(engine)?;
        item.fit_source_to_screen().map_err(engine)?;
        self.display_scene = Some(scene.clone());
        Ok(scene)
    }

    fn start_recording(
        &mut self,
        path: &Path,
        encoder: VideoEncoderChoice,
        name: &str,
    ) -> Result<RecordingInfo, RuntimeError> {
        if self.recording.is_some() {
            self.stop_recording()?;
        }
        let absolute = absolute_path(path)?;
        if let Some(parent) = absolute.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                RuntimeError::message(format!("Couldn't create the recording folder: {err}"))
            })?;
        }
        let path_string = absolute.to_string_lossy().to_string();
        let mut builder = self
            .context
            .simple_output_builder(name, ObsPath::new(&path_string))
            .video_bitrate(6_000)
            .audio_bitrate(160)
            .format(OutputFormat::Mpeg4);
        builder = match encoder {
            VideoEncoderChoice::X264 => builder.x264_encoder(X264Preset::VeryFast),
            VideoEncoderChoice::Nvenc => {
                builder.hardware_encoder(HardwareCodec::H264, HardwarePreset::Balanced)
            }
            VideoEncoderChoice::Auto => builder.auto_video_encoder(HardwareCodec::H264),
        };
        let mut recording = builder.build_managed().map_err(engine)?;
        let video_encoder_id = recording.report().video_encoder_plugin_id.clone();
        recording.start().map_err(engine)?;
        tracing::info!(
            path = %absolute.display(),
            encoder = %video_encoder_id,
            "recording started"
        );
        self.recording = Some(recording);
        Ok(RecordingInfo {
            path: absolute,
            video_encoder_id,
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(recording) = self.recording.take() {
            if let Err(err) = recording.stop() {
                tracing::warn!(%err, "recording stop during shutdown failed");
            }
        }
        if let Some(output) = self.stream.take() {
            if let Err(err) = output.stop() {
                tracing::warn!(%err, "stream stop during shutdown failed");
            }
        }
    }
}

fn absolute_path(path: &Path) -> Result<PathBuf, RuntimeError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(|err| {
                RuntimeError::message(format!("Couldn't resolve the output path: {err}"))
            })
    }
}
