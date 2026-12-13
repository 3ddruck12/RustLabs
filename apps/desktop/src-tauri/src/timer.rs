//! Cross-platform countdown state shared by the app and the stream overlay.
//!
//! The clock is monotonic (`Instant`), so changing the system time does not make
//! the countdown jump. Uptime for a live stream is owned by the OBS runtime.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TimerMode {
    Off,
    Countdown,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TimerSnapshot {
    pub mode: TimerMode,
    pub running: bool,
    pub remaining_seconds: u64,
    pub duration_seconds: u64,
    pub label: &'static str,
}

#[derive(Debug)]
struct Countdown {
    started: Option<Instant>,
    duration: Duration,
}

#[derive(Debug, Clone)]
pub struct TimerHub {
    countdown: Arc<Mutex<Countdown>>,
}

impl TimerHub {
    pub fn new() -> Self {
        Self {
            countdown: Arc::new(Mutex::new(Countdown {
                started: None,
                duration: Duration::ZERO,
            })),
        }
    }

    pub fn start(&self, seconds: u64) -> TimerSnapshot {
        let duration = Duration::from_secs(seconds.clamp(1, 24 * 60 * 60));
        let mut countdown = self
            .countdown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        countdown.started = Some(Instant::now());
        countdown.duration = duration;
        snapshot(&countdown)
    }

    pub fn stop(&self) -> TimerSnapshot {
        let mut countdown = self
            .countdown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        countdown.started = None;
        countdown.duration = Duration::ZERO;
        snapshot(&countdown)
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        let countdown = self
            .countdown
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        snapshot(&countdown)
    }
}

fn snapshot(countdown: &Countdown) -> TimerSnapshot {
    let Some(started) = countdown.started else {
        return TimerSnapshot {
            mode: TimerMode::Off,
            running: false,
            remaining_seconds: 0,
            duration_seconds: 0,
            label: "Starting soon",
        };
    };
    let elapsed = started.elapsed();
    let duration_seconds = countdown.duration.as_secs();
    let remaining = countdown.duration.saturating_sub(elapsed);
    TimerSnapshot {
        mode: TimerMode::Countdown,
        running: !remaining.is_zero(),
        remaining_seconds: remaining.as_secs(),
        duration_seconds,
        label: "Starting soon",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_starts_and_stops() {
        let hub = TimerHub::new();
        assert_eq!(hub.snapshot().mode, TimerMode::Off);
        let running = hub.start(60);
        assert_eq!(running.mode, TimerMode::Countdown);
        assert_eq!(running.duration_seconds, 60);
        assert!(running.running);
        assert!(running.remaining_seconds <= 60);
        assert_eq!(hub.stop().mode, TimerMode::Off);
    }

    #[test]
    fn countdown_clamps_tiny_durations() {
        let hub = TimerHub::new();
        let running = hub.start(0);
        assert!(running.running);
        assert!(running.remaining_seconds <= 1);
    }
}
