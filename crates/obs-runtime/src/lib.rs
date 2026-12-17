//! The only crate allowed to call libobs.
//!
//! [`ObsRuntime`] owns one thread. Everything else sends it a request and waits.
//! High-frequency data (audio meters, stats) must be throttled before it leaves this crate.

#![cfg_attr(not(any(windows, target_os = "linux")), allow(unused))]

#[cfg(not(any(windows, target_os = "linux")))]
compile_error!("RustLabs supports Windows and Linux. macOS is not wired up yet.");

mod delay_filter;
mod error;
mod logger;
mod paths;
mod platform;
mod runtime;
mod session;
mod types;
pub mod virtual_camera;

pub use error::RuntimeError;
pub use paths::{data_dir, save_video_settings, video_settings, videos_dir};
pub use runtime::{capture_titles, ObsRuntime};
pub use types::{
    AppliedFilter, AudioChannel, AudioLevel, AutoConfig, CapabilitiesSnapshot, EncoderInfo,
    FieldOption, FilterChoice, GameWindow, OutputConfig, PreviewFrame, RecordingInfo,
    RuntimeConfig, SourceField, SourceInspector, SourceTransform, StatsSnapshot, StreamSettings,
    StreamSummary, StudioHealth, StudioSnapshot, StudioSource, VideoEncoderChoice, VideoSettings,
};
