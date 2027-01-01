use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{unix_timestamp_secs, WatchHistoryEntry};
use crate::mpv::audio::{apply_audio_filter_chain, build_audio_filter_chain, AudioFilterConfig, MAX_VOLUME};
use crate::mpv::engine::{
    apply_software_decode_fallback, apply_startup_options, check_ffmpeg_security,
    switch_file_zero_flash, EngineTelemetry, FfmpegSecurityStatus, HwFallbackMonitor, MAX_SPEED,
    MIN_SPEED,
};
use crate::mpv::loader::{MpvApi, MpvContext, MpvError, MpvEvent, MpvFormat, MpvPropertyValue};
use crate::mpv::silence::{parse_silencedetect_line, SilenceSkipMachine};
use crate::mpv::tracks::{parse_chapter_list_json, parse_track_list_json};
use crate::state::AppState;

pub const EVENT_PLAYER_STATE: &str = "player://state";
pub const EVENT_ENGINE_TELEMETRY: &str = "engine://telemetry";
pub const EVENT_CHAPTERS_UPDATED: &str = "player://chapters";
pub const EVENT_TRACKS_UPDATED: &str = "player://tracks";

struct EngineCoordinators {
    hw_monitor: HwFallbackMonitor,
    silence: SilenceSkipMachine,
    audio_cfg: AudioFilterConfig,
    start_instant: Instant,
}

impl EngineCoordinators {
    fn new() -> Self {
        Self {
            hw_monitor: HwFallbackMonitor::default(),
            silence: SilenceSkipMachine::default(),
            audio_cfg: AudioFilterConfig::default(),
            start_instant: Instant::now(),
        }
    }

    fn elapsed_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    fn telemetry(&self) -> EngineTelemetry {
        EngineTelemetry {
            hwdec_mode: self.hw_monitor.hwdec_mode().to_string(),
            hwdec_current: self.hw_monitor.hwdec_current().map(str::to_string),
            fallback_active: self.hw_monitor.fallback_active(),
            fallback_reason: self.hw_monitor.fallback_reason().map(str::to_string),
            drop_rate_pct: self.hw_monitor.drop_rate_pct(),
            vo_drops: self.hw_monitor.vo_drops(),
            decoder_drops: self.hw_monitor.decoder_drops(),
            container_fps: self.hw_monitor.container_fps(),
            video_codec: self.hw_monitor.video_codec().map(str::to_string),
            pixel_format: self.hw_monitor.pixel_format().map(str::to_string),
            audio_channels: self.audio_cfg.channels,
            voice_clarity: self.audio_cfg.voice_clarity,
            silence_skip_enabled: self.silence.enabled(),
            silence_skipping: self.silence.is_skipping(),
            silence_skip_speed: self.silence.skip_speed(),
            active_af_chain: build_audio_filter_chain(self.audio_cfg),
        }
    }
}

/// High-level controller owning a live `MpvContext`, adaptive 8x coherence coordinators,
/// and the dedicated `mpv_wait_event` thread.
pub struct MpvController {
    ctx: Arc<MpvContext>,
    coords: Arc<Mutex<EngineCoordinators>>,
    stop_flag: Arc<AtomicBool>,
    ffmpeg_security: FfmpegSecurityStatus,
    event_thread: Option<JoinHandle<()>>,
}

impl MpvController {
    pub fn start(
        api: Arc<MpvApi>,
        wid: &str,
        initial_volume: f64,
        initial_muted: bool,
        app_handle: AppHandle,
    ) -> Result<Self, MpvError> {
        let ctx = Arc::new(MpvContext::create(api)?);

        // Apply all mandatory 8x coherence, sandbox, CVE-2026, and 200% audio options BEFORE init.
        apply_startup_options(&ctx, wid, initial_volume, initial_muted)?;
        ctx.initialize()?;

        // Request FFmpeg info logs so lavfi silencedetect emits silence_start / silence_end.
        let _ = ctx.request_log_messages("info");
        let ffmpeg_raw = ctx.get_property_string("ffmpeg-version").ok().flatten();
        let ffmpeg_security = check_ffmpeg_security(ffmpeg_raw.as_deref());

        ctx.observe_property(1, "pause", MpvFormat::Flag)?;
        ctx.observe_property(2, "time-pos", MpvFormat::Double)?;
        ctx.observe_property(3, "duration", MpvFormat::Double)?;
        ctx.observe_property(4, "speed", MpvFormat::Double)?;
        ctx.observe_property(5, "volume", MpvFormat::Double)?;
        ctx.observe_property(6, "mute", MpvFormat::Flag)?;
        ctx.observe_property(7, "sid", MpvFormat::Int64)?;
        ctx.observe_property(8, "secondary-sid", MpvFormat::Int64)?;
        ctx.observe_property(9, "aid", MpvFormat::Int64)?;
        ctx.observe_property(10, "eof-reached", MpvFormat::Flag)?;
        ctx.observe_property(11, "media-title", MpvFormat::String)?;
        ctx.observe_property(12, "frame-drop-count", MpvFormat::Int64)?;
        ctx.observe_property(13, "decoder-frame-drop-count", MpvFormat::Int64)?;
        ctx.observe_property(14, "hwdec-current", MpvFormat::String)?;
        ctx.observe_property(15, "container-fps", MpvFormat::Double)?;
        ctx.observe_property(16, "video-codec", MpvFormat::String)?;
        ctx.observe_property(17, "video-params/pixelformat", MpvFormat::String)?;
        ctx.observe_property(18, "audio-params/channel-count", MpvFormat::Int64)?;
        ctx.observe_property(19, "track-list", MpvFormat::None)?;
        ctx.observe_property(20, "chapter-list", MpvFormat::None)?;
        ctx.observe_property(21, "sub-delay", MpvFormat::Double)?;

        let coords = Arc::new(Mutex::new(EngineCoordinators::new()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let loop_ctx = Arc::clone(&ctx);
        let loop_coords = Arc::clone(&coords);
        let loop_stop = Arc::clone(&stop_flag);

        let event_thread = thread::Builder::new()
            .name("cinemaflow-mpv-events".to_string())
            .spawn(move || run_event_loop(loop_ctx, loop_coords, loop_stop, app_handle))
            .map_err(|e| MpvError::ApiError {
                code: -1,
                message: format!("Failed to spawn mpv event loop thread: {e}"),
            })?;

        Ok(Self {
            ctx,
            coords,
            stop_flag,
            ffmpeg_security,
            event_thread: Some(event_thread),
        })
    }

    pub fn ffmpeg_security(&self) -> FfmpegSecurityStatus {
        self.ffmpeg_security.clone()
    }

    pub fn load_file(
        &self,
        canonical_path: &str,
        resume_pos_sec: Option<f64>,
        resume_speed: Option<f64>,
    ) -> Result<EngineTelemetry, MpvError> {
        let telemetry = {
            let Ok(mut coords) = self.coords.lock() else {
                return Err(MpvError::ApiError {
                    code: -1,
                    message: "Engine coordinator lock poisoned".to_string(),
                });
            };
            coords.hw_monitor.reset_for_new_file();
            let _ = coords.silence.reset();
            if let Some(speed) = resume_speed {
                coords.silence.set_user_speed(speed);
            }
            coords.telemetry()
        };

        switch_file_zero_flash(&self.ctx, canonical_path, resume_pos_sec, resume_speed)?;
        Ok(telemetry)
    }

    pub fn set_pause(&self, paused: bool) -> Result<(), MpvError> {
        self.ctx
            .set_property_string("pause", if paused { "yes" } else { "no" })
    }

    pub fn seek_absolute(&self, position_sec: f64) -> Result<(), MpvError> {
        let target = position_sec.max(0.0);
        self.ctx
            .command(&["seek", &format!("{target:.3}"), "absolute", "exact"])
    }

    pub fn seek_relative(&self, offset_sec: f64) -> Result<(), MpvError> {
        self.ctx
            .command(&["seek", &format!("{offset_sec:.3}"), "relative"])
    }

    pub fn set_speed(&self, speed: f64) -> Result<f64, MpvError> {
        let clamped = speed.clamp(MIN_SPEED, MAX_SPEED);
        if let Ok(mut coords) = self.coords.lock() {
            coords.silence.set_user_speed(clamped);
            if !coords.silence.is_skipping() {
                self.ctx
                    .set_property_string("speed", &format!("{clamped:.3}"))?;
            }
        } else {
            self.ctx
                .set_property_string("speed", &format!("{clamped:.3}"))?;
        }
        Ok(clamped)
    }

    pub fn set_volume(&self, volume: f64) -> Result<f64, MpvError> {
        let clamped = volume.clamp(0.0, MAX_VOLUME);
        self.ctx
            .set_property_string("volume", &format!("{clamped:.1}"))?;
        Ok(clamped)
    }

    pub fn set_mute(&self, muted: bool) -> Result<(), MpvError> {
        self.ctx
            .set_property_string("mute", if muted { "yes" } else { "no" })
    }

    pub fn set_subtitle_track(&self, track_id: Option<i64>) -> Result<(), MpvError> {
        let val = track_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "no".to_string());
        self.ctx.set_property_string("sid", &val)
    }

    pub fn set_secondary_subtitle_track(&self, track_id: Option<i64>) -> Result<(), MpvError> {
        let val = track_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "no".to_string());
        self.ctx.set_property_string("secondary-sid", &val)
    }

    pub fn set_audio_track(&self, track_id: i64) -> Result<(), MpvError> {
        self.ctx.set_property_string("aid", &track_id.to_string())
    }

    pub fn set_subtitle_delay(&self, delay_sec: f64) -> Result<f64, MpvError> {
        let clamped = delay_sec.clamp(-60.0, 60.0);
        self.ctx
            .set_property_string("sub-delay", &format!("{clamped:.3}"))?;
        Ok(clamped)
    }

    pub fn set_voice_clarity(&self, enabled: bool) -> Result<EngineTelemetry, MpvError> {
        let (cfg, telemetry) = {
            let Ok(mut coords) = self.coords.lock() else {
                return Err(MpvError::ApiError {
                    code: -1,
                    message: "Engine coordinator lock poisoned".to_string(),
                });
            };
            coords.audio_cfg.voice_clarity = enabled;
            (coords.audio_cfg, coords.telemetry())
        };
        apply_audio_filter_chain(&self.ctx, cfg)?;
        Ok(telemetry)
    }

    pub fn set_silence_skip(
        &self,
        enabled: bool,
        skip_speed: Option<f64>,
    ) -> Result<(EngineTelemetry, Option<f64>), MpvError> {
        let (cfg, speed_change, telemetry) = {
            let Ok(mut coords) = self.coords.lock() else {
                return Err(MpvError::ApiError {
                    code: -1,
                    message: "Engine coordinator lock poisoned".to_string(),
                });
            };
            let mut target_speed = None;
            if let Some(spd) = skip_speed {
                if let Some(updated) = coords.silence.set_skip_speed(spd) {
                    target_speed = Some(updated);
                }
            }
            if let Some(restored) = coords.silence.set_enabled(enabled) {
                target_speed = Some(restored);
            }
            coords.audio_cfg.silence_detect = enabled;
            (coords.audio_cfg, target_speed, coords.telemetry())
        };

        apply_audio_filter_chain(&self.ctx, cfg)?;
        if let Some(speed) = speed_change {
            let _ = self
                .ctx
                .set_property_string("speed", &format!("{speed:.3}"));
        }
        Ok((telemetry, speed_change))
    }

    pub fn telemetry(&self) -> EngineTelemetry {
        self.coords
            .lock()
            .map(|c| c.telemetry())
            .unwrap_or_default()
    }

    pub fn shutdown(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let _ = self.ctx.command(&["quit"]);
        if let Some(handle) = self.event_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MpvController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_event_loop(
    ctx: Arc<MpvContext>,
    coords: Arc<Mutex<EngineCoordinators>>,
    stop_flag: Arc<AtomicBool>,
    app_handle: AppHandle,
) {
    let mut last_pos_emit = Instant::now() - Duration::from_secs(1);
    let mut last_progress_save = Instant::now();
    let mut last_telemetry_emit = Instant::now() - Duration::from_secs(1);

    while !stop_flag.load(Ordering::SeqCst) {
        let (silence_enabled, now_ms) = coords
            .lock()
            .map(|c| (c.silence.enabled(), c.elapsed_ms()))
            .unwrap_or((false, 0));

        // Poll faster while silence skip is active so 120ms speech-onset restore stays crisp.
        let timeout = if silence_enabled { 0.04 } else { 0.25 };
        let ev = ctx.wait_event(timeout);

        // Advance pending silence/speech hysteresis timers on every wake.
        if silence_enabled {
            let tick_transition = coords
                .lock()
                .ok()
                .and_then(|mut c| {
                    let speed = c.silence.tick(now_ms)?;
                    Some((speed, c.telemetry()))
                });
            if let Some((speed, tel)) = tick_transition {
                let _ = ctx.set_property_string("speed", &format!("{speed:.3}"));
                emit_telemetry(&app_handle, tel);
            }
        }

        match ev {
            MpvEvent::None => continue,
            MpvEvent::Shutdown => break,
            MpvEvent::LogMessage { prefix, text, .. } => {
                if prefix.contains("lavfi") || text.contains("silencedetect") || text.contains("silence_") {
                    if let Some(sig) = parse_silencedetect_line(&text) {
                        let transition = coords.lock().ok().and_then(|mut c| {
                            let ms = c.elapsed_ms();
                            let speed = c.silence.observe_log_event(sig, ms)?;
                            Some((speed, c.telemetry()))
                        });
                        if let Some((speed, tel)) = transition {
                            let _ = ctx.set_property_string("speed", &format!("{speed:.3}"));
                            emit_telemetry(&app_handle, tel);
                        }
                    }
                }
            }
            MpvEvent::PropertyChange { name, value } => {
                let Some(state) = app_handle.try_state::<AppState>() else {
                    continue;
                };

                if name == "track-list" {
                    refresh_tracks(&ctx, &state, &app_handle);
                    continue;
                }
                if name == "chapter-list" {
                    refresh_chapters(&ctx, &state, &app_handle);
                    continue;
                }

                // Engine telemetry & adaptive hardware decode fallback properties.
                match (name.as_str(), &value) {
                    ("frame-drop-count", MpvPropertyValue::Int64(drops)) => {
                        let speed = state.snapshot_playback().speed;
                        handle_drop_update(&ctx, &coords, &app_handle, true, *drops, speed, &mut last_telemetry_emit);
                        continue;
                    }
                    ("decoder-frame-drop-count", MpvPropertyValue::Int64(drops)) => {
                        let speed = state.snapshot_playback().speed;
                        handle_drop_update(&ctx, &coords, &app_handle, false, *drops, speed, &mut last_telemetry_emit);
                        continue;
                    }
                    ("hwdec-current", MpvPropertyValue::String(hw)) => {
                        let decision = coords.lock().ok().and_then(|mut c| {
                            let fb = c.hw_monitor.set_hwdec_current(Some(hw.clone()));
                            Some((fb, c.telemetry()))
                        });
                        if let Some((fb, tel)) = decision {
                            if fb.is_some() {
                                let _ = apply_software_decode_fallback(&ctx);
                            }
                            emit_telemetry(&app_handle, tel);
                        }
                        continue;
                    }
                    ("container-fps", MpvPropertyValue::Double(fps)) => {
                        if let Ok(mut c) = coords.lock() {
                            c.hw_monitor.set_container_fps(*fps);
                        }
                        continue;
                    }
                    ("video-codec", MpvPropertyValue::String(codec)) => {
                        if let Ok(mut c) = coords.lock() {
                            c.hw_monitor.set_video_codec(codec.clone());
                        }
                        continue;
                    }
                    ("video-params/pixelformat", MpvPropertyValue::String(fmt)) => {
                        if let Ok(mut c) = coords.lock() {
                            c.hw_monitor.set_pixel_format(fmt.clone());
                        }
                        continue;
                    }
                    ("audio-params/channel-count", MpvPropertyValue::Int64(ch)) => {
                        let maybe_reapply = coords.lock().ok().and_then(|mut c| {
                            let next = (*ch).max(1);
                            if c.audio_cfg.channels == next {
                                return None;
                            }
                            c.audio_cfg.channels = next;
                            Some((c.audio_cfg, c.telemetry()))
                        });
                        if let Some((cfg, tel)) = maybe_reapply {
                            if cfg.voice_clarity {
                                let _ = apply_audio_filter_chain(&ctx, cfg);
                            }
                            emit_telemetry(&app_handle, tel);
                        }
                        continue;
                    }
                    _ => {}
                }

                let mut should_emit = false;
                let mut should_save = false;
                let snapshot = {
                    let Ok(mut pb) = state.playback.lock() else {
                        continue;
                    };
                    match (name.as_str(), value) {
                        ("pause", MpvPropertyValue::Flag(paused)) => {
                            let is_playing = !paused;
                            if pb.is_playing != is_playing {
                                pb.is_playing = is_playing;
                                should_emit = true;
                                if paused {
                                    should_save = true;
                                }
                            }
                        }
                        ("time-pos", MpvPropertyValue::Double(pos)) => {
                            pb.position_sec = pos.max(0.0);
                            if last_pos_emit.elapsed() >= Duration::from_millis(100) {
                                last_pos_emit = Instant::now();
                                should_emit = true;
                            }
                            if pb.is_playing
                                && last_progress_save.elapsed() >= Duration::from_secs(5)
                            {
                                last_progress_save = Instant::now();
                                should_save = true;
                            }
                        }
                        ("duration", MpvPropertyValue::Double(dur)) => {
                            pb.duration_sec = dur.max(0.0);
                            should_emit = true;
                        }
                        ("speed", MpvPropertyValue::Double(spd)) => {
                            pb.speed = spd;
                            should_emit = true;
                        }
                        ("volume", MpvPropertyValue::Double(vol)) => {
                            pb.volume = vol;
                            should_emit = true;
                        }
                        ("mute", MpvPropertyValue::Flag(muted)) => {
                            pb.muted = muted;
                            should_emit = true;
                        }
                        ("sid", MpvPropertyValue::Int64(sid)) => {
                            pb.subtitle_track = Some(sid);
                            should_emit = true;
                        }
                        ("sid", MpvPropertyValue::None) => {
                            pb.subtitle_track = None;
                            should_emit = true;
                        }
                        ("secondary-sid", MpvPropertyValue::Int64(sid)) => {
                            pb.secondary_subtitle_track = Some(sid);
                            should_emit = true;
                        }
                        ("secondary-sid", MpvPropertyValue::None) => {
                            pb.secondary_subtitle_track = None;
                            should_emit = true;
                        }
                        ("aid", MpvPropertyValue::Int64(aid)) => {
                            pb.audio_track = Some(aid);
                            should_emit = true;
                        }
                        ("aid", MpvPropertyValue::None) => {
                            pb.audio_track = None;
                            should_emit = true;
                        }
                        ("sub-delay", MpvPropertyValue::Double(delay)) => {
                            pb.sub_delay_sec = delay;
                            should_emit = true;
                        }
                        ("eof-reached", MpvPropertyValue::Flag(eof)) => {
                            pb.eof_reached = eof;
                            if eof {
                                pb.is_playing = false;
                                should_save = true;
                            }
                            should_emit = true;
                        }
                        ("media-title", MpvPropertyValue::String(title)) => {
                            if !title.is_empty() {
                                pb.title = Some(title);
                                should_emit = true;
                            }
                        }
                        _ => {}
                    }
                    pb.clone()
                };

                if should_emit {
                    let _ = app_handle.emit(EVENT_PLAYER_STATE, &snapshot);
                }
                if should_save {
                    persist_snapshot(&state, &snapshot);
                }
            }
            MpvEvent::VideoReconfig => {
                if let Ok(mut c) = coords.lock() {
                    c.hw_monitor.mark_video_reconfig();
                }
                if let Some(state) = app_handle.try_state::<AppState>() {
                    refresh_tracks(&ctx, &state, &app_handle);
                }
            }
            MpvEvent::AudioReconfig => {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    refresh_tracks(&ctx, &state, &app_handle);
                }
            }
            MpvEvent::FileLoaded => {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    refresh_chapters(&ctx, &state, &app_handle);
                    refresh_tracks(&ctx, &state, &app_handle);
                    let snapshot = state.snapshot_playback();
                    let _ = app_handle.emit(EVENT_PLAYER_STATE, &snapshot);
                }
            }
            MpvEvent::PlaybackRestart => {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let snapshot = state.snapshot_playback();
                    let _ = app_handle.emit(EVENT_PLAYER_STATE, &snapshot);
                }
            }
            MpvEvent::EndFile { .. } => {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    let snapshot = state.snapshot_playback();
                    persist_snapshot(&state, &snapshot);
                    let _ = app_handle.emit(EVENT_PLAYER_STATE, &snapshot);
                }
            }
            _ => {}
        }
    }
}

fn handle_drop_update(
    ctx: &MpvContext,
    coords: &Arc<Mutex<EngineCoordinators>>,
    app_handle: &AppHandle,
    is_vo: bool,
    drops: i64,
    speed: f64,
    last_emit: &mut Instant,
) {
    let now = Instant::now();
    let result = coords.lock().ok().map(|mut c| {
        let fb = if is_vo {
            c.hw_monitor.set_vo_drops(drops, speed, now)
        } else {
            c.hw_monitor.set_decoder_drops(drops, speed, now)
        };
        (fb, c.telemetry())
    });

    if let Some((fb, tel)) = result {
        if fb.is_some() {
            let _ = apply_software_decode_fallback(ctx);
            *last_emit = now;
            emit_telemetry(app_handle, tel);
        } else if last_emit.elapsed() >= Duration::from_secs(1) {
            *last_emit = now;
            emit_telemetry(app_handle, tel);
        }
    }
}

fn emit_telemetry(app_handle: &AppHandle, telemetry: EngineTelemetry) {
    if let Some(state) = app_handle.try_state::<AppState>() {
        if let Ok(mut slot) = state.telemetry.lock() {
            *slot = telemetry.clone();
        }
    }
    let _ = app_handle.emit(EVENT_ENGINE_TELEMETRY, &telemetry);
}

fn refresh_chapters(ctx: &MpvContext, state: &AppState, app_handle: &AppHandle) {
    let chapters = ctx
        .get_property_string("chapter-list")
        .ok()
        .flatten()
        .map(|json| parse_chapter_list_json(&json))
        .unwrap_or_default();
    if let Ok(mut slot) = state.chapters.lock() {
        *slot = chapters.clone();
    }
    let _ = app_handle.emit(EVENT_CHAPTERS_UPDATED, &chapters);
}

fn refresh_tracks(ctx: &MpvContext, state: &AppState, app_handle: &AppHandle) {
    let tracks = ctx
        .get_property_string("track-list")
        .ok()
        .flatten()
        .map(|json| parse_track_list_json(&json))
        .unwrap_or_default();
    if let Ok(mut slot) = state.tracks.lock() {
        *slot = tracks.clone();
    }
    let _ = app_handle.emit(EVENT_TRACKS_UPDATED, &tracks);
}

pub fn persist_snapshot(state: &AppState, pb: &crate::state::PlaybackState) {
    let (Some(db), Some(hash), Some(file_path)) = (&state.db, &pb.path_hash, &pb.loaded_file) else {
        return;
    };
    let title = pb
        .title
        .clone()
        .unwrap_or_else(|| file_name_from_path(file_path));
    let entry = WatchHistoryEntry {
        path_hash: hash.clone(),
        file_path: file_path.clone(),
        title,
        last_pos_sec: pb.position_sec.max(0.0),
        duration_sec: pb.duration_sec.max(0.0),
        last_speed: pb.speed.clamp(MIN_SPEED, MAX_SPEED),
        subtitle_track: pb.subtitle_track,
        audio_track: pb.audio_track,
        updated_at: unix_timestamp_secs(),
    };
    let _ = db.upsert_progress(&entry);
}

pub fn file_name_from_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}
