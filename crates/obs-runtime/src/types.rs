use std::path::PathBuf;

/// Which video encoder a recording or stream should use.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoderChoice {
    /// Software H.264. This is the predictable choice for tests.
    X264,
    /// NVIDIA NVENC H.264, with no software fallback.
    Nvenc,
    /// Hardware when the installed OBS runtime has it, otherwise software.
    Auto,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderInfo {
    pub id: String,
    pub kind: String,
    pub codec: String,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilitiesSnapshot {
    pub encoders: Vec<EncoderInfo>,
    pub source_ids: Vec<String>,
    pub preferred_h264: Option<String>,
}

impl CapabilitiesSnapshot {
    pub fn has_source(&self, id: &str) -> bool {
        self.source_ids.iter().any(|source| source == id)
    }

    pub fn nvenc_h264_ids(&self) -> Vec<&str> {
        self.encoders
            .iter()
            .filter(|encoder| {
                encoder.id.to_ascii_lowercase().contains("nvenc")
                    && encoder.codec.to_ascii_lowercase().contains("h264")
            })
            .map(|encoder| encoder.id.as_str())
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingInfo {
    pub path: PathBuf,
    pub video_encoder_id: String,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSource {
    pub name: String,
    pub kind: String,
    pub visible: bool,
    pub locked: bool,
    /// Top-left of the drawn box, in canvas pixels.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioChannel {
    pub name: String,
    pub muted: bool,
    pub volume: f32,
    /// `off`, `monitor` (headphones only), or `both`.
    pub monitor: String,
    pub sync_ms: i32,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldOption {
    pub label: String,
    pub value: String,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceField {
    pub name: String,
    pub label: String,
    pub kind: String,
    pub value: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub suffix: Option<String>,
    pub options: Vec<FieldOption>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceTransform {
    pub x: f32,
    pub y: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub rotation: f32,
    pub crop_left: i32,
    pub crop_top: i32,
    pub crop_right: i32,
    pub crop_bottom: i32,
    pub locked: bool,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedFilter {
    pub name: String,
    pub id: String,
    pub fields: Vec<SourceField>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilterChoice {
    pub id: String,
    pub label: String,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInspector {
    pub name: String,
    pub kind: String,
    pub transform: Option<SourceTransform>,
    pub fields: Vec<SourceField>,
    pub filters: Vec<AppliedFilter>,
    pub available_filters: Vec<FilterChoice>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevel {
    pub name: String,
    pub level: f32,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioHealth {
    pub reconnecting: bool,
    pub dropped_frames: u64,
    pub output_frames: u64,
    /// Seconds since the stream output went live. Zero while offline.
    pub uptime_seconds: u64,
    pub message: Option<String>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamSummary {
    pub duration_seconds: u64,
    pub dropped_frames: u64,
    pub output_frames: u64,
    pub recording_path: Option<String>,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoSettings {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
        }
    }
}

impl VideoSettings {
    pub fn normalized(self) -> Self {
        Self {
            width: self.width.clamp(640, 3840) / 2 * 2,
            height: self.height.clamp(360, 2160) / 2 * 2,
            fps: self.fps.clamp(15, 120),
        }
    }
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputConfig {
    /// `auto`, `x264`, or `nvenc`.
    pub encoder: String,
    /// `speed`, `balanced`, `quality`, or an x264 preset name.
    pub preset: String,
    /// `mp4`, `mkv`, or `hybrid`.
    #[serde(default)]
    pub format: String,
    /// `h264`, `hevc`, or `av1`.
    #[serde(default)]
    pub video_codec: String,
    /// `aac` or `opus`.
    #[serde(default)]
    pub audio_codec: String,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub keyframe_interval_secs: u32,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            encoder: "auto".to_string(),
            preset: "balanced".to_string(),
            format: "mp4".to_string(),
            video_codec: "h264".to_string(),
            audio_codec: "aac".to_string(),
            video_bitrate_kbps: 6000,
            audio_bitrate_kbps: 160,
            keyframe_interval_secs: 2,
        }
    }
}

impl OutputConfig {
    pub fn normalized(&self) -> Self {
        let encoder = match self.encoder.to_ascii_lowercase().as_str() {
            "x264" => "x264",
            "nvenc" => "nvenc",
            _ => "auto",
        };
        let format = match self.format.to_ascii_lowercase().as_str() {
            "mkv" => "mkv",
            "hybrid" => "hybrid",
            _ => "mp4",
        };
        let video_codec = match self.video_codec.to_ascii_lowercase().as_str() {
            "av1" => "av1",
            "hevc" | "h265" => "hevc",
            _ => "h264",
        };
        let audio_codec = match self.audio_codec.to_ascii_lowercase().as_str() {
            "opus" => "opus",
            _ => "aac",
        };
        Self {
            encoder: encoder.to_string(),
            preset: self.preset.trim().to_ascii_lowercase(),
            format: format.to_string(),
            video_codec: video_codec.to_string(),
            audio_codec: audio_codec.to_string(),
            video_bitrate_kbps: self.video_bitrate_kbps.clamp(500, 51_200),
            audio_bitrate_kbps: self.audio_bitrate_kbps.clamp(64, 320),
            keyframe_interval_secs: self.keyframe_interval_secs.clamp(1, 10),
        }
    }
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoConfig {
    pub encoder: String,
    pub preset: String,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub keyframe_interval_secs: u32,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsSnapshot {
    pub fps: f64,
    pub cpu_percent: f64,
    pub bitrate_kbps: f64,
    pub render_lag_frames: u64,
    pub total_frames: u64,
    pub dropped_frames: u64,
    pub output_frames: u64,
    pub streaming: bool,
    pub recording: bool,
}

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioSnapshot {
    pub scenes: Vec<String>,
    pub scene_name: String,
    pub program_scene: String,
    pub studio_mode: bool,
    pub sources: Vec<StudioSource>,
    pub audio: Vec<AudioChannel>,
    pub recording: bool,
    pub streaming: bool,
    pub replay: bool,
    pub recording_path: Option<String>,
    pub canvas_width: u32,
    pub canvas_height: u32,
}

/// The selection rectangle drawn over the preview. Coordinates are fractions of the canvas.
#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub shown: bool,
    pub settled: bool,
    pub name: String,
    pub token: u64,
}

impl PreviewFrame {
    pub fn hidden() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            shown: false,
            settled: true,
            name: String::new(),
            token: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameWindow {
    pub title: String,
    pub product_name: String,
    pub executable: String,
    pub pid: u32,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub module_config_dir: PathBuf,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        let video = crate::paths::video_settings();
        let module_config_dir = crate::paths::data_dir().join("obs-modules");
        Self {
            width: video.width,
            height: video.height,
            fps: video.fps,
            module_config_dir,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSettings<'a> {
    pub server: &'a str,
    pub key: &'a str,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub prefer_hardware: bool,
    pub encoder: VideoEncoderChoice,
    pub preset: &'a str,
    pub keyframe_interval_secs: u32,
    pub video_codec: &'a str,
    pub audio_codec: &'a str,
}
