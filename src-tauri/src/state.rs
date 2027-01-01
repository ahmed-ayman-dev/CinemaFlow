use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};

use crate::db::Database;
use crate::mpv::audio::MAX_VOLUME;
use crate::mpv::engine::{EngineTelemetry, FfmpegSecurityStatus};
use crate::mpv::loader::MpvDiagnostic;
use crate::mpv::player::MpvController;
use crate::mpv::tracks::{ChapterInfo, TrackInfo};
use crate::mpv::window::VideoHostWindow;
use crate::platform::PlatformGuardsStatus;
use crate::thumbnails::ThumbnailService;

/// Live playback state synchronized between libmpv, Rust commands, and the React UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackState {
    pub mpv_ready: bool,
    pub loaded_file: Option<String>,
    pub path_hash: Option<String>,
    pub title: Option<String>,
    pub is_playing: bool,
    pub eof_reached: bool,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub speed: f64,
    pub volume: f64,
    pub muted: bool,
    pub subtitle_track: Option<i64>,
    pub secondary_subtitle_track: Option<i64>,
    pub audio_track: Option<i64>,
    pub sub_delay_sec: f64,
}

impl Default for PlaybackState {
    fn default() -> Self {
        Self {
            mpv_ready: false,
            loaded_file: None,
            path_hash: None,
            title: None,
            is_playing: false,
            eof_reached: false,
            position_sec: 0.0,
            duration_sec: 0.0,
            speed: 1.0,
            volume: 100.0,
            muted: false,
            subtitle_track: None,
            secondary_subtitle_track: None,
            audio_track: None,
            sub_delay_sec: 0.0,
        }
    }
}

/// Comprehensive startup diagnostics emitted via `diagnostics://status` and `get_diagnostics`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticReport {
    pub mpv: MpvDiagnostic,
    pub guards: PlatformGuardsStatus,
    pub child_hwnd: Option<isize>,
    pub child_hwnd_error: Option<String>,
    pub db_path: Option<String>,
    pub db_journal_mode: Option<String>,
    pub db_error: Option<String>,
    pub ffmpeg_security: Option<FfmpegSecurityStatus>,
    pub ready_for_playback: bool,
}

pub struct AppState {
    pub db: Option<Arc<Database>>,
    pub playback: Mutex<PlaybackState>,
    pub diagnostics: Mutex<DiagnosticReport>,
    pub telemetry: Mutex<EngineTelemetry>,
    pub chapters: Mutex<Vec<ChapterInfo>>,
    pub tracks: Mutex<Vec<TrackInfo>>,
    pub mpv: Mutex<Option<MpvController>>,
    pub video_host: Mutex<Option<VideoHostWindow>>,
    pub thumbnailer: Mutex<Option<ThumbnailService>>,
}

impl AppState {
    pub fn new(
        db: Option<Arc<Database>>,
        diagnostics: DiagnosticReport,
        initial_volume: f64,
        initial_muted: bool,
    ) -> Self {
        let playback = PlaybackState {
            mpv_ready: diagnostics.ready_for_playback,
            volume: initial_volume.clamp(0.0, MAX_VOLUME),
            muted: initial_muted,
            ..PlaybackState::default()
        };
        Self {
            db,
            playback: Mutex::new(playback),
            diagnostics: Mutex::new(diagnostics),
            telemetry: Mutex::new(EngineTelemetry::default()),
            chapters: Mutex::new(Vec::new()),
            tracks: Mutex::new(Vec::new()),
            mpv: Mutex::new(None),
            video_host: Mutex::new(None),
            thumbnailer: Mutex::new(None),
        }
    }

    pub fn snapshot_playback(&self) -> PlaybackState {
        self.playback
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn snapshot_diagnostics(&self) -> DiagnosticReport {
        self.diagnostics
            .lock()
            .map(|g| g.clone())
            .expect("diagnostics mutex poisoned")
    }

    pub fn snapshot_telemetry(&self) -> EngineTelemetry {
        self.telemetry
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn snapshot_chapters(&self) -> Vec<ChapterInfo> {
        self.chapters
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn snapshot_tracks(&self) -> Vec<TrackInfo> {
        self.tracks
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}
