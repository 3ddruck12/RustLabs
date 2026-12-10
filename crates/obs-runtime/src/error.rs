use std::fmt::Display;

/// Failures a person can read. Raw libobs text stays in the log.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("The streaming engine is not running.")]
    Stopped,
    #[error("The streaming engine took too long to respond.")]
    Timeout,
    #[error("{0}")]
    Message(String),
}

impl RuntimeError {
    pub fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
}

pub(crate) fn engine(err: impl Display) -> RuntimeError {
    let raw = err.to_string();
    tracing::error!(%raw, "streaming engine error");
    RuntimeError::Message(humanize(&raw))
}

pub(crate) fn humanize(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("nvenc") {
        return "NVIDIA NVENC didn't start. Update the GPU driver, or switch the encoder to x264."
            .into();
    }
    if lower.contains("no available encoder")
        || lower.contains("no compatible encoder")
        || lower.contains("failed to create encoder")
        || lower.contains("encoder not found")
    {
        return "No compatible video encoder is available for that output.".into();
    }
    if lower.contains("browser") {
        return "The browser source didn't load. Run scripts/fetch-obs with --with-browser, then try again.".into();
    }
    "The streaming engine hit a problem. The details are in the log.".into()
}

#[cfg(test)]
mod tests {
    use super::humanize;

    #[test]
    fn nvenc_failures_do_not_leak_encoder_ids() {
        let message = humanize("failed to start obs_nvenc_h264_tex (-1)");
        assert!(message.contains("NVENC"));
        assert!(!message.contains("obs_nvenc"));
    }

    #[test]
    fn unknown_failures_point_at_the_log() {
        let message = humanize("obs_output_start failed: 0x80004005");
        assert!(message.contains("log"));
        assert!(!message.contains("0x80004005"));
    }
}
