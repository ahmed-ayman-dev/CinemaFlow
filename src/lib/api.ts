import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  BookmarkEntry,
  ChapterInfo,
  DiagnosticReport,
  EngineTelemetry,
  PlaybackState,
  PlaylistItem,
  ThumbnailReadyPayload,
  TrackInfo,
  WatchHistoryEntry,
} from '../types';

export const EVENT_PLAYER_STATE = 'player://state';
export const EVENT_DIAGNOSTICS_STATUS = 'diagnostics://status';
export const EVENT_ENGINE_TELEMETRY = 'engine://telemetry';
export const EVENT_CHAPTERS_UPDATED = 'player://chapters';
export const EVENT_TRACKS_UPDATED = 'player://tracks';
export const EVENT_THUMBNAIL_READY = 'thumbnail://ready';

export const api = {
  openFile: (path: string) => invoke<PlaybackState>('open_file', { path }),
  playPause: () => invoke<PlaybackState>('play_pause'),
  seekAbsolute: (positionSec: number) =>
    invoke<PlaybackState>('seek_absolute', { positionSec }),
  seekRelative: (offsetSec: number) =>
    invoke<PlaybackState>('seek_relative', { offsetSec }),
  setSpeed: (speed: number) => invoke<PlaybackState>('set_speed', { speed }),
  setVolume: (volume: number) => invoke<PlaybackState>('set_volume', { volume }),
  toggleMute: () => invoke<PlaybackState>('toggle_mute'),
  getPlaybackState: () => invoke<PlaybackState>('get_playback_state'),
  getDiagnostics: () => invoke<DiagnosticReport>('get_diagnostics'),
  saveProgress: (positionSec?: number, durationSec?: number) =>
    invoke<boolean>('save_progress', { positionSec, durationSec }),
  getHistory: (limit = 50) => invoke<WatchHistoryEntry[]>('get_history', { limit }),
  deleteHistoryEntry: (pathHash: string) =>
    invoke<boolean>('delete_history_entry', { pathHash }),

  getTelemetry: () => invoke<EngineTelemetry>('get_telemetry'),
  setVoiceClarity: (enabled: boolean) =>
    invoke<EngineTelemetry>('set_voice_clarity', { enabled }),
  setSilenceSkip: (enabled: boolean, skipSpeed?: number) =>
    invoke<EngineTelemetry>('set_silence_skip', { enabled, skipSpeed }),
  getChapters: () => invoke<ChapterInfo[]>('get_chapters'),
  getTracks: () => invoke<TrackInfo[]>('get_tracks'),
  setSubtitleTrack: (trackId: number | null) =>
    invoke<PlaybackState>('set_subtitle_track', { trackId }),
  setSecondarySubtitleTrack: (trackId: number | null) =>
    invoke<PlaybackState>('set_secondary_subtitle_track', { trackId }),
  setAudioTrack: (trackId: number) =>
    invoke<PlaybackState>('set_audio_track', { trackId }),
  setSubtitleDelay: (delaySec: number) =>
    invoke<PlaybackState>('set_subtitle_delay', { delaySec }),

  requestThumbnail: (timestampSec: number) =>
    invoke<ThumbnailReadyPayload | null>('request_thumbnail', { timestampSec }),
  cancelThumbnail: () => invoke<void>('cancel_thumbnail'),

  getSetting: (key: string) => invoke<string | null>('get_setting', { key }),
  setSetting: (key: string, value: string) =>
    invoke<void>('set_setting', { key, value }),

  listBookmarks: (pathHash?: string) =>
    invoke<BookmarkEntry[]>('list_bookmarks', { pathHash }),
  addBookmark: (label: string, timestampSec?: number) =>
    invoke<BookmarkEntry>('add_bookmark', { label, timestampSec }),
  deleteBookmark: (id: number) => invoke<boolean>('delete_bookmark', { id }),

  listFolderMedia: (path: string) =>
    invoke<PlaylistItem[]>('list_folder_media', { path }),
  syncVideoHost: () => invoke<void>('sync_video_host'),

  onPlaybackState: (cb: (state: PlaybackState) => void): Promise<UnlistenFn> =>
    listen<PlaybackState>(EVENT_PLAYER_STATE, (event) => cb(event.payload)),

  onDiagnostics: (cb: (report: DiagnosticReport) => void): Promise<UnlistenFn> =>
    listen<DiagnosticReport>(EVENT_DIAGNOSTICS_STATUS, (event) => cb(event.payload)),

  onTelemetry: (cb: (telemetry: EngineTelemetry) => void): Promise<UnlistenFn> =>
    listen<EngineTelemetry>(EVENT_ENGINE_TELEMETRY, (event) => cb(event.payload)),

  onChapters: (cb: (chapters: ChapterInfo[]) => void): Promise<UnlistenFn> =>
    listen<ChapterInfo[]>(EVENT_CHAPTERS_UPDATED, (event) => cb(event.payload)),

  onTracks: (cb: (tracks: TrackInfo[]) => void): Promise<UnlistenFn> =>
    listen<TrackInfo[]>(EVENT_TRACKS_UPDATED, (event) => cb(event.payload)),

  onThumbnailReady: (cb: (payload: ThumbnailReadyPayload) => void): Promise<UnlistenFn> =>
    listen<ThumbnailReadyPayload>(EVENT_THUMBNAIL_READY, (event) => cb(event.payload)),
};
