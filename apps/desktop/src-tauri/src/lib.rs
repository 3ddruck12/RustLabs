#[cfg(windows)]
mod preview;
#[cfg(target_os = "linux")]
#[path = "preview_linux.rs"]
mod preview;

mod overlay;
mod timer;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use obs_runtime::{
    ObsRuntime, OutputConfig, RuntimeConfig, SourceTransform, StreamSettings, VideoSettings,
};
use preview::{CssRect, Placement, PreviewPopup};
use rustlabs_design::{Theme, ThemeStore, ThemeSummary};
use specta_typescript::Typescript;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_specta::{collect_commands, Builder as SpectaBuilder};
use timer::TimerHub;

struct AppState {
    runtime: ObsRuntime,
    owner: isize,
    preview: Mutex<PreviewPopup>,
    theme: Mutex<ThemeState>,
    timer: Arc<Mutex<TimerHub>>,
    overlay_url: String,
    stream: Mutex<StreamConfig>,
}

#[derive(Clone)]
struct StreamConfig {
    server: String,
    key: String,
    bitrate: u32,
    encoder: String,
    preset: String,
    video_codec: String,
    audio_codec: String,
    audio_bitrate_kbps: u32,
    keyframe_interval_secs: u32,
}

struct ThemeState {
    store: ThemeStore,
    active: String,
    theme: Theme,
}

impl ThemeState {
    fn load() -> Self {
        let root = obs_runtime::data_dir().join("themes");
        let store = ThemeStore::new(root);
        let default = Theme::default();
        if store.load(&default.name).is_err() {
            let _ = store.save(&default);
        }
        let active = std::fs::read_to_string(active_theme_path())
            .ok()
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| default.name.clone());
        let theme = store
            .resolve(&active)
            .or_else(|_| store.resolve(&default.name))
            .unwrap_or(default);
        Self {
            store,
            active,
            theme,
        }
    }

    fn variables(&self) -> Vec<(String, String)> {
        self.theme.css_variables_for(&["timer", "alert", "dock"])
    }

    fn refresh(&mut self) {
        let active = std::fs::read_to_string(active_theme_path())
            .ok()
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.active.clone());
        if let Ok(theme) = self.store.resolve(&active) {
            self.theme = theme;
            self.active = active;
        }
    }

    fn apply(&mut self, name: &str) -> Result<Vec<(String, String)>, String> {
        let theme = self.store.resolve(name).map_err(|err| err.to_string())?;
        self.theme = theme;
        self.active = name.to_string();
        let _ = std::fs::write(active_theme_path(), name);
        Ok(self.variables())
    }

    fn current(&self) -> String {
        self.active.clone()
    }
}

fn active_theme_path() -> std::path::PathBuf {
    obs_runtime::data_dir().join("active-theme.txt")
}

#[tauri::command]
fn theme_variables(state: State<AppState>) -> Vec<(String, String)> {
    let mut theme = state
        .theme
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    theme.refresh();
    theme.variables()
}

#[tauri::command]
fn themes_list(state: State<AppState>) -> Result<Vec<ThemeSummary>, String> {
    state
        .theme
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .store
        .list()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn theme_active(state: State<AppState>) -> String {
    let mut theme = state
        .theme
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    theme.refresh();
    theme.current()
}

#[tauri::command]
fn theme_apply(state: State<AppState>, name: String) -> Result<Vec<(String, String)>, String> {
    state
        .theme
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .apply(&name)
}

#[tauri::command]
fn timer_snapshot(state: State<AppState>) -> timer::TimerSnapshot {
    state
        .timer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .snapshot()
}

#[tauri::command]
fn timer_start(state: State<AppState>, seconds: u64) -> timer::TimerSnapshot {
    state
        .timer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .start(seconds)
}

#[tauri::command]
fn timer_stop(state: State<AppState>) -> timer::TimerSnapshot {
    state
        .timer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .stop()
}

#[tauri::command]
fn overlay_timer_url(state: State<AppState>) -> String {
    state.overlay_url.clone()
}

#[tauri::command]
fn set_preview_bounds(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let app_for_ui = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(place_bounds(&app_for_ui, x, y, width, height));
    })
    .map_err(|err| err.to_string())?;
    let placement = rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "The preview window didn't respond.".to_string())??;
    push_preview(&app, placement)
}

#[tauri::command]
fn studio_snapshot(state: State<AppState>) -> Result<obs_runtime::StudioSnapshot, String> {
    state
        .runtime
        .studio_snapshot()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_source_visible(state: State<AppState>, name: String, visible: bool) -> Result<(), String> {
    state
        .runtime
        .set_source_visible(&name, visible)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn start_recording(state: State<AppState>, config: Option<OutputConfig>) -> Result<String, String> {
    let result = match config {
        Some(config) => state.runtime.start_studio_recording_with(&config),
        None => state.runtime.start_studio_recording(),
    };
    result
        .map(|info| info.path.display().to_string())
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn stop_recording(state: State<AppState>) -> Result<(), String> {
    state
        .runtime
        .stop_recording()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn start_replay_buffer(
    state: State<AppState>,
    config: OutputConfig,
    seconds: u32,
) -> Result<(), String> {
    state
        .runtime
        .start_replay_buffer(&config, seconds)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn stop_replay_buffer(state: State<AppState>) -> Result<(), String> {
    state
        .runtime
        .stop_replay_buffer()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn save_replay(state: State<AppState>) -> Result<String, String> {
    state.runtime.save_replay().map_err(|err| err.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn start_stream(
    state: State<AppState>,
    server: String,
    key: String,
    bitrate: u32,
    encoder: Option<String>,
    preset: Option<String>,
    video_codec: Option<String>,
    audio_codec: Option<String>,
    audio_bitrate_kbps: Option<u32>,
    keyframe_interval_secs: Option<u32>,
) -> Result<(), String> {
    let encoder = encoder.unwrap_or_else(|| "auto".to_string());
    let preset = preset.unwrap_or_else(|| "balanced".to_string());
    let video_codec = video_codec.unwrap_or_else(|| "h264".to_string());
    let audio_codec = audio_codec.unwrap_or_else(|| "aac".to_string());
    let audio_bitrate_kbps = audio_bitrate_kbps.unwrap_or(160).clamp(64, 320);
    let keyframe_interval_secs = keyframe_interval_secs.unwrap_or(2).clamp(1, 10);
    let bitrate = bitrate.clamp(500, 51_200);
    if let Ok(entry) = stream_key_entry() {
        let _ = entry.set_password(&key);
    }
    if let Ok(mut config) = state.stream.lock() {
        config.server = server.clone();
        config.key = key.clone();
        config.bitrate = bitrate;
        config.encoder = encoder.clone();
        config.preset = preset.clone();
        config.video_codec = video_codec.clone();
        config.audio_codec = audio_codec.clone();
        config.audio_bitrate_kbps = audio_bitrate_kbps;
        config.keyframe_interval_secs = keyframe_interval_secs;
    }
    let prefer_hardware = !encoder.eq_ignore_ascii_case("x264");
    state
        .runtime
        .start_display_stream(StreamSettings {
            server: &server,
            key: &key,
            video_bitrate_kbps: bitrate,
            audio_bitrate_kbps,
            prefer_hardware,
            encoder: match encoder.to_ascii_lowercase().as_str() {
                "x264" => obs_runtime::VideoEncoderChoice::X264,
                "nvenc" => obs_runtime::VideoEncoderChoice::Nvenc,
                _ => obs_runtime::VideoEncoderChoice::Auto,
            },
            preset: &preset,
            keyframe_interval_secs,
            video_codec: &video_codec,
            audio_codec: &audio_codec,
        })
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn source_inspector(
    state: State<AppState>,
    name: String,
) -> Result<obs_runtime::SourceInspector, String> {
    state
        .runtime
        .source_inspector(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_source_field(
    state: State<AppState>,
    name: String,
    field: String,
    value: String,
) -> Result<(), String> {
    state
        .runtime
        .set_source_field(&name, &field, &value)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn focus_source(state: State<AppState>, name: String) -> Result<u64, String> {
    state
        .runtime
        .focus_source(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn preview_selection(state: State<AppState>) -> (u64, String, bool) {
    state.runtime.selection()
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn set_source_transform(
    state: State<AppState>,
    name: String,
    x: f32,
    y: f32,
    scale_x: f32,
    scale_y: f32,
    rotation: f32,
    crop_left: i32,
    crop_top: i32,
    crop_right: i32,
    crop_bottom: i32,
    locked: bool,
) -> Result<(), String> {
    state
        .runtime
        .set_source_transform(
            &name,
            SourceTransform {
                x,
                y,
                scale_x,
                scale_y,
                rotation,
                crop_left,
                crop_top,
                crop_right,
                crop_bottom,
                locked,
            },
        )
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn add_source_filter(
    state: State<AppState>,
    name: String,
    filter_id: String,
) -> Result<String, String> {
    state
        .runtime
        .add_source_filter(&name, &filter_id)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn remove_source_filter(
    state: State<AppState>,
    name: String,
    filter_name: String,
) -> Result<(), String> {
    state
        .runtime
        .remove_source_filter(&name, &filter_name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_filter_field(
    state: State<AppState>,
    name: String,
    filter_name: String,
    field: String,
    value: String,
) -> Result<(), String> {
    state
        .runtime
        .set_filter_field(&name, &filter_name, &field, &value)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn audio_levels(state: State<AppState>) -> Result<Vec<obs_runtime::AudioLevel>, String> {
    state.runtime.audio_levels().map_err(|err| err.to_string())
}

#[tauri::command]
fn undo(state: State<AppState>) -> Result<(), String> {
    state.runtime.undo().map_err(|err| err.to_string())
}

#[tauri::command]
fn redo(state: State<AppState>) -> Result<(), String> {
    state.runtime.redo().map_err(|err| err.to_string())
}

#[tauri::command]
fn stop_stream(state: State<AppState>) -> Result<(), String> {
    state.runtime.stop_stream().map_err(|err| err.to_string())
}

#[tauri::command]
fn create_scene(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .create_scene(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn switch_scene(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .switch_scene(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn switch_scene_fade(state: State<AppState>, name: String, duration_ms: u32) -> Result<(), String> {
    state
        .runtime
        .switch_scene_fade(&name, duration_ms)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn switch_scene_stinger(
    state: State<AppState>,
    name: String,
    path: String,
    duration_ms: u32,
) -> Result<(), String> {
    state
        .runtime
        .switch_scene_stinger(&name, &path, duration_ms)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn rename_scene(state: State<AppState>, name: String, next: String) -> Result<(), String> {
    state
        .runtime
        .rename_scene(&name, &next)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn move_scene(state: State<AppState>, name: String, direction: String) -> Result<(), String> {
    state
        .runtime
        .move_scene(&name, &direction)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_studio_mode(state: State<AppState>, enabled: bool) -> Result<(), String> {
    state
        .runtime
        .set_studio_mode(enabled)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn cut_to_program(state: State<AppState>) -> Result<(), String> {
    state
        .runtime
        .cut_to_program()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_source_locked(state: State<AppState>, name: String, locked: bool) -> Result<(), String> {
    state
        .runtime
        .set_source_locked(&name, locked)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn test_overlay(state: State<AppState>) -> Result<(), String> {
    state.runtime.test_overlay().map_err(|err| err.to_string())
}

#[tauri::command]
fn delete_scene(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .delete_scene(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn duplicate_scene(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .duplicate_scene(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn group_sources(
    state: State<AppState>,
    name: String,
    members: Vec<String>,
) -> Result<String, String> {
    state
        .runtime
        .group_sources(&name, &members)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn ungroup_source(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .ungroup_source(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn add_source(
    state: State<'_, AppState>,
    kind: String,
    name: String,
    detail: String,
) -> Result<(), String> {
    // The future is polled off the UI thread. Game and window capture look up
    // windows with SendMessage, which deadlocks if the UI thread is waiting.
    state
        .runtime
        .add_source(&kind, &name, &detail)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn remove_source(state: State<AppState>, name: String) -> Result<(), String> {
    state
        .runtime
        .remove_source(&name)
        .map_err(|err| err.to_string())
}

#[tauri::command]
async fn list_windows() -> Result<Vec<String>, String> {
    lookup_windows(false).await
}

#[tauri::command]
async fn list_games() -> Result<Vec<String>, String> {
    lookup_windows(true).await
}

async fn lookup_windows(game: bool) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || obs_runtime::capture_titles(game))
        .await
        .map_err(|_| "Couldn't look up windows.".to_string())?
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn move_source(state: State<AppState>, name: String, direction: String) -> Result<(), String> {
    state
        .runtime
        .move_source(&name, &direction)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn place_source(state: State<AppState>, name: String, placement: String) -> Result<(), String> {
    state
        .runtime
        .place_source(&name, &placement)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn apply_template(state: State<AppState>, template: String) -> Result<(), String> {
    state
        .runtime
        .apply_template(&template)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn import_obs_collection(state: State<AppState>, path: String) -> Result<String, String> {
    state
        .runtime
        .import_obs_collection(&expand_home(&path))
        .map_err(|err| err.to_string())
}

fn expand_home(path: &str) -> std::path::PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return std::path::PathBuf::from(home).join(rest);
        }
    }
    std::path::PathBuf::from(path)
}

#[tauri::command]
fn virtual_camera_devices() -> Vec<obs_runtime::virtual_camera::VirtualCameraDevice> {
    obs_runtime::virtual_camera::list_devices()
}

#[tauri::command]
fn start_virtual_camera(state: State<AppState>, device: String) -> Result<(), String> {
    state
        .runtime
        .start_virtual_camera(&device)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn stop_virtual_camera(state: State<AppState>) -> Result<(), String> {
    state
        .runtime
        .stop_virtual_camera()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn virtual_camera_active(state: State<AppState>) -> Result<bool, String> {
    state
        .runtime
        .virtual_camera_active()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_audio_muted(state: State<AppState>, name: String, muted: bool) -> Result<(), String> {
    state
        .runtime
        .set_audio_muted(&name, muted)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_audio_volume(state: State<AppState>, name: String, volume: f32) -> Result<(), String> {
    state
        .runtime
        .set_audio_volume(&name, volume)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_audio_monitor(state: State<AppState>, name: String, mode: String) -> Result<(), String> {
    state
        .runtime
        .set_audio_monitor(&name, &mode)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn set_audio_sync(state: State<AppState>, name: String, sync_ms: i32) -> Result<(), String> {
    state
        .runtime
        .set_audio_sync(&name, sync_ms)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn studio_health(state: State<AppState>) -> Result<obs_runtime::StudioHealth, String> {
    state.runtime.studio_health().map_err(|err| err.to_string())
}

#[tauri::command]
fn stream_summary(state: State<AppState>) -> Result<Option<obs_runtime::StreamSummary>, String> {
    state
        .runtime
        .stream_summary()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn studio_stats(state: State<AppState>) -> Result<obs_runtime::StatsSnapshot, String> {
    state.runtime.stats().map_err(|err| err.to_string())
}

#[tauri::command]
fn auto_configure(state: State<AppState>) -> Result<obs_runtime::AutoConfig, String> {
    state
        .runtime
        .auto_configure()
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn get_video_settings() -> VideoSettings {
    obs_runtime::video_settings()
}

#[tauri::command]
fn set_video_settings(settings: VideoSettings) -> Result<VideoSettings, String> {
    let settings = settings.normalized();
    obs_runtime::save_video_settings(settings).map_err(|err| err.to_string())?;
    Ok(settings)
}

fn stream_key_entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new("RustLabs", "stream-key").map_err(|err| err.to_string())
}

#[tauri::command]
fn save_stream_key(key: String) -> Result<(), String> {
    stream_key_entry()?
        .set_password(&key)
        .map_err(|err| err.to_string())
}

#[tauri::command]
fn load_stream_key() -> Option<String> {
    stream_key_entry()
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .filter(|key| !key.is_empty())
}

#[derive(serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct BandwidthResult {
    mbps: f64,
    bytes: u64,
    seconds: f64,
}

#[tauri::command]
fn bandwidth_test(url: Option<String>, megabytes: Option<u32>) -> Result<BandwidthResult, String> {
    let url = url
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| "https://speed.cloudflare.com/__up".to_string());
    let bytes = megabytes.unwrap_or(2).clamp(1, 10) as usize * 1024 * 1024;
    let payload = vec![0u8; bytes];
    let started = std::time::Instant::now();
    let response = ureq::post(&url)
        .header("Content-Type", "application/octet-stream")
        .send(&payload)
        .map_err(|err| format!("Upload test failed: {err}"))?;
    if !response.status().is_success() {
        return Err(format!("Upload test returned HTTP {}.", response.status()));
    }
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    Ok(BandwidthResult {
        mbps: bytes as f64 * 8.0 / seconds / 1_000_000.0,
        bytes: bytes as u64,
        seconds,
    })
}

#[tauri::command]
fn set_overlay_url(state: State<AppState>, url: String) -> Result<(), String> {
    state
        .runtime
        .set_overlay_url(&url)
        .map_err(|err| err.to_string())
}

#[cfg(target_os = "linux")]
fn point_obs_at_bundled_runtime(app: &tauri::App) {
    let mut candidates = Vec::new();
    if let Some(appdir) = std::env::var_os("APPDIR") {
        candidates.push(std::path::PathBuf::from(&appdir).join("usr/lib/rustlabs-obs"));
        candidates.push(std::path::PathBuf::from(appdir).join("usr/share/rustlabs-obs"));
    }
    candidates.push(std::path::PathBuf::from("/usr/lib/rustlabs-obs"));
    candidates.push(std::path::PathBuf::from("/usr/share/rustlabs-obs"));
    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("obs-dist/32.1.0"));
        candidates.push(resource_dir);
    }
    for candidate in candidates {
        if candidate.join("share/libobs").is_dir() || candidate.join("share/obs/libobs").is_dir() {
            std::env::set_var("RUSTLABS_OBS_ROOT", &candidate);
            tracing::info!(path = %candidate.display(), "using the bundled OBS runtime");
            return;
        }
    }
}

/// Linux defaults to X11, including XWayland on a Wayland desktop. That keeps the native
/// preview and XComposite window capture usable. Set `RUSTLABS_LINUX_BACKEND=wayland` to
/// opt into PipeWire capture; the preview is then unavailable.
pub fn configure_linux_backend() {
    #[cfg(target_os = "linux")]
    {
        let requested = std::env::var("RUSTLABS_LINUX_BACKEND").unwrap_or_else(|_| "x11".into());
        if requested != "wayland" && std::env::var_os("DISPLAY").is_some() {
            std::env::set_var("GDK_BACKEND", "x11");
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::set_var("XDG_SESSION_TYPE", "x11");
        }
    }
}

#[cfg(target_os = "linux")]
fn install_appimage_desktop_entry(_app: &tauri::App) {
    use std::path::PathBuf;

    // Running an AppImage directly does not register its .desktop file. Cinnamon
    // and similar panels group windows through that file, so without it the
    // RustLabs window gets a generic icon even though _NET_WM_ICON is set.
    let Some(appimage) = std::env::var_os("APPIMAGE") else {
        return;
    };
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let apps = data_home.join("applications");
    let icons = data_home.join("icons/hicolor/256x256/apps");
    if std::fs::create_dir_all(&apps).is_err() || std::fs::create_dir_all(&icons).is_err() {
        return;
    }

    let icon = icons.join("rustlabs-desktop.png");
    if std::fs::write(&icon, include_bytes!("../icons/icon.png")).is_err() {
        return;
    }

    let exec = appimage
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let entry = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=RustLabs\n\
         Comment=Linux streaming studio\n\
         Exec=\"{exec}\" %U\n\
         Icon={}\n\
         Terminal=false\n\
         StartupWMClass=rustlabs-desktop\n\
         Categories=AudioVideo;Video;\n",
        icon.display()
    );
    let path = apps.join("rustlabs-desktop.desktop");
    if std::fs::write(&path, entry).is_ok() {
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps)
            .status();
    }
}

#[derive(Clone, Copy)]
enum ShortcutAction {
    Scene(usize),
    MuteMicrophone,
    ToggleRecording,
    ToggleStream,
    SaveReplay,
}

fn shortcut_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new().build()
}

fn install_shortcuts(app: &AppHandle) {
    let defaults = [
        ("CommandOrControl+Alt+1", ShortcutAction::Scene(0)),
        ("CommandOrControl+Alt+2", ShortcutAction::Scene(1)),
        ("CommandOrControl+Alt+3", ShortcutAction::Scene(2)),
        ("CommandOrControl+Alt+4", ShortcutAction::Scene(3)),
        ("CommandOrControl+Alt+5", ShortcutAction::Scene(4)),
        ("CommandOrControl+Alt+6", ShortcutAction::Scene(5)),
        ("CommandOrControl+Alt+7", ShortcutAction::Scene(6)),
        ("CommandOrControl+Alt+8", ShortcutAction::Scene(7)),
        ("CommandOrControl+Alt+9", ShortcutAction::Scene(8)),
        ("CommandOrControl+Alt+M", ShortcutAction::MuteMicrophone),
        ("CommandOrControl+Alt+R", ShortcutAction::ToggleRecording),
        ("CommandOrControl+Alt+S", ShortcutAction::ToggleStream),
        ("CommandOrControl+Alt+C", ShortcutAction::SaveReplay),
    ];
    for (text, action) in defaults {
        let shortcut = match text.parse::<Shortcut>() {
            Ok(shortcut) => shortcut,
            Err(err) => {
                tracing::warn!(%err, shortcut = text, "invalid default shortcut");
                continue;
            }
        };
        let result = app
            .global_shortcut()
            .on_shortcut(shortcut, move |app, _shortcut, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                if let Err(err) = apply_shortcut(app, action) {
                    tracing::warn!(%err, "global shortcut failed");
                }
            });
        if let Err(err) = result {
            tracing::warn!(%err, shortcut = text, "could not register global shortcut");
        }
    }
}

fn apply_shortcut(app: &AppHandle, action: ShortcutAction) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "RustLabs is not ready.".to_string())?;
    match action {
        ShortcutAction::Scene(index) => {
            let snapshot = state
                .runtime
                .studio_snapshot()
                .map_err(|err| err.to_string())?;
            let name = snapshot
                .scenes
                .get(index)
                .ok_or_else(|| format!("There is no scene at position {}.", index + 1))?;
            state
                .runtime
                .switch_scene(name)
                .map_err(|err| err.to_string())
        }
        ShortcutAction::MuteMicrophone => {
            let snapshot = state
                .runtime
                .studio_snapshot()
                .map_err(|err| err.to_string())?;
            let microphone = snapshot
                .audio
                .iter()
                .find(|channel| channel.name == "Microphone")
                .ok_or_else(|| "The microphone is not available.".to_string())?;
            state
                .runtime
                .set_audio_muted("Microphone", !microphone.muted)
                .map_err(|err| err.to_string())
        }
        ShortcutAction::ToggleRecording => state
            .runtime
            .toggle_recording()
            .map(|_| ())
            .map_err(|err| err.to_string()),
        ShortcutAction::SaveReplay => state
            .runtime
            .save_replay()
            .map(|_| ())
            .map_err(|err| err.to_string()),
        ShortcutAction::ToggleStream => {
            let streaming = state
                .runtime
                .studio_snapshot()
                .map_err(|err| err.to_string())?
                .streaming;
            if streaming {
                state.runtime.stop_stream().map_err(|err| err.to_string())
            } else {
                let config = state
                    .stream
                    .lock()
                    .map_err(|_| "The stream settings are unavailable.".to_string())?
                    .clone();
                state
                    .runtime
                    .start_display_stream(StreamSettings {
                        server: &config.server,
                        key: &config.key,
                        video_bitrate_kbps: config.bitrate,
                        audio_bitrate_kbps: config.audio_bitrate_kbps,
                        prefer_hardware: !config.encoder.eq_ignore_ascii_case("x264"),
                        encoder: match config.encoder.to_ascii_lowercase().as_str() {
                            "x264" => obs_runtime::VideoEncoderChoice::X264,
                            "nvenc" => obs_runtime::VideoEncoderChoice::Nvenc,
                            _ => obs_runtime::VideoEncoderChoice::Auto,
                        },
                        preset: &config.preset,
                        keyframe_interval_secs: config.keyframe_interval_secs,
                        video_codec: &config.video_codec,
                        audio_codec: &config.audio_codec,
                    })
                    .map_err(|err| err.to_string())
            }
        }
    }
}

fn crash_path() -> std::path::PathBuf {
    obs_runtime::data_dir()
        .join("crashes")
        .join("last-crash.txt")
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let elapsed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let report = format!(
            "RustLabs crash report\n\
             Version: {}\n\
             Time (unix): {elapsed}\n\
             OS: {} ({})\n\n\
             {info}\n\n\
             Backtrace:\n{}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::backtrace::Backtrace::force_capture()
        );
        let path = crash_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, report);
        previous(info);
    }));
}

#[tauri::command]
fn crash_report() -> Option<String> {
    std::fs::read_to_string(crash_path()).ok()
}

#[tauri::command]
fn dismiss_crash_report() {
    let _ = std::fs::remove_file(crash_path());
}

#[tauri::command]
fn restart_app() -> Result<(), String> {
    let executable = std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
        .ok_or_else(|| "Could not locate the RustLabs executable.".to_string())?;
    std::process::Command::new(executable)
        .args(std::env::args_os().skip(1))
        .spawn()
        .map_err(|err| format!("Could not restart RustLabs: {err}"))?;
    std::process::exit(0);
}

fn specta_builder() -> SpectaBuilder<tauri::Wry> {
    SpectaBuilder::<tauri::Wry>::new()
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            theme_variables,
            themes_list,
            theme_active,
            theme_apply,
            crash_report,
            dismiss_crash_report,
            restart_app,
            timer_snapshot,
            timer_start,
            timer_stop,
            overlay_timer_url,
            set_preview_bounds,
            set_overlay_url,
            studio_snapshot,
            set_source_visible,
            start_recording,
            stop_recording,
            start_replay_buffer,
            stop_replay_buffer,
            save_replay,
            start_stream,
            stop_stream,
            create_scene,
            switch_scene,
            switch_scene_fade,
            switch_scene_stinger,
            rename_scene,
            move_scene,
            set_studio_mode,
            cut_to_program,
            set_source_locked,
            test_overlay,
            delete_scene,
            duplicate_scene,
            group_sources,
            ungroup_source,
            add_source,
            remove_source,
            list_windows,
            list_games,
            set_audio_muted,
            set_audio_volume,
            set_audio_monitor,
            set_audio_sync,
            studio_health,
            stream_summary,
            studio_stats,
            auto_configure,
            get_video_settings,
            set_video_settings,
            save_stream_key,
            load_stream_key,
            bandwidth_test,
            move_source,
            place_source,
            apply_template,
            import_obs_collection,
            virtual_camera_devices,
            start_virtual_camera,
            stop_virtual_camera,
            virtual_camera_active,
            source_inspector,
            set_source_field,
            set_source_transform,
            focus_source,
            preview_selection,
            add_source_filter,
            remove_source_filter,
            set_filter_field,
            audio_levels,
            undo,
            redo
        ])
}

/// Write the TypeScript command bindings next to the Angular app.
pub fn export_bindings() -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("src")
        .join("app")
        .join("bindings.ts");
    specta_builder()
        .export(Typescript::default(), path)
        .map_err(|err| err.to_string())
}

pub fn run() {
    configure_linux_backend();
    install_panic_hook();
    init_logging();

    tauri::Builder::default()
        .plugin(shortcut_plugin())
        .invoke_handler(tauri::generate_handler![
            theme_variables,
            themes_list,
            theme_active,
            theme_apply,
            crash_report,
            dismiss_crash_report,
            restart_app,
            timer_snapshot,
            timer_start,
            timer_stop,
            overlay_timer_url,
            set_preview_bounds,
            set_overlay_url,
            studio_snapshot,
            set_source_visible,
            start_recording,
            stop_recording,
            start_replay_buffer,
            stop_replay_buffer,
            save_replay,
            start_stream,
            stop_stream,
            create_scene,
            switch_scene,
            switch_scene_fade,
            switch_scene_stinger,
            rename_scene,
            move_scene,
            set_studio_mode,
            cut_to_program,
            set_source_locked,
            test_overlay,
            delete_scene,
            duplicate_scene,
            group_sources,
            ungroup_source,
            add_source,
            remove_source,
            list_windows,
            list_games,
            set_audio_muted,
            set_audio_volume,
            set_audio_monitor,
            set_audio_sync,
            studio_health,
            stream_summary,
            studio_stats,
            auto_configure,
            get_video_settings,
            set_video_settings,
            save_stream_key,
            load_stream_key,
            bandwidth_test,
            move_source,
            place_source,
            apply_template,
            import_obs_collection,
            virtual_camera_devices,
            start_virtual_camera,
            stop_virtual_camera,
            virtual_camera_active,
            source_inspector,
            set_source_field,
            set_source_transform,
            focus_source,
            preview_selection,
            add_source_filter,
            remove_source_filter,
            set_filter_field,
            audio_levels,
            undo,
            redo
        ])
        .setup(|app| {
            #[cfg(target_os = "linux")]
            point_obs_at_bundled_runtime(app);

            let runtime = ObsRuntime::start(RuntimeConfig::default())?;
            let window = app
                .get_webview_window("main")
                .ok_or("The main window is missing.")?;
            #[cfg(windows)]
            let owner = {
                let owner = window.hwnd().map_err(|err| err.to_string())?;
                owner.0 as isize
            };
            // The Linux preview owns an X11 popup and positions it from the window origin.
            #[cfg(target_os = "linux")]
            let owner = 0isize;
            let popup = PreviewPopup::create(owner)?;
            #[cfg(target_os = "linux")]
            install_appimage_desktop_entry(app);
            popup.watch_frame(runtime.preview_frame());
            popup.on_pointer(runtime.pointer_bridge());
            let timer = Arc::new(Mutex::new(TimerHub::new()));
            let overlay_url = match overlay::start(
                timer
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone(),
            ) {
                Ok(server) => server.url,
                Err(err) => {
                    tracing::warn!(%err, "timer overlay server did not start");
                    String::new()
                }
            };
            app.manage(AppState {
                runtime,
                owner,
                preview: Mutex::new(popup),
                theme: Mutex::new(ThemeState::load()),
                timer,
                overlay_url,
                stream: Mutex::new(StreamConfig {
                    server: "rtmp://127.0.0.1:1935".to_string(),
                    key: "live".to_string(),
                    bitrate: 6000,
                    encoder: "auto".to_string(),
                    preset: "balanced".to_string(),
                    video_codec: "h264".to_string(),
                    audio_codec: "aac".to_string(),
                    audio_bitrate_kbps: 160,
                    keyframe_interval_secs: 2,
                }),
            });
            install_shortcuts(app.handle());

            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if matches!(
                    event,
                    WindowEvent::Moved(_)
                        | WindowEvent::Resized(_)
                        | WindowEvent::ScaleFactorChanged { .. }
                        | WindowEvent::Focused(_)
                ) {
                    reapply(&handle);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("RustLabs failed to start");
}

fn init_logging() {
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;

    let log_dir = obs_runtime::data_dir().join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let file = tracing_appender::rolling::daily(log_dir, "rustlabs.log");
    let (writer, guard) = tracing_appender::non_blocking(file);
    std::mem::forget(guard);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| "info,libobs=info".into());
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(writer),
        )
        .init();
}

fn place_bounds(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Placement, String> {
    let state = app.state::<AppState>();
    let window = app
        .get_webview_window("main")
        .ok_or("The main window is missing.")?;
    let scale = window.scale_factor().map_err(|err| err.to_string())?;
    let minimized = window.is_minimized().unwrap_or(false);
    let origin = window
        .inner_position()
        .map(|position| (position.x, position.y))
        .unwrap_or((0, 0));
    let mut preview = state
        .preview
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    preview.set_css(CssRect {
        x,
        y,
        width,
        height,
    });
    Ok(preview.place(state.owner, scale, origin.0, origin.1, minimized))
}

fn reapply(app: &AppHandle) {
    let Ok(placement) = place_current(app) else {
        return;
    };
    if let Err(err) = push_preview(app, placement) {
        tracing::warn!(%err, "preview follow failed");
    }
}

fn place_current(app: &AppHandle) -> Result<Placement, String> {
    let state = app.state::<AppState>();
    let window = app
        .get_webview_window("main")
        .ok_or("The main window is missing.")?;
    let scale = window.scale_factor().map_err(|err| err.to_string())?;
    let minimized = window.is_minimized().unwrap_or(false);
    let origin = window
        .inner_position()
        .map(|position| (position.x, position.y))
        .unwrap_or((0, 0));
    let mut preview = state
        .preview
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(preview.place(state.owner, scale, origin.0, origin.1, minimized))
}

fn push_preview(app: &AppHandle, placement: Placement) -> Result<(), String> {
    if !placement.changed {
        return Ok(());
    }
    let state: State<AppState> = app.state();
    state
        .runtime
        .update_preview(
            placement.hwnd,
            placement.width,
            placement.height,
            placement.visible,
        )
        .map_err(|err| err.to_string())
}
