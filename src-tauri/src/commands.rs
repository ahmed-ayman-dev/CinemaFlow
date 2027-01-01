use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, Emitter, State};

use crate::db::{compute_path_hash, unix_timestamp_secs, BookmarkEntry, WatchHistoryEntry};
use crate::mpv::audio::MAX_VOLUME;
use crate::mpv::engine::{EngineTelemetry, MAX_SPEED, MIN_SPEED};
use crate::mpv::player::{
    file_name_from_path, persist_snapshot, EVENT_ENGINE_TELEMETRY, EVENT_PLAYER_STATE,
};
use crate::mpv::tracks::{ChapterInfo, TrackInfo};
use crate::playlist::{parse_m3u_file, ParsedPlaylist};
use crate::state::{AppState, DiagnosticReport, PlaybackState};
use crate::thumbnails::{ThumbnailReadyPayload, EVENT_THUMBNAIL_READY};

const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "webm", "m4v", "wmv", "flv", "ts", "m2ts", "mpg", "mpeg", "ogv",
    "3gp", "mp3", "flac", "wav", "opus",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistItem {
    pub file_path: String,
    pub path_hash: String,
    pub title: String,
    pub last_pos_sec: f64,
    pub duration_sec: f64,
    pub last_speed: f64,
}

/// Reject remote HTTP/HTTPS URLs and UNC network paths inside local playlists/folder scans.
pub fn is_blocked_playlist_entry(raw: &str) -> bool {
    let trimmed = raw.trim().trim_matches('"');
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return true;
    }
    if trimmed.starts_with(r"\\") && !trimmed.starts_with(r"\\?\") {
        return true;
    }
    if trimmed.starts_with(r"\\?\UNC\") || trimmed.starts_with("//") {
        return true;
    }
    false
}

fn is_supported_media_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

/// Canonicalize a user-provided file path, ensure it exists and is a regular file,
/// and return a clean UTF-8 path suitable for `libmpv`.
pub fn canonicalize_media_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("File path is empty.".to_string());
    }

    let candidate = Path::new(trimmed);
    let canonical = std::fs::canonicalize(candidate).map_err(|e| {
        format!("File could not be resolved or does not exist ('{trimmed}'): {e}")
    })?;

    if !canonical.exists() {
        return Err(format!("File does not exist: '{}'", canonical.display()));
    }
    if !canonical.is_file() {
        return Err(format!(
            "Path points to a directory, not a media file: '{}'",
            canonical.display()
        ));
    }

    let utf8 = canonical
        .to_str()
        .ok_or_else(|| "File path contains invalid UTF-8 characters.".to_string())?;

    // Strip Windows verbatim prefix (`\\?\C:\...` -> `C:\...`, `\\?\UNC\...` -> `\\...`)
    // so libmpv/FFmpeg subtitle probing and display titles work reliably.
    let clean = if let Some(rest) = utf8.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = utf8.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        utf8.to_string()
    };

    Ok(clean)
}

#[tauri::command]
pub fn open_file(
    path: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    let canonical = canonicalize_media_path(&path)?;
    let path_hash = compute_path_hash(&canonical);
    let title = file_name_from_path(&canonical);

    let history = state
        .db
        .as_ref()
        .and_then(|db| db.get_history_entry(&path_hash).ok().flatten());

    let resume_pos = history.as_ref().and_then(|h| {
        if h.duration_sec > 0.0 && h.last_pos_sec >= (h.duration_sec - 5.0).max(0.0) {
            None
        } else {
            Some(h.last_pos_sec)
        }
    });
    let resume_speed = history.as_ref().map(|h| h.last_speed);

    let mpv_guard = state
        .mpv
        .lock()
        .map_err(|_| "Player controller lock poisoned".to_string())?;
    let controller = mpv_guard.as_ref().ok_or_else(|| {
        let diag = state.snapshot_diagnostics();
        diag.mpv
            .error_message
            .unwrap_or_else(|| "libmpv-2.dll is not loaded.".to_string())
    })?;

    let telemetry = controller
        .load_file(&canonical, resume_pos, resume_speed)
        .map_err(|e| format!("Failed to open '{title}': {e}"))?;
    drop(mpv_guard);

    if let Ok(mut slot) = state.telemetry.lock() {
        *slot = telemetry.clone();
    }
    let _ = app.emit(EVENT_ENGINE_TELEMETRY, &telemetry);

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.loaded_file = Some(canonical.clone());
        pb.path_hash = Some(path_hash.clone());
        pb.title = Some(title.clone());
        pb.is_playing = true;
        pb.eof_reached = false;
        pb.position_sec = resume_pos.unwrap_or(0.0);
        pb.duration_sec = history.as_ref().map(|h| h.duration_sec).unwrap_or(0.0);
        pb.speed = resume_speed.unwrap_or(1.0);
        pb.subtitle_track = history.as_ref().and_then(|h| h.subtitle_track);
        pb.audio_track = history.as_ref().and_then(|h| h.audio_track);
        pb.clone()
    };

    if let Some(db) = &state.db {
        let _ = db.upsert_progress(&WatchHistoryEntry {
            path_hash,
            file_path: canonical,
            title,
            last_pos_sec: snapshot.position_sec,
            duration_sec: snapshot.duration_sec,
            last_speed: snapshot.speed,
            subtitle_track: snapshot.subtitle_track,
            audio_track: snapshot.audio_track,
            updated_at: unix_timestamp_secs(),
        });
    }

    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn play_pause(state: State<'_, AppState>, app: AppHandle) -> Result<PlaybackState, String> {
    let currently_playing = state.snapshot_playback().is_playing;
    let target_paused = currently_playing;

    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_pause(target_paused)
            .map_err(|e| format!("Failed to toggle playback: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.is_playing = !target_paused;
        pb.clone()
    };

    if target_paused {
        persist_snapshot(&state, &snapshot);
    }
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn seek_absolute(
    position_sec: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    if !position_sec.is_finite() {
        return Err("Seek position must be a finite number.".to_string());
    }

    let duration = state.snapshot_playback().duration_sec;
    let target = if duration > 0.0 {
        position_sec.clamp(0.0, duration)
    } else {
        position_sec.max(0.0)
    };

    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .seek_absolute(target)
            .map_err(|e| format!("Failed to seek: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.position_sec = target;
        pb.clone()
    };

    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn seek_relative(
    offset_sec: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    if !offset_sec.is_finite() {
        return Err("Seek offset must be a finite number.".to_string());
    }

    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .seek_relative(offset_sec)
            .map_err(|e| format!("Failed to seek relatively: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        let next = pb.position_sec + offset_sec;
        pb.position_sec = if pb.duration_sec > 0.0 {
            next.clamp(0.0, pb.duration_sec)
        } else {
            next.max(0.0)
        };
        pb.clone()
    };

    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_speed(
    speed: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    if !speed.is_finite() {
        return Err("Playback speed must be a finite number.".to_string());
    }
    let clamped = speed.clamp(MIN_SPEED, MAX_SPEED);

    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_speed(clamped)
            .map_err(|e| format!("Failed to set playback speed: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.speed = clamped;
        pb.clone()
    };

    persist_snapshot(&state, &snapshot);
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_volume(
    volume: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    if !volume.is_finite() {
        return Err("Volume must be a finite number.".to_string());
    }
    let clamped = volume.clamp(0.0, MAX_VOLUME);

    if let Ok(guard) = state.mpv.lock() {
        if let Some(controller) = guard.as_ref() {
            controller
                .set_volume(clamped)
                .map_err(|e| format!("Failed to set volume: {e}"))?;
        }
    }

    if let Some(db) = &state.db {
        let _ = db.set_setting("volume", &format!("{clamped:.1}"));
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.volume = clamped;
        pb.clone()
    };

    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn toggle_mute(state: State<'_, AppState>, app: AppHandle) -> Result<PlaybackState, String> {
    let target_muted = !state.snapshot_playback().muted;

    if let Ok(guard) = state.mpv.lock() {
        if let Some(controller) = guard.as_ref() {
            controller
                .set_mute(target_muted)
                .map_err(|e| format!("Failed to toggle mute: {e}"))?;
        }
    }

    if let Some(db) = &state.db {
        let _ = db.set_setting("muted", if target_muted { "true" } else { "false" });
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.muted = target_muted;
        pb.clone()
    };

    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_playback_state(state: State<'_, AppState>) -> PlaybackState {
    state.snapshot_playback()
}

#[tauri::command]
pub fn get_diagnostics(state: State<'_, AppState>) -> DiagnosticReport {
    state.snapshot_diagnostics()
}

#[tauri::command]
pub fn save_progress(
    position_sec: Option<f64>,
    duration_sec: Option<f64>,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        if let Some(pos) = position_sec.filter(|v| v.is_finite()) {
            pb.position_sec = pos.max(0.0);
        }
        if let Some(dur) = duration_sec.filter(|v| v.is_finite()) {
            pb.duration_sec = dur.max(0.0);
        }
        pb.clone()
    };

    if snapshot.loaded_file.is_none() {
        return Ok(false);
    }

    persist_snapshot(&state, &snapshot);
    Ok(true)
}

#[tauri::command]
pub fn get_history(
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<WatchHistoryEntry>, String> {
    let Some(db) = &state.db else {
        return Ok(Vec::new());
    };
    db.get_history(limit.unwrap_or(50))
        .map_err(|e| format!("Failed to read watch history: {e}"))
}

#[tauri::command]
pub fn get_telemetry(state: State<'_, AppState>) -> EngineTelemetry {
    state.snapshot_telemetry()
}

#[tauri::command]
pub fn set_voice_clarity(
    enabled: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<EngineTelemetry, String> {
    let guard = state
        .mpv
        .lock()
        .map_err(|_| "Player controller lock poisoned".to_string())?;
    let controller = guard
        .as_ref()
        .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
    let telemetry = controller
        .set_voice_clarity(enabled)
        .map_err(|e| format!("Failed to toggle Voice Clarity: {e}"))?;
    drop(guard);

    if let Ok(mut slot) = state.telemetry.lock() {
        *slot = telemetry.clone();
    }
    let _ = app.emit(EVENT_ENGINE_TELEMETRY, &telemetry);
    Ok(telemetry)
}

#[tauri::command]
pub fn set_silence_skip(
    enabled: bool,
    skip_speed: Option<f64>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<EngineTelemetry, String> {
    if let Some(spd) = skip_speed {
        if !spd.is_finite() {
            return Err("Silence skip speed must be a finite number.".to_string());
        }
    }

    let guard = state
        .mpv
        .lock()
        .map_err(|_| "Player controller lock poisoned".to_string())?;
    let controller = guard
        .as_ref()
        .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
    let (telemetry, restored_speed) = controller
        .set_silence_skip(enabled, skip_speed)
        .map_err(|e| format!("Failed to toggle Silence Skip: {e}"))?;
    drop(guard);

    if let Ok(mut slot) = state.telemetry.lock() {
        *slot = telemetry.clone();
    }
    let _ = app.emit(EVENT_ENGINE_TELEMETRY, &telemetry);

    if let Some(speed) = restored_speed {
        if let Ok(mut pb) = state.playback.lock() {
            pb.speed = speed;
            let _ = app.emit(EVENT_PLAYER_STATE, &*pb);
        }
    }
    Ok(telemetry)
}

#[tauri::command]
pub fn get_chapters(state: State<'_, AppState>) -> Vec<ChapterInfo> {
    state.snapshot_chapters()
}

#[tauri::command]
pub fn get_tracks(state: State<'_, AppState>) -> Vec<TrackInfo> {
    state.snapshot_tracks()
}

#[tauri::command]
pub fn set_subtitle_track(
    track_id: Option<i64>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_subtitle_track(track_id)
            .map_err(|e| format!("Failed to set subtitle track: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.subtitle_track = track_id;
        pb.clone()
    };
    persist_snapshot(&state, &snapshot);
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_secondary_subtitle_track(
    track_id: Option<i64>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_secondary_subtitle_track(track_id)
            .map_err(|e| format!("Failed to set secondary subtitle track: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.secondary_subtitle_track = track_id;
        pb.clone()
    };
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn set_audio_track(
    track_id: i64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_audio_track(track_id)
            .map_err(|e| format!("Failed to set audio track: {e}"))?;
    }

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.audio_track = Some(track_id);
        pb.clone()
    };
    persist_snapshot(&state, &snapshot);
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn request_thumbnail(
    timestamp_sec: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Option<ThumbnailReadyPayload>, String> {
    if !timestamp_sec.is_finite() {
        return Err("Timestamp must be finite.".to_string());
    }
    let pb = state.snapshot_playback();
    let (Some(file_path), Some(path_hash)) = (pb.loaded_file, pb.path_hash) else {
        return Ok(None);
    };
    let guard = state
        .thumbnailer
        .lock()
        .map_err(|_| "Thumbnail service lock poisoned".to_string())?;
    let Some(service) = guard.as_ref() else {
        return Ok(None);
    };

    let (_gen, immediate) = service.request(file_path, path_hash, timestamp_sec);
    if let Some(ref payload) = immediate {
        let _ = app.emit(EVENT_THUMBNAIL_READY, payload);
    }
    Ok(immediate)
}

#[tauri::command]
pub fn cancel_thumbnail(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(guard) = state.thumbnailer.lock() {
        if let Some(service) = guard.as_ref() {
            service.cancel_pending();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn get_setting(key: String, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(db) = &state.db else {
        return Ok(None);
    };
    db.get_setting(&key)
        .map_err(|e| format!("Failed to read setting '{key}': {e}"))
}

#[tauri::command]
pub fn set_setting(
    key: String,
    value: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let Some(db) = &state.db else {
        return Ok(());
    };
    db.set_setting(&key, &value)
        .map_err(|e| format!("Failed to persist setting '{key}': {e}"))
}

#[tauri::command]
pub fn list_bookmarks(
    path_hash: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<BookmarkEntry>, String> {
    let Some(db) = &state.db else {
        return Ok(Vec::new());
    };
    let target = path_hash.or_else(|| state.snapshot_playback().path_hash);
    let Some(hash) = target else {
        return Ok(Vec::new());
    };
    db.list_bookmarks(&hash)
        .map_err(|e| format!("Failed to list bookmarks: {e}"))
}

#[tauri::command]
pub fn add_bookmark(
    timestamp_sec: Option<f64>,
    label: String,
    state: State<'_, AppState>,
) -> Result<BookmarkEntry, String> {
    let Some(db) = &state.db else {
        return Err("SQLite database is unavailable.".to_string());
    };
    let pb = state.snapshot_playback();
    let Some(hash) = pb.path_hash.clone() else {
        return Err("No media file is currently loaded.".to_string());
    };
    let ts = timestamp_sec
        .filter(|v| v.is_finite())
        .unwrap_or(pb.position_sec)
        .max(0.0);

    // Ensure parent watch_history row exists for the foreign key constraint.
    if db.get_history_entry(&hash).ok().flatten().is_none() {
        if let Some(ref file_path) = pb.loaded_file {
            let title = pb
                .title
                .clone()
                .unwrap_or_else(|| file_name_from_path(file_path));
            let _ = db.upsert_progress(&WatchHistoryEntry {
                path_hash: hash.clone(),
                file_path: file_path.clone(),
                title,
                last_pos_sec: pb.position_sec.max(0.0),
                duration_sec: pb.duration_sec.max(0.0),
                last_speed: pb.speed.clamp(MIN_SPEED, MAX_SPEED),
                subtitle_track: pb.subtitle_track,
                audio_track: pb.audio_track,
                updated_at: unix_timestamp_secs(),
            });
        }
    }

    let trimmed = label.trim();
    db.add_bookmark(&hash, ts, trimmed)
        .map_err(|e| format!("Failed to add bookmark: {e}"))
}

#[tauri::command]
pub fn delete_bookmark(id: i64, state: State<'_, AppState>) -> Result<bool, String> {
    let Some(db) = &state.db else {
        return Ok(false);
    };
    db.delete_bookmark(id)
        .map_err(|e| format!("Failed to delete bookmark: {e}"))
}

#[tauri::command]
pub fn delete_history_entry(path_hash: String, state: State<'_, AppState>) -> Result<bool, String> {
    let Some(db) = &state.db else {
        return Ok(false);
    };
    db.delete_history_entry(&path_hash)
        .map_err(|e| format!("Failed to delete history entry: {e}"))
}

#[tauri::command]
pub fn set_subtitle_delay(
    delay_sec: f64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<PlaybackState, String> {
    if !delay_sec.is_finite() {
        return Err("Subtitle delay must be a finite number.".to_string());
    }
    let applied = {
        let guard = state
            .mpv
            .lock()
            .map_err(|_| "Player controller lock poisoned".to_string())?;
        let controller = guard
            .as_ref()
            .ok_or_else(|| "libmpv-2.dll is not loaded.".to_string())?;
        controller
            .set_subtitle_delay(delay_sec)
            .map_err(|e| format!("Failed to set subtitle delay: {e}"))?
    };

    let snapshot = {
        let mut pb = state
            .playback
            .lock()
            .map_err(|_| "Playback state lock poisoned".to_string())?;
        pb.sub_delay_sec = applied;
        pb.clone()
    };
    let _ = app.emit(EVENT_PLAYER_STATE, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn list_folder_media(
    path: String,
    state: State<'_, AppState>,
) -> Result<Vec<PlaylistItem>, String> {
    if is_blocked_playlist_entry(&path) {
        return Err("Remote URLs and UNC network paths are blocked in local playlists.".to_string());
    }
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let canonical = std::fs::canonicalize(Path::new(trimmed))
        .map_err(|e| format!("Failed to access path '{trimmed}': {e}"))?;
    let dir = if canonical.is_dir() {
        canonical
    } else if let Some(parent) = canonical.parent() {
        parent.to_path_buf()
    } else {
        return Ok(Vec::new());
    };

    let read_dir = std::fs::read_dir(&dir)
        .map_err(|e| format!("Failed to read directory '{}': {e}", dir.display()))?;

    let mut items = Vec::new();
    for entry in read_dir.flatten() {
        let entry_path = entry.path();
        if !is_supported_media_file(&entry_path) {
            continue;
        }
        let Ok(raw_utf8) = entry_path.into_os_string().into_string() else {
            continue;
        };
        let clean = if let Some(rest) = raw_utf8.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{rest}")
        } else if let Some(rest) = raw_utf8.strip_prefix(r"\\?\") {
            rest.to_string()
        } else {
            raw_utf8
        };
        if is_blocked_playlist_entry(&clean) {
            continue;
        }
        let path_hash = compute_path_hash(&clean);
        let title = file_name_from_path(&clean);
        let hist = state
            .db
            .as_ref()
            .and_then(|db| db.get_history_entry(&path_hash).ok().flatten());
        items.push(PlaylistItem {
            file_path: clean,
            path_hash,
            title,
            last_pos_sec: hist.as_ref().map(|h| h.last_pos_sec).unwrap_or(0.0),
            duration_sec: hist.as_ref().map(|h| h.duration_sec).unwrap_or(0.0),
            last_speed: hist.as_ref().map(|h| h.last_speed).unwrap_or(1.0),
        });
    }

    items.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(items)
}

#[tauri::command]
pub fn load_m3u_playlist(path: String) -> Result<ParsedPlaylist, String> {
    parse_m3u_file(Path::new(path.trim().trim_matches('"')), None)
}

#[tauri::command]
pub fn sync_video_host(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(host_guard) = state.video_host.lock() {
        if let Some(host) = host_guard.as_ref() {
            host.sync_to_overlay()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn canonicalize_valid_file_and_strips_verbatim_prefix() {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("cinemaflow_path_test_{}_{id}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create dir");
        let file = dir.join("sample.mp4");
        std::fs::write(&file, b"demo").expect("write file");

        // Include relative `..` segment and quotes to verify cleanup + canonicalization.
        let nested = dir.join("subdir").join("..").join("sample.mp4");
        let quoted = format!("\"{}\"", nested.display());
        let resolved = canonicalize_media_path(&quoted).expect("canonicalize");

        assert!(!resolved.starts_with(r"\\?\"));
        assert!(resolved.ends_with("sample.mp4"));
        assert!(Path::new(&resolved).is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn canonicalize_rejects_empty_missing_and_directory() {
        assert!(canonicalize_media_path("   ").is_err());

        let missing = std::env::temp_dir().join("cinemaflow_definitely_missing_9999.mkv");
        assert!(canonicalize_media_path(&missing.display().to_string()).is_err());

        let dir = std::env::temp_dir();
        assert!(canonicalize_media_path(&dir.display().to_string()).is_err());
    }

    #[test]
    fn blocks_remote_urls_and_unc_entries_in_local_playlists() {
        assert!(is_blocked_playlist_entry("http://example.com/video.mp4"));
        assert!(is_blocked_playlist_entry("HTTPS://example.com/stream.m3u8"));
        assert!(is_blocked_playlist_entry(r"\\server\share\movie.mkv"));
        assert!(is_blocked_playlist_entry(r"\\?\UNC\server\share\movie.mkv"));
        assert!(!is_blocked_playlist_entry(r"C:\Videos\movie.mkv"));
        assert!(!is_blocked_playlist_entry(r"\\?\C:\Videos\movie.mkv"));
    }
}
