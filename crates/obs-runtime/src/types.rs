use std::path::PathBuf;

/// Which video encoder a recording or stream should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoEncoderChoice {
    /// Software H.264. This is the predictable choice for tests.
    X264,
    /// NVIDIA NVENC H.264, with no software fallback.
    Nvenc,
    /// Hardware when the installed OBS runtime has it, otherwise software.
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderInfo {
    pub id: String,
    pub kind: String,
    pub codec: String,
}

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
        let module_config_dir = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RustLabs")
            .join("obs-modules");
        Self {
            width: 1920,
            height: 1080,
            fps: 60,
            module_config_dir,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamSettings<'a> {
    pub server: &'a str,
    pub key: &'a str,
    pub video_bitrate_kbps: u32,
    pub prefer_hardware: bool,
}
