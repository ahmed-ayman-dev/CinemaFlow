export interface PlaybackState {
  mpvReady: boolean;
  loadedFile: string | null;
  pathHash: string | null;
  title: string | null;
  isPlaying: boolean;
  eofReached: boolean;
  positionSec: number;
  durationSec: number;
  speed: number;
  volume: number;
  muted: boolean;
  subtitleTrack: number | null;
  secondarySubtitleTrack: number | null;
  audioTrack: number | null;
  subDelaySec: number;
}

export interface EngineTelemetry {
  hwdecMode: string;
  hwdecCurrent: string | null;
  fallbackActive: boolean;
  fallbackReason: string | null;
  dropRatePct: number;
  voDrops: number;
  decoderDrops: number;
  containerFps: number | null;
  videoCodec: string | null;
  pixelFormat: string | null;
  audioChannels: number;
  voiceClarity: boolean;
  silenceSkipEnabled: boolean;
  silenceSkipping: boolean;
  silenceSkipSpeed: number;
  activeAfChain: string;
}

export interface ChapterInfo {
  index: number;
  title: string;
  timeSec: number;
}

export interface TrackInfo {
  id: number;
  trackType: string;
  title: string | null;
  lang: string | null;
  codec: string | null;
  selected: boolean;
  external: boolean;
  externalFilename: string | null;
  demuxChannelCount: number | null;
  demuxW: number | null;
  demuxH: number | null;
}

export interface ThumbnailReadyPayload {
  pathHash: string;
  bucketSec: number;
  timestampSec: number;
  cachePath: string;
  dataUrl: string | null;
  generation: number;
  cached: boolean;
}

export interface BookmarkEntry {
  id: number;
  pathHash: string;
  timestampSec: number;
  label: string;
  createdAt: number;
}

export interface PlaylistItem {
  filePath: string;
  pathHash: string;
  title: string;
  lastPosSec: number;
  durationSec: number;
  lastSpeed: number;
}

export interface MpvDiagnostic {
  loaded: boolean;
  dllPath: string | null;
  attemptedPaths: string[];
  apiVersion: string | null;
  errorKind: string;
  errorMessage: string | null;
  osErrorCode: number | null;
  recommendations: string[];
}

export interface PlatformGuardsStatus {
  dllSecurityEnabled: boolean;
  dllSecurityError: string | null;
  ecoqosOptOut: boolean;
  ecoqosError: string | null;
  webview2BackgroundEnv: string | null;
}

export interface DiagnosticReport {
  mpv: MpvDiagnostic;
  guards: PlatformGuardsStatus;
  childHwnd: number | null;
  childHwndError: string | null;
  dbPath: string | null;
  dbJournalMode: string | null;
  dbError: string | null;
  readyForPlayback: boolean;
}

export interface WatchHistoryEntry {
  pathHash: string;
  filePath: string;
  title: string;
  lastPosSec: number;
  durationSec: number;
  lastSpeed: number;
  subtitleTrack: number | null;
  audioTrack: number | null;
  updatedAt: number;
}
