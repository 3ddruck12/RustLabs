use libobs_wrapper::enums::ObsLogLevel;
use libobs_wrapper::logger::ObsLogger;

#[derive(Debug)]
pub(crate) struct TracingObsLogger;

impl ObsLogger for TracingObsLogger {
    fn log(&mut self, level: ObsLogLevel, msg: String) {
        match level {
            ObsLogLevel::Error => tracing::error!(target: "libobs", "{msg}"),
            ObsLogLevel::Warning => tracing::warn!(target: "libobs", "{msg}"),
            ObsLogLevel::Info => tracing::info!(target: "libobs", "{msg}"),
            ObsLogLevel::Debug => tracing::debug!(target: "libobs", "{msg}"),
        }
    }
}
