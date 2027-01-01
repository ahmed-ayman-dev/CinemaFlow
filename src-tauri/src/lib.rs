pub mod commands;
pub mod db;
pub mod mpv;
pub mod platform;
pub mod playlist;
pub mod state;
pub mod thumbnails;

use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};

use db::Database;
use mpv::loader::{candidate_dll_paths, diagnose_and_load, MpvDiagnostic, MpvError};
use mpv::player::{persist_snapshot, MpvController};
use mpv::window::VideoHostWindow;
use platform::PlatformGuardsStatus;
use state::{AppState, DiagnosticReport};
use thumbnails::ThumbnailService;

pub const EVENT_DIAGNOSTICS_STATUS: &str = "diagnostics://status";

pub fn run(guards: PlatformGuardsStatus) {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let (db, db_path, db_journal_mode, db_error) = match Database::open_default() {
                Ok(db) => {
                    let path = db.path().display().to_string();
                    let mode = db.journal_mode().to_string();
                    (Some(Arc::new(db)), Some(path), Some(mode), None)
                }
                Err(err) => (None, None, None, Some(err.to_string())),
            };

            let initial_volume = db
                .as_ref()
                .and_then(|d| d.get_setting("volume").ok().flatten())
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(100.0);
            let initial_muted = db
                .as_ref()
                .and_then(|d| d.get_setting("muted").ok().flatten())
                .map(|s| s == "true")
                .unwrap_or(false);

            let resource_dir = app.path().resource_dir().ok();
            let candidates = candidate_dll_paths(resource_dir.as_deref());
            let (maybe_api, mut mpv_diag) = diagnose_and_load(&candidates);

            let main_window = app.get_webview_window("main");
            let (video_host, child_hwnd_error) = match main_window.as_ref() {
                Some(win) => match VideoHostWindow::attach(win) {
                    Ok(host) => (Some(host), None),
                    Err(err) => (None, Some(err)),
                },
                None => (None, Some("Main window handle was not found".to_string())),
            };

            let child_hwnd = video_host.as_ref().map(|h| h.hwnd());
            let thumb_mpv_api = maybe_api.as_ref().map(Arc::clone);

            let mpv_controller = match (maybe_api, video_host.as_ref()) {
                (Some(api), Some(host)) => {
                    let wid = host.wid_string();
                    match MpvController::start(
                        api,
                        &wid,
                        initial_volume,
                        initial_muted,
                        app.handle().clone(),
                    ) {
                        Ok(ctrl) => Some(ctrl),
                        Err(err) => {
                            mpv_diag = MpvDiagnostic::from_error(
                                mpv_diag.attempted_paths.clone(),
                                &err,
                            );
                            None
                        }
                    }
                }
                (Some(_), None) => {
                    let err = MpvError::ApiError {
                        code: -1,
                        message: "Win32 child HWND host is unavailable; skipping libmpv init"
                            .to_string(),
                    };
                    mpv_diag = MpvDiagnostic::from_error(mpv_diag.attempted_paths.clone(), &err);
                    None
                }
                _ => None,
            };

            let ffmpeg_security = mpv_controller.as_ref().map(|c| c.ffmpeg_security());

            let report = DiagnosticReport {
                ready_for_playback: mpv_controller.is_some() && child_hwnd.is_some(),
                mpv: mpv_diag,
                guards: guards.clone(),
                child_hwnd,
                child_hwnd_error,
                db_path,
                db_journal_mode,
                db_error,
                ffmpeg_security,
            };

            let thumbnailer = ThumbnailService::start(app.handle().clone(), thumb_mpv_api).ok();

            let app_state = AppState::new(db, report.clone(), initial_volume, initial_muted);
            if let Ok(mut slot) = app_state.mpv.lock() {
                *slot = mpv_controller;
            }
            if let Ok(mut host_slot) = app_state.video_host.lock() {
                *host_slot = video_host;
            }
            if let Ok(mut thumb_slot) = app_state.thumbnailer.lock() {
                *thumb_slot = thumbnailer;
            }

            app.manage(app_state);

            // Emit structured diagnostics event instead of panicking on missing/bad DLLs.
            let _ = app.emit(EVENT_DIAGNOSTICS_STATUS, &report);

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let Some(state) = window.try_state::<AppState>() else {
                return;
            };

            match event {
                // GUARD-04: Exact integer PhysicalSize coordinates prevent 1px bars & DPI drift.
                WindowEvent::Resized(size) => {
                    if let Ok(host_guard) = state.video_host.lock() {
                        if let Some(host) = host_guard.as_ref() {
                            let _ = host.sync_bounds(*size);
                        }
                    }
                }
                WindowEvent::Moved(_) | WindowEvent::Focused(_) => {
                    if let Ok(host_guard) = state.video_host.lock() {
                        if let Some(host) = host_guard.as_ref() {
                            let _ = host.sync_to_overlay();
                        }
                    }
                }
                WindowEvent::ScaleFactorChanged { new_inner_size, .. } => {
                    if let Ok(host_guard) = state.video_host.lock() {
                        if let Some(host) = host_guard.as_ref() {
                            let _ = host.sync_bounds(*new_inner_size);
                        }
                    }
                }
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                    let snapshot = state.snapshot_playback();
                    persist_snapshot(&state, &snapshot);
                    if let Ok(mut thumb_guard) = state.thumbnailer.lock() {
                        if let Some(mut svc) = thumb_guard.take() {
                            svc.shutdown();
                        }
                    }
                    if let Ok(mut mpv_guard) = state.mpv.lock() {
                        if let Some(mut ctrl) = mpv_guard.take() {
                            ctrl.shutdown();
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::open_file,
            commands::play_pause,
            commands::seek_absolute,
            commands::seek_relative,
            commands::set_speed,
            commands::set_volume,
            commands::toggle_mute,
            commands::get_playback_state,
            commands::get_diagnostics,
            commands::save_progress,
            commands::get_history,
            commands::get_telemetry,
            commands::set_voice_clarity,
            commands::set_silence_skip,
            commands::get_chapters,
            commands::get_tracks,
            commands::set_subtitle_track,
            commands::set_secondary_subtitle_track,
            commands::set_audio_track,
            commands::request_thumbnail,
            commands::cancel_thumbnail,
            commands::get_setting,
            commands::set_setting,
            commands::list_bookmarks,
            commands::add_bookmark,
            commands::delete_bookmark,
            commands::delete_history_entry,
            commands::set_subtitle_delay,
            commands::list_folder_media,
            commands::load_m3u_playlist,
            commands::sync_video_host,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CinemaFlow");
}
