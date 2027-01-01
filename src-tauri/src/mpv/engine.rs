use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::mpv::loader::{MpvContext, MpvError};

pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 8.0;
pub const SPEED_PRESETS: &[f64] = &[0.5, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
pub const DEFAULT_HWDEC_MODE: &str = "d3d11va-copy";
pub const SOFTWARE_HWDEC_MODE: &str = "no";
pub const DROP_FALLBACK_WINDOW: Duration = Duration::from_secs(2);
pub const DROP_FALLBACK_MIN_ELAPSED: Duration = Duration::from_millis(1500);
pub const DROP_FALLBACK_RATIO_THRESHOLD: f64 = 0.15;
pub const DROP_FALLBACK_MIN_SPEED: f64 = 2.0;
/// Minimum FFmpeg version required to mitigate CVE-2026-8461 (PixelSmash) & CVE-2026-90816.
pub const MIN_SAFE_FFMPEG_VERSION: (u32, u32, u32) = (8, 1, 2);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegSecurityStatus {
    pub raw_version: Option<String>,
    pub parsed_version: Option<(u32, u32, u32)>,
    pub meets_min_version: bool,
    pub warning: Option<String>,
}

/// Extract semantic `(major, minor, patch)` from mpv's `ffmpeg-version` string.
pub fn parse_ffmpeg_version(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim();
    // Skip leading 'n' (e.g. "n8.1.2-4-gabc") or find first digit run followed by '.'
    let start = trimmed.find(|c: char| c.is_ascii_digit())?;
    let tail = &trimmed[start..];
    let core: String = tail
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = core.split('.').filter(|s| !s.is_empty());
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    // Guard against date strings like "2026" being mistaken for semver major version 2026.
    if major > 100 {
        return None;
    }
    Some((major, minor, patch))
}

pub fn check_ffmpeg_security(raw: Option<&str>) -> FfmpegSecurityStatus {
    let raw_version = raw.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let parsed_version = raw_version.as_deref().and_then(parse_ffmpeg_version);
    match (&raw_version, parsed_version) {
        (Some(_), Some(ver)) if ver >= MIN_SAFE_FFMPEG_VERSION => FfmpegSecurityStatus {
            raw_version,
            parsed_version: Some(ver),
            meets_min_version: true,
            warning: None,
        },
        (Some(rv), Some(ver)) => FfmpegSecurityStatus {
            raw_version: Some(rv.clone()),
            parsed_version: Some(ver),
            meets_min_version: false,
            warning: Some(format!(
                "Bundled FFmpeg {}.{}.{} is older than 8.1.2; vd=-magicyuv and sandbox mitigations remain enforced (CVE-2026-8461 / CVE-2026-90816).",
                ver.0, ver.1, ver.2
            )),
        },
        (Some(rv), None) => FfmpegSecurityStatus {
            raw_version: Some(rv.clone()),
            parsed_version: None,
            meets_min_version: false,
            warning: Some(format!(
                "FFmpeg version '{rv}' is non-semver (likely a git snapshot); confirm build date post-dates FFmpeg 8.1.2. vd=-magicyuv and sandbox mitigations remain enforced."
            )),
        },
        (None, _) => FfmpegSecurityStatus {
            raw_version: None,
            parsed_version: None,
            meets_min_version: false,
            warning: Some("FFmpeg version property unavailable from libmpv-2.dll.".to_string()),
        },
    }
}

/// Mandatory startup options applied strictly BEFORE `mpv_initialize` (GEMINI.md & Phase 2).
pub const MANDATORY_STARTUP_OPTIONS: &[(&str, &str)] = &[
    // Video rendering coherence (safe for 2GB+ VRAM AMD/Intel/NVIDIA GPUs)
    ("vo", "gpu"),
    ("gpu-api", "d3d11"),
    ("d3d11-flip", "yes"),
    ("hwdec", DEFAULT_HWDEC_MODE),
    ("vd-lavc-threads", "0"),
    ("framedrop", "vo"), // NEVER framedrop=decoder
    ("video-sync", "audio"),
    // 8x pitch-corrected audio coherence
    ("audio-pitch-correction", "yes"),
    ("af", "scaletempo2=max-speed=16"),
    // Buffering for smooth scrubbing & high-speed playback
    ("demuxer-readahead-secs", "30"),
    ("demuxer-max-bytes", "150MiB"),
    ("demuxer-max-back-bytes", "50MiB"),
    // Playback lifecycle & sandboxing (CVE-2026 mitigations)
    ("keep-open", "yes"),
    ("idle", "yes"),
    ("config", "no"),
    ("load-scripts", "no"),
    ("load-auto-profiles", "no"),
    ("ytdl", "no"),
    ("vd", "-magicyuv"),
    // Window integration & UI suppression
    ("keepaspect-window", "no"),
    ("osd-level", "0"),
    ("osc", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
    ("pause", "yes"),
    // 200% Voice Clarity volume headroom
    ("volume-max", "200"),
];

/// Apply every mandatory startup option strictly before `mpv_initialize`.
pub fn apply_startup_options(
    ctx: &MpvContext,
    wid: &str,
    initial_volume: f64,
    initial_muted: bool,
) -> Result<(), MpvError> {
    ctx.set_option_string("wid", wid)?;
    for (name, value) in MANDATORY_STARTUP_OPTIONS {
        ctx.set_option_string(name, value)?;
    }
    ctx.set_option_string("volume", &format!("{:.1}", initial_volume.clamp(0.0, 200.0)))?;
    ctx.set_option_string("mute", if initial_muted { "yes" } else { "no" })?;
    Ok(())
}

/// Zero-flash file switch: keep the last rendered frame onscreen during replacement
/// and atomically issue `loadfile <path> replace`.
pub fn switch_file_zero_flash(
    ctx: &MpvContext,
    canonical_path: &str,
    resume_pos_sec: Option<f64>,
    resume_speed: Option<f64>,
) -> Result<(), MpvError> {
    ctx.set_property_string("keep-open", "always")?;
    if let Some(speed) = resume_speed {
        ctx.set_property_string("speed", &format!("{:.3}", speed.clamp(MIN_SPEED, MAX_SPEED)))?;
    }
    let load_res = ctx.command(&["loadfile", canonical_path, "replace"]);
    // Always restore normal keep-open behavior after initiating atomic replacement.
    let _ = ctx.set_property_string("keep-open", "yes");
    load_res?;

    if let Some(pos) = resume_pos_sec.filter(|p| *p > 2.0) {
        let _ = ctx.command(&["seek", &format!("{pos:.3}"), "absolute"]);
    }
    ctx.set_property_string("pause", "no")?;
    Ok(())
}

/// Telemetry badge emitted to the UI via `engine://telemetry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineTelemetry {
    pub hwdec_mode: String,
    pub hwdec_current: Option<String>,
    pub fallback_active: bool,
    pub fallback_reason: Option<String>,
    pub drop_rate_pct: f64,
    pub vo_drops: i64,
    pub decoder_drops: i64,
    pub container_fps: Option<f64>,
    pub video_codec: Option<String>,
    pub pixel_format: Option<String>,
    pub audio_channels: i64,
    pub voice_clarity: bool,
    pub silence_skip_enabled: bool,
    pub silence_skipping: bool,
    pub silence_skip_speed: f64,
    pub active_af_chain: String,
}

impl Default for EngineTelemetry {
    fn default() -> Self {
        Self {
            hwdec_mode: DEFAULT_HWDEC_MODE.to_string(),
            hwdec_current: None,
            fallback_active: false,
            fallback_reason: None,
            drop_rate_pct: 0.0,
            vo_drops: 0,
            decoder_drops: 0,
            container_fps: None,
            video_codec: None,
            pixel_format: None,
            audio_channels: 2,
            voice_clarity: false,
            silence_skip_enabled: false,
            silence_skipping: false,
            silence_skip_speed: 4.0,
            active_af_chain: "scaletempo2=max-speed=16".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct DropSample {
    at: Instant,
    vo_drops: i64,
    decoder_drops: i64,
    speed: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FallbackDecision {
    pub reason: String,
    pub drop_rate_pct: f64,
}

/// Sliding 2-second monitor that switches to software decoding (`hwdec=no`, `vd-lavc-threads=0`)
/// when dropped frames exceed 15% at speed >= 2.0x or when `hwdec-current` fails on 10-bit/AV1.
#[derive(Debug)]
pub struct HwFallbackMonitor {
    samples: VecDeque<DropSample>,
    last_vo_drops: i64,
    last_decoder_drops: i64,
    container_fps: Option<f64>,
    video_codec: Option<String>,
    pixel_format: Option<String>,
    hwdec_current: Option<String>,
    fallback_active: bool,
    fallback_reason: Option<String>,
    last_drop_rate_pct: f64,
    saw_video_reconfig: bool,
}

impl Default for HwFallbackMonitor {
    fn default() -> Self {
        Self {
            samples: VecDeque::new(),
            last_vo_drops: 0,
            last_decoder_drops: 0,
            container_fps: None,
            video_codec: None,
            pixel_format: None,
            hwdec_current: None,
            fallback_active: false,
            fallback_reason: None,
            last_drop_rate_pct: 0.0,
            saw_video_reconfig: false,
        }
    }
}

impl HwFallbackMonitor {
    pub fn reset_for_new_file(&mut self) {
        self.samples.clear();
        self.last_vo_drops = 0;
        self.last_decoder_drops = 0;
        self.container_fps = None;
        self.video_codec = None;
        self.pixel_format = None;
        self.hwdec_current = None;
        self.fallback_active = false;
        self.fallback_reason = None;
        self.last_drop_rate_pct = 0.0;
        self.saw_video_reconfig = false;
    }

    pub fn set_container_fps(&mut self, fps: f64) {
        if fps.is_finite() && fps > 0.5 && fps < 500.0 {
            self.container_fps = Some(fps);
        }
    }

    pub fn set_video_codec(&mut self, codec: String) {
        self.video_codec = (!codec.is_empty()).then_some(codec);
    }

    pub fn set_pixel_format(&mut self, pix_fmt: String) {
        self.pixel_format = (!pix_fmt.is_empty()).then_some(pix_fmt);
    }

    pub fn mark_video_reconfig(&mut self) {
        self.saw_video_reconfig = true;
    }

    pub fn set_vo_drops(&mut self, drops: i64, speed: f64, now: Instant) -> Option<FallbackDecision> {
        if drops < self.last_vo_drops {
            self.samples.clear();
        }
        self.last_vo_drops = drops.max(0);
        self.record_sample(speed, now)
    }

    pub fn set_decoder_drops(
        &mut self,
        drops: i64,
        speed: f64,
        now: Instant,
    ) -> Option<FallbackDecision> {
        if drops < self.last_decoder_drops {
            self.samples.clear();
        }
        self.last_decoder_drops = drops.max(0);
        self.record_sample(speed, now)
    }

    pub fn set_hwdec_current(&mut self, hwdec: Option<String>) -> Option<FallbackDecision> {
        self.hwdec_current = hwdec.filter(|s| !s.is_empty());
        if self.fallback_active || !self.saw_video_reconfig {
            return None;
        }

        let current = self.hwdec_current.as_deref().unwrap_or("no");
        if current == "no" && self.is_high_risk_hwdec_format() {
            let fmt = self.pixel_format.as_deref().unwrap_or("unknown");
            let codec = self.video_codec.as_deref().unwrap_or("unknown");
            self.fallback_active = true;
            let reason = format!(
                "Hardware decode unavailable for {codec} ({fmt}); switched to software decoding."
            );
            self.fallback_reason = Some(reason.clone());
            return Some(FallbackDecision {
                reason,
                drop_rate_pct: self.last_drop_rate_pct,
            });
        }
        None
    }

    fn is_high_risk_hwdec_format(&self) -> bool {
        let codec = self.video_codec.as_deref().unwrap_or("").to_ascii_lowercase();
        let pix = self.pixel_format.as_deref().unwrap_or("").to_ascii_lowercase();
        codec.contains("av1")
            || pix.contains("p010")
            || pix.contains("10le")
            || pix.contains("10be")
            || pix.contains("yuv420p10")
            || pix.contains("yuv444p10")
    }

    fn record_sample(&mut self, speed: f64, now: Instant) -> Option<FallbackDecision> {
        self.samples.push_back(DropSample {
            at: now,
            vo_drops: self.last_vo_drops,
            decoder_drops: self.last_decoder_drops,
            speed: speed.clamp(MIN_SPEED, MAX_SPEED),
        });

        while let Some(front) = self.samples.front() {
            if now.saturating_duration_since(front.at) > DROP_FALLBACK_WINDOW {
                self.samples.pop_front();
            } else {
                break;
            }
        }

        let (Some(oldest), Some(latest)) = (self.samples.front(), self.samples.back()) else {
            return None;
        };

        let elapsed = latest.at.saturating_duration_since(oldest.at);
        if elapsed.is_zero() {
            return None;
        }

        let delta_vo = (latest.vo_drops - oldest.vo_drops).max(0);
        let delta_dec = (latest.decoder_drops - oldest.decoder_drops).max(0);
        let delta_drops = delta_vo + delta_dec;

        let base_fps = self.container_fps.unwrap_or(30.0);
        let avg_speed = (oldest.speed + latest.speed) * 0.5;
        let expected_frames = (base_fps * avg_speed.max(1.0) * elapsed.as_secs_f64()).max(1.0);
        let ratio = (delta_drops as f64 / expected_frames).clamp(0.0, 1.0);
        self.last_drop_rate_pct = (ratio * 1000.0).round() / 10.0;

        if !self.fallback_active
            && latest.speed >= DROP_FALLBACK_MIN_SPEED
            && elapsed >= DROP_FALLBACK_MIN_ELAPSED
            && ratio > DROP_FALLBACK_RATIO_THRESHOLD
        {
            self.fallback_active = true;
            let reason = format!(
                "Dropped {:.1}% frames over {:.1}s at {:.2}x; switched to software decoding (hwdec=no).",
                self.last_drop_rate_pct,
                elapsed.as_secs_f64(),
                latest.speed
            );
            self.fallback_reason = Some(reason.clone());
            return Some(FallbackDecision {
                reason,
                drop_rate_pct: self.last_drop_rate_pct,
            });
        }

        None
    }

    pub fn fallback_active(&self) -> bool {
        self.fallback_active
    }

    pub fn hwdec_mode(&self) -> &'static str {
        if self.fallback_active {
            SOFTWARE_HWDEC_MODE
        } else {
            DEFAULT_HWDEC_MODE
        }
    }

    pub fn fallback_reason(&self) -> Option<&str> {
        self.fallback_reason.as_deref()
    }

    pub fn drop_rate_pct(&self) -> f64 {
        self.last_drop_rate_pct
    }

    pub fn vo_drops(&self) -> i64 {
        self.last_vo_drops
    }

    pub fn decoder_drops(&self) -> i64 {
        self.last_decoder_drops
    }

    pub fn container_fps(&self) -> Option<f64> {
        self.container_fps
    }

    pub fn video_codec(&self) -> Option<&str> {
        self.video_codec.as_deref()
    }

    pub fn pixel_format(&self) -> Option<&str> {
        self.pixel_format.as_deref()
    }

    pub fn hwdec_current(&self) -> Option<&str> {
        self.hwdec_current.as_deref()
    }
}

/// Apply software decoding fallback (`hwdec=no`, `vd-lavc-threads=0`) on a live mpv context.
pub fn apply_software_decode_fallback(ctx: &MpvContext) -> Result<(), MpvError> {
    ctx.set_property_string("vd-lavc-threads", "0")?;
    ctx.set_property_string("hwdec", SOFTWARE_HWDEC_MODE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mandatory_options_satisfy_coherence_and_security_guardrails() {
        let map: std::collections::HashMap<_, _> = MANDATORY_STARTUP_OPTIONS.iter().copied().collect();
        assert_eq!(map.get("vo"), Some(&"gpu"));
        assert_eq!(map.get("gpu-api"), Some(&"d3d11"));
        assert_eq!(map.get("d3d11-flip"), Some(&"yes"));
        assert_eq!(map.get("hwdec"), Some(&"d3d11va-copy"));
        assert_eq!(map.get("vd-lavc-threads"), Some(&"0"));
        assert_eq!(map.get("framedrop"), Some(&"vo"));
        assert_ne!(map.get("framedrop"), Some(&"decoder"));
        assert_eq!(map.get("video-sync"), Some(&"audio"));
        assert_eq!(map.get("audio-pitch-correction"), Some(&"yes"));
        assert_eq!(map.get("af"), Some(&"scaletempo2=max-speed=16"));
        assert_eq!(map.get("demuxer-readahead-secs"), Some(&"30"));
        assert_eq!(map.get("demuxer-max-bytes"), Some(&"150MiB"));
        assert_eq!(map.get("demuxer-max-back-bytes"), Some(&"50MiB"));
        assert_eq!(map.get("keep-open"), Some(&"yes"));
        assert_eq!(map.get("idle"), Some(&"yes"));
        assert_eq!(map.get("config"), Some(&"no"));
        assert_eq!(map.get("load-scripts"), Some(&"no"));
        assert_eq!(map.get("load-auto-profiles"), Some(&"no"));
        assert_eq!(map.get("ytdl"), Some(&"no"));
        assert_eq!(map.get("vd"), Some(&"-magicyuv"));
        assert_eq!(map.get("volume-max"), Some(&"200"));
    }

    #[test]
    fn fallback_monitor_triggers_on_excess_drops_at_high_speed() {
        let mut mon = HwFallbackMonitor::default();
        mon.set_container_fps(30.0);
        let t0 = Instant::now();

        assert!(mon.set_vo_drops(0, 4.0, t0).is_none());
        // 4.0x * 30fps * 2.0s = 240 expected frames; 48 drops = 20% > 15%
        let decision = mon.set_vo_drops(48, 4.0, t0 + Duration::from_secs(2));
        assert!(decision.is_some());
        assert!(mon.fallback_active());
        assert_eq!(mon.hwdec_mode(), "no");
    }

    #[test]
    fn fallback_monitor_ignores_drops_below_2x_speed() {
        let mut mon = HwFallbackMonitor::default();
        mon.set_container_fps(30.0);
        let t0 = Instant::now();

        assert!(mon.set_vo_drops(0, 1.5, t0).is_none());
        assert!(mon.set_vo_drops(50, 1.5, t0 + Duration::from_secs(2)).is_none());
        assert!(!mon.fallback_active());
    }

    #[test]
    fn fallback_monitor_triggers_when_hwdec_fails_on_av1_10bit() {
        let mut mon = HwFallbackMonitor::default();
        mon.set_video_codec("av1".to_string());
        mon.set_pixel_format("yuv420p10le".to_string());
        mon.mark_video_reconfig();

        let decision = mon.set_hwdec_current(Some("no".to_string()));
        assert!(decision.is_some());
        assert!(mon.fallback_active());

        mon.reset_for_new_file();
        assert!(!mon.fallback_active());
        assert_eq!(mon.hwdec_mode(), DEFAULT_HWDEC_MODE);
    }

    #[test]
    fn parses_ffmpeg_version_and_checks_cve_2026_floor() {
        assert_eq!(parse_ffmpeg_version("8.1.2"), Some((8, 1, 2)));
        assert_eq!(parse_ffmpeg_version("n8.2.1-3-gabcdef"), Some((8, 2, 1)));
        assert_eq!(parse_ffmpeg_version("git-2026-12-10-abcd"), None);

        assert!(check_ffmpeg_security(Some("8.1.2")).meets_min_version);
        assert!(check_ffmpeg_security(Some("n8.2.0")).meets_min_version);
        assert!(!check_ffmpeg_security(Some("8.1.1")).meets_min_version);
        assert!(check_ffmpeg_security(Some("8.1.1")).warning.is_some());
        assert!(!check_ffmpeg_security(Some("git-2026-12-10-abcd")).meets_min_version);
    }
}
