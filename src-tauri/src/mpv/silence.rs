use crate::mpv::engine::{MAX_SPEED, MIN_SPEED};

/// Hysteresis thresholds (GUARD-13) preventing clipped words during smart silence skipping.
pub const SILENCE_THRESHOLD_DB: f64 = -35.0;
pub const SILENCE_ENTER_HYSTERESIS_MS: u64 = 350;
pub const SPEECH_EXIT_HYSTERESIS_MS: u64 = 120;
pub const DEFAULT_SILENCE_SKIP_SPEED: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SilencePhase {
    Normal,
    PendingSilence { since_ms: u64 },
    Skipping,
    PendingSpeech { since_ms: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SilenceLogEvent {
    SilenceStart { at_sec: f64 },
    SilenceEnd { at_sec: f64, duration_sec: f64 },
}

/// Deterministic hysteresis state machine for Smart Silence Skip.
///
/// Requires 350ms continuous silence before accelerating to `skip_speed` (`4x`/`6x`, etc.)
/// and 120ms continuous speech onset before restoring the user's target playback speed.
#[derive(Debug, Clone)]
pub struct SilenceSkipMachine {
    enabled: bool,
    user_speed: f64,
    skip_speed: f64,
    threshold_db: f64,
    enter_ms: u64,
    exit_ms: u64,
    phase: SilencePhase,
}

impl Default for SilenceSkipMachine {
    fn default() -> Self {
        Self::new(DEFAULT_SILENCE_SKIP_SPEED)
    }
}

impl SilenceSkipMachine {
    pub fn new(skip_speed: f64) -> Self {
        Self {
            enabled: false,
            user_speed: 1.0,
            skip_speed: skip_speed.clamp(2.0, MAX_SPEED),
            threshold_db: SILENCE_THRESHOLD_DB,
            enter_ms: SILENCE_ENTER_HYSTERESIS_MS,
            exit_ms: SPEECH_EXIT_HYSTERESIS_MS,
            phase: SilencePhase::Normal,
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn skip_speed(&self) -> f64 {
        self.skip_speed
    }

    pub fn user_speed(&self) -> f64 {
        self.user_speed
    }

    pub fn phase(&self) -> SilencePhase {
        self.phase
    }

    pub fn is_skipping(&self) -> bool {
        matches!(
            self.phase,
            SilencePhase::Skipping | SilencePhase::PendingSpeech { .. }
        )
    }

    pub fn set_user_speed(&mut self, speed: f64) {
        self.user_speed = speed.clamp(MIN_SPEED, MAX_SPEED);
    }

    pub fn set_skip_speed(&mut self, speed: f64) -> Option<f64> {
        let clamped = speed.clamp(2.0, MAX_SPEED);
        self.skip_speed = clamped;
        if self.enabled && self.is_skipping() {
            Some(clamped)
        } else {
            None
        }
    }

    /// Enable or disable silence skipping. Disabling while active returns `Some(user_speed)`
    /// so playback immediately restores to the user's preferred speed.
    pub fn set_enabled(&mut self, enabled: bool) -> Option<f64> {
        if self.enabled == enabled {
            return None;
        }
        self.enabled = enabled;
        if !enabled {
            let was_skipping = self.is_skipping();
            self.phase = SilencePhase::Normal;
            if was_skipping {
                return Some(self.user_speed);
            }
        } else {
            self.phase = SilencePhase::Normal;
        }
        None
    }

    pub fn reset(&mut self) -> Option<f64> {
        let was_skipping = self.is_skipping();
        self.phase = SilencePhase::Normal;
        was_skipping.then_some(self.user_speed)
    }

    /// Feed an RMS loudness observation (in dBFS) at monotonic timestamp `now_ms`.
    /// Returns `Some(target_speed)` only when a hysteresis-guarded speed transition occurs.
    pub fn observe_rms_db(&mut self, rms_db: f64, now_ms: u64) -> Option<f64> {
        let is_silent = rms_db <= self.threshold_db;
        self.observe_signal(is_silent, now_ms)
    }

    /// Feed a binary silence/speech signal at monotonic timestamp `now_ms`.
    pub fn observe_signal(&mut self, is_silent: bool, now_ms: u64) -> Option<f64> {
        if !self.enabled {
            return None;
        }

        match self.phase {
            SilencePhase::Normal => {
                if is_silent {
                    self.phase = SilencePhase::PendingSilence { since_ms: now_ms };
                }
                None
            }
            SilencePhase::PendingSilence { since_ms } => {
                if !is_silent {
                    self.phase = SilencePhase::Normal;
                    None
                } else if now_ms.saturating_sub(since_ms) >= self.enter_ms {
                    self.phase = SilencePhase::Skipping;
                    Some(self.skip_speed)
                } else {
                    None
                }
            }
            SilencePhase::Skipping => {
                if !is_silent {
                    self.phase = SilencePhase::PendingSpeech { since_ms: now_ms };
                }
                None
            }
            SilencePhase::PendingSpeech { since_ms } => {
                if is_silent {
                    self.phase = SilencePhase::Skipping;
                    None
                } else if now_ms.saturating_sub(since_ms) >= self.exit_ms {
                    self.phase = SilencePhase::Normal;
                    Some(self.user_speed)
                } else {
                    None
                }
            }
        }
    }

    /// Handle FFmpeg `silencedetect` filter events (`d=0.35`).
    ///
    /// Because FFmpeg's `silencedetect=n=-35dB:d=0.35` only emits `silence_start` after
    /// 350ms of continuous silence has already elapsed, `SilenceStart` immediately jumps to
    /// `skip_speed`. `SilenceEnd` enters `PendingSpeech` so `tick()` enforces the full
    /// 120ms speech-onset hysteresis before restoring `user_speed`.
    pub fn observe_log_event(&mut self, event: SilenceLogEvent, now_ms: u64) -> Option<f64> {
        if !self.enabled {
            return None;
        }
        match event {
            SilenceLogEvent::SilenceStart { .. } => {
                if !self.is_skipping() {
                    self.phase = SilencePhase::Skipping;
                    Some(self.skip_speed)
                } else {
                    self.phase = SilencePhase::Skipping;
                    None
                }
            }
            SilenceLogEvent::SilenceEnd { .. } => {
                if matches!(self.phase, SilencePhase::Skipping) {
                    self.phase = SilencePhase::PendingSpeech { since_ms: now_ms };
                }
                None
            }
        }
    }

    /// Advance pending hysteresis timers when polled on the event loop.
    pub fn tick(&mut self, now_ms: u64) -> Option<f64> {
        if !self.enabled {
            return None;
        }
        match self.phase {
            SilencePhase::PendingSilence { since_ms }
                if now_ms.saturating_sub(since_ms) >= self.enter_ms =>
            {
                self.phase = SilencePhase::Skipping;
                Some(self.skip_speed)
            }
            SilencePhase::PendingSpeech { since_ms }
                if now_ms.saturating_sub(since_ms) >= self.exit_ms =>
            {
                self.phase = SilencePhase::Normal;
                Some(self.user_speed)
            }
            _ => None,
        }
    }
}

/// Parse FFmpeg `silencedetect` log lines emitted by libmpv's `lavfi` filter.
pub fn parse_silencedetect_line(text: &str) -> Option<SilenceLogEvent> {
    if let Some(rest) = text.split("silence_start:").nth(1) {
        let token = rest.split_whitespace().next()?;
        let at_sec = token.parse::<f64>().ok()?;
        return Some(SilenceLogEvent::SilenceStart { at_sec });
    }
    if let Some(rest) = text.split("silence_end:").nth(1) {
        let at_sec = rest.split_whitespace().next()?.parse::<f64>().ok()?;
        let duration_sec = text
            .split("silence_duration:")
            .nth(1)
            .and_then(|s| s.split_whitespace().next())
            .and_then(|t| t.parse::<f64>().ok())
            .unwrap_or(0.0);
        return Some(SilenceLogEvent::SilenceEnd {
            at_sec,
            duration_sec,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_350ms_silence_enter_and_120ms_speech_exit_hysteresis() {
        let mut sm = SilenceSkipMachine::new(6.0);
        sm.set_user_speed(1.25);
        assert_eq!(sm.set_enabled(true), None);

        // Brief silence (<350ms) must NOT trigger speed jump.
        assert_eq!(sm.observe_rms_db(-42.0, 0), None);
        assert_eq!(sm.observe_rms_db(-42.0, 349), None);
        assert_eq!(sm.phase(), SilencePhase::PendingSilence { since_ms: 0 });
        assert_eq!(sm.observe_rms_db(-18.0, 349), None);
        assert_eq!(sm.phase(), SilencePhase::Normal);

        // Full 350ms continuous silence jumps cleanly to 6.0x.
        assert_eq!(sm.observe_rms_db(-40.0, 1000), None);
        assert_eq!(sm.observe_rms_db(-40.0, 1349), None);
        assert_eq!(sm.observe_rms_db(-40.0, 1350), Some(6.0));
        assert_eq!(sm.phase(), SilencePhase::Skipping);

        // Brief noise/click (<120ms) must NOT exit skipping.
        assert_eq!(sm.observe_rms_db(-20.0, 2000), None);
        assert_eq!(sm.observe_rms_db(-20.0, 2119), None);
        assert_eq!(sm.observe_rms_db(-45.0, 2119), None);
        assert_eq!(sm.phase(), SilencePhase::Skipping);

        // Full 120ms speech onset smoothly restores user's target speed (1.25x).
        assert_eq!(sm.observe_rms_db(-15.0, 3000), None);
        assert_eq!(sm.observe_rms_db(-15.0, 3119), None);
        assert_eq!(sm.observe_rms_db(-15.0, 3120), Some(1.25));
        assert_eq!(sm.phase(), SilencePhase::Normal);
    }

    #[test]
    fn disabling_while_skipping_restores_user_speed() {
        let mut sm = SilenceSkipMachine::new(4.0);
        sm.set_user_speed(1.5);
        sm.set_enabled(true);
        assert_eq!(sm.observe_signal(true, 0), None);
        assert_eq!(sm.observe_signal(true, 350), Some(4.0));
        assert_eq!(sm.set_enabled(false), Some(1.5));
        assert_eq!(sm.phase(), SilencePhase::Normal);
    }

    #[test]
    fn parses_ffmpeg_silencedetect_log_lines() {
        let start = parse_silencedetect_line("[silencedetect @ 000001] silence_start: 14.253");
        assert_eq!(start, Some(SilenceLogEvent::SilenceStart { at_sec: 14.253 }));

        let end = parse_silencedetect_line(
            "[silencedetect @ 000001] silence_end: 16.503 | silence_duration: 2.25",
        );
        assert_eq!(
            end,
            Some(SilenceLogEvent::SilenceEnd {
                at_sec: 16.503,
                duration_sec: 2.25
            })
        );
        assert_eq!(parse_silencedetect_line("unrelated log output"), None);
    }

    #[test]
    fn log_events_respect_120ms_speech_restore_via_tick() {
        let mut sm = SilenceSkipMachine::new(4.0);
        sm.set_user_speed(1.0);
        sm.set_enabled(true);

        assert_eq!(
            sm.observe_log_event(SilenceLogEvent::SilenceStart { at_sec: 5.0 }, 100),
            Some(4.0)
        );
        assert_eq!(
            sm.observe_log_event(
                SilenceLogEvent::SilenceEnd {
                    at_sec: 6.2,
                    duration_sec: 1.2
                },
                500
            ),
            None
        );
        assert_eq!(sm.tick(619), None);
        assert_eq!(sm.tick(620), Some(1.0));
    }
}
