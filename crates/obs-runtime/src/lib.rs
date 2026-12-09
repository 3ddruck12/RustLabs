//! The only crate allowed to call libobs.
//!
//! [`ObsRuntime`] owns one thread. Everything else sends it a request and waits.
//! High-frequency data (audio meters, stats) must be throttled before it leaves this crate.

#![cfg_attr(not(windows), allow(unused))]

#[cfg(not(windows))]
compile_error!("The RustLabs OBS runtime currently supports Windows. macOS comes after the Windows app is running.");

mod error;
mod logger;
mod runtime;
mod session;
mod types;

pub use error::RuntimeError;
pub use runtime::ObsRuntime;
pub use types::{
    CapabilitiesSnapshot, EncoderInfo, GameWindow, RecordingInfo, RuntimeConfig, StreamSettings,
    VideoEncoderChoice,
};
