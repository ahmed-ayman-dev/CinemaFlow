import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type WheelEvent as ReactWheelEvent,
} from 'react';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { FastForward, Pause, Play, Volume2, VolumeX } from 'lucide-react';
import { ControlBar } from './components/ControlBar';
import { DiagnosticsPanel } from './components/DiagnosticsPanel';
import { EmptyTheater } from './components/EmptyTheater';
import { PlaylistDrawer, type DrawerTab } from './components/PlaylistDrawer';
import { TitleBar } from './components/TitleBar';
import { I18nProvider, useI18n, type Locale } from './i18n';
import { api } from './lib/api';
import { formatSpeed, formatTime, stepSpeed } from './lib/format';
import type {
  BookmarkEntry,
  ChapterInfo,
  DiagnosticReport,
  EngineTelemetry,
  PlaybackState,
  PlaylistItem,
  TrackInfo,
  WatchHistoryEntry,
} from './types';

const INITIAL_PLAYBACK: PlaybackState = {
  mpvReady: false,
  loadedFile: null,
  pathHash: null,
  title: null,
  isPlaying: false,
  eofReached: false,
  positionSec: 0,
  durationSec: 0,
  speed: 1,
  volume: 100,
  muted: false,
  subtitleTrack: null,
  secondarySubtitleTrack: null,
  audioTrack: null,
  subDelaySec: 0,
};

const HUD_AUTO_HIDE_MS = 2000;
const FULLSCREEN_AUTO_HIDE_MS = 800;
const SPACE_BOOST_DELAY_MS = 250;

function CinemaFlowShell() {
  const { t } = useI18n();
  const tRef = useRef(t);
  useEffect(() => {
    tRef.current = t;
  }, [t]);

  const [playback, setPlayback] = useState<PlaybackState>(INITIAL_PLAYBACK);
  const [diagnostics, setDiagnostics] = useState<DiagnosticReport | null>(null);
  const [telemetry, setTelemetry] = useState<EngineTelemetry | null>(null);
  const [chapters, setChapters] = useState<ChapterInfo[]>([]);
  const [tracks, setTracks] = useState<TrackInfo[]>([]);
  const [playlist, setPlaylist] = useState<PlaylistItem[]>([]);
  const [bookmarks, setBookmarks] = useState<BookmarkEntry[]>([]);
  const [history, setHistory] = useState<WatchHistoryEntry[]>([]);

  const [showDrawer, setShowDrawer] = useState(false);
  const [drawerTab, setDrawerTab] = useState<DrawerTab>('playlist');
  const [showDiagnostics, setShowDiagnostics] = useState(false);
  const [openPopover, setOpenPopover] = useState<'speed' | 'tracks' | null>(null);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [isPip, setIsPip] = useState(false);
  const [dragActive, setDragActive] = useState(false);

  const [hudVisible, setHudVisible] = useState(true);
  const [hudHovered, setHudHovered] = useState(false);
  const [zenMode, setZenMode] = useState(false);
  const [scrubbing, setScrubbing] = useState(false);
  const [boostTarget, setBoostTarget] = useState<number>(2);
  const [isBoosting, setIsBoosting] = useState(false);

  const [previewDataUrl, setPreviewDataUrl] = useState<string | null>(null);
  const [previewBucketSec, setPreviewBucketSec] = useState<number | null>(null);

  const [toast, setToast] = useState<{ kind: 'info' | 'error'; text: string } | null>(null);
  const [centerFeedback, setCenterFeedback] = useState<'play' | 'pause' | null>(null);
  const [volumeOsd, setVolumeOsd] = useState<{ value: number; muted: boolean } | null>(null);

  const hideTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const centerTimerRef = useRef<number | null>(null);
  const volumeOsdTimerRef = useRef<number | null>(null);
  const clickTimerRef = useRef<number | null>(null);
  const spaceHoldTimerRef = useRef<number | null>(null);
  const preBoostSpeedRef = useRef<number>(1);
  const isBoostingRef = useRef(false);
  const spaceDownRef = useRef(false);
  const lastSubTrackRef = useRef<number | null>(null);
  const prePipSizeRef = useRef<{ width: number; height: number } | null>(null);
  const prevFallbackRef = useRef(false);

  const showToast = useCallback((text: string, kind: 'info' | 'error' = 'info', durationMs?: number) => {
    setToast({ kind, text });
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    const ms = durationMs ?? (kind === 'error' ? 4500 : 2400);
    toastTimerRef.current = window.setTimeout(() => setToast(null), ms);
  }, []);

  const flashCenterFeedback = useCallback((state: 'play' | 'pause') => {
    setCenterFeedback(state);
    if (centerTimerRef.current !== null) window.clearTimeout(centerTimerRef.current);
    centerTimerRef.current = window.setTimeout(() => setCenterFeedback(null), 550);
  }, []);

  const flashVolumeOsd = useCallback((value: number, muted: boolean) => {
    setVolumeOsd({ value, muted });
    if (volumeOsdTimerRef.current !== null) window.clearTimeout(volumeOsdTimerRef.current);
    volumeOsdTimerRef.current = window.setTimeout(() => setVolumeOsd(null), 1300);
  }, []);

  const refreshHistory = useCallback(async () => {
    try {
      const entries = await api.getHistory(50);
      setHistory(entries);
    } catch {
      // Ignore outside Tauri runtime
    }
  }, []);

  const refreshBookmarks = useCallback(async (pathHash?: string | null) => {
    try {
      const list = await api.listBookmarks(pathHash ?? undefined);
      setBookmarks(list);
    } catch {
      // Ignore outside Tauri runtime
    }
  }, []);

  const refreshDiagnostics = useCallback(async () => {
    try {
      const report = await api.getDiagnostics();
      setDiagnostics(report);
      if (!report.mpv.loaded) {
        setShowDiagnostics(true);
      }
    } catch (err) {
      showToast(t('toasts.errorPrefix', { message: String(err) }), 'error');
    }
  }, [showToast, t]);

  const loadSiblingPlaylist = useCallback(
    async (path: string, notifyEmpty = false) => {
      try {
        const items = await api.listFolderMedia(path);
        setPlaylist(items);
        if (notifyEmpty && items.length === 0) {
          showToast(t('toasts.noSiblingFiles'));
        }
        return items;
      } catch (err) {
        const msg = typeof err === 'string' ? err : String(err);
        showToast(msg, 'error');
        return [];
      }
    },
    [showToast, t]
  );

  // Initial bootstrap & Tauri event listeners
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    let cancelled = false;

    const bootstrap = async () => {
      try {
        const [pb, diag, tel, ch, tr, hist, savedBoost] = await Promise.all([
          api.getPlaybackState(),
          api.getDiagnostics(),
          api.getTelemetry(),
          api.getChapters(),
          api.getTracks(),
          api.getHistory(50),
          api.getSetting('boost_speed'),
        ]);
        if (cancelled) return;
        setPlayback(pb);
        setDiagnostics(diag);
        setTelemetry(tel);
        prevFallbackRef.current = tel.fallbackActive;
        setChapters(ch);
        setTracks(tr);
        setHistory(hist);
        if (savedBoost === '4') setBoostTarget(4);
        if (!diag.mpv.loaded) setShowDiagnostics(true);
        if (pb.pathHash) void refreshBookmarks(pb.pathHash);
        if (pb.loadedFile) void loadSiblingPlaylist(pb.loadedFile);

        unlisteners.push(await api.onPlaybackState((next) => setPlayback(next)));
        unlisteners.push(await api.onDiagnostics((next) => {
          setDiagnostics(next);
          if (!next.mpv.loaded) setShowDiagnostics(true);
        }));
        unlisteners.push(await api.onTelemetry((next) => {
          setTelemetry(next);
          if (next.fallbackActive && !prevFallbackRef.current) {
            showToast(tRef.current('toasts.hwFallbackTriggered'), 'info', 2500);
          }
          prevFallbackRef.current = next.fallbackActive;
        }));
        unlisteners.push(await api.onChapters((next) => setChapters(next)));
        unlisteners.push(await api.onTracks((next) => setTracks(next)));
        unlisteners.push(await api.onThumbnailReady((payload) => {
          if (payload.dataUrl) {
            setPreviewDataUrl(payload.dataUrl);
            setPreviewBucketSec(payload.bucketSec);
          }
        }));
      } catch (err) {
        if (!cancelled) {
          showToast(
            tRef.current('toasts.bridgeUnavailable', {
              message: err instanceof Error ? err.message : String(err),
            }),
            'error'
          );
        }
      }
    };

    void bootstrap();

    return () => {
      cancelled = true;
      for (const un of unlisteners) un();
    };
  }, [loadSiblingPlaylist, refreshBookmarks, showToast]);

  // Drag & drop local files or folders via Tauri Webview API
  const openPathRef = useRef<(path: string) => Promise<void>>(async () => {});

  useEffect(() => {
    let unlistenDrop: (() => void) | undefined;
    const setupDrop = async () => {
      try {
        unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
          if (event.payload.type === 'enter' || event.payload.type === 'over') {
            setDragActive(true);
          } else if (event.payload.type === 'leave') {
            setDragActive(false);
          } else if (event.payload.type === 'drop') {
            setDragActive(false);
            const dropped = event.payload.paths;
            if (dropped.length > 0) {
              void openPathRef.current(dropped[0]);
            }
          }
        });
      } catch {
        // Ignore outside Tauri runtime
      }
    };
    void setupDrop();
    return () => {
      unlistenDrop?.();
    };
  }, []);

  const openPath = useCallback(
    async (rawPath: string) => {
      const trimmed = rawPath.trim();
      if (!trimmed) return;
      try {
        const next = await api.openFile(trimmed);
        setPlayback(next);
        setPreviewDataUrl(null);
        setPreviewBucketSec(null);
        showToast(t('toasts.opened', { title: next.title ?? t('app.name') }));
        void refreshHistory();
        void refreshBookmarks(next.pathHash);
        void loadSiblingPlaylist(next.loadedFile ?? trimmed);
      } catch {
        // If user dropped or entered a folder path, scan folder media and open the first item.
        const items = await loadSiblingPlaylist(trimmed, true);
        if (items.length > 0) {
          try {
            const next = await api.openFile(items[0].filePath);
            setPlayback(next);
            showToast(t('toasts.folderLoaded', { count: items.length }));
            void refreshHistory();
            void refreshBookmarks(next.pathHash);
          } catch (innerErr) {
            showToast(typeof innerErr === 'string' ? innerErr : t('toasts.loadFailed'), 'error');
          }
        }
      }
    },
    [loadSiblingPlaylist, refreshBookmarks, refreshHistory, showToast, t]
  );

  useEffect(() => {
    openPathRef.current = openPath;
  }, [openPath]);

  const handleOpenFileDialog = useCallback(async () => {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: t('toasts.openFileDialogTitle'),
        filters: [
          {
            name: t('toasts.videoFilterLabel'),
            extensions: [
              'mp4', 'mkv', 'avi', 'mov', 'webm', 'm4v', 'wmv', 'flv', 'ts', 'm2ts',
              'mpg', 'mpeg', 'ogv', '3gp', 'mp3', 'flac', 'wav', 'opus',
            ],
          },
          { name: t('toasts.allFilesFilterLabel'), extensions: ['*'] },
        ],
      });
      if (typeof selected === 'string') {
        await openPath(selected);
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('toasts.genericError'), 'error');
    }
  }, [openPath, showToast, t]);

  const handleOpenFolderDialog = useCallback(async () => {
    try {
      const selected = await open({
        multiple: false,
        directory: true,
        title: t('toasts.openFolderDialogTitle'),
      });
      if (typeof selected === 'string') {
        const items = await loadSiblingPlaylist(selected, true);
        if (items.length > 0) {
          setShowDrawer(true);
          setDrawerTab('playlist');
          showToast(t('toasts.folderLoaded', { count: items.length }));
          await openPath(items[0].filePath);
        }
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('toasts.genericError'), 'error');
    }
  }, [loadSiblingPlaylist, openPath, showToast, t]);

  const handlePlayPause = useCallback(async () => {
    if (!playback.loadedFile) return;
    try {
      const next = await api.playPause();
      setPlayback(next);
      flashCenterFeedback(next.isPlaying ? 'play' : 'pause');
    } catch (err) {
      showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
    }
  }, [flashCenterFeedback, playback.loadedFile, showToast, t]);

  const handleSeekAbsolute = useCallback(
    async (sec: number) => {
      if (!playback.loadedFile) return;
      try {
        const next = await api.seekAbsolute(sec);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [playback.loadedFile, showToast, t]
  );

  const handleSeekRelative = useCallback(
    async (offset: number) => {
      if (!playback.loadedFile) return;
      try {
        const next = await api.seekRelative(offset);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [playback.loadedFile, showToast, t]
  );

  const handleSetSpeed = useCallback(
    async (speed: number, silent = false) => {
      try {
        const next = await api.setSpeed(speed);
        setPlayback(next);
        if (!silent) showToast(t('toasts.speedSet', { speed: formatSpeed(next.speed) }));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleSetVolume = useCallback(
    async (volume: number, showOsd = false) => {
      const clamped = Math.min(Math.max(volume, 0), 200);
      try {
        const next = await api.setVolume(clamped);
        setPlayback(next);
        if (showOsd) flashVolumeOsd(Math.round(next.volume), next.muted);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [flashVolumeOsd, showToast, t]
  );

  const handleToggleMute = useCallback(async () => {
    try {
      const next = await api.toggleMute();
      setPlayback(next);
      flashVolumeOsd(Math.round(next.volume), next.muted);
    } catch (err) {
      showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
    }
  }, [flashVolumeOsd, showToast, t]);

  const handleToggleVoiceClarity = useCallback(
    async (enabled: boolean) => {
      try {
        const tel = await api.setVoiceClarity(enabled);
        setTelemetry(tel);
        showToast(enabled ? t('toasts.voiceClarityOn') : t('toasts.voiceClarityOff'));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleToggleSilenceSkip = useCallback(
    async (enabled: boolean) => {
      try {
        const tel = await api.setSilenceSkip(enabled, 4);
        setTelemetry(tel);
        showToast(enabled ? t('toasts.silenceSkipOn') : t('toasts.silenceSkipOff'));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleSetBoostTarget = useCallback((spd: number) => {
    setBoostTarget(spd);
    void api.setSetting('boost_speed', String(spd));
  }, []);

  const handleSelectAudio = useCallback(
    async (id: number) => {
      try {
        const next = await api.setAudioTrack(id);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleSelectPrimarySub = useCallback(
    async (id: number | null) => {
      try {
        if (id !== null) lastSubTrackRef.current = id;
        const next = await api.setSubtitleTrack(id);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleSelectSecondarySub = useCallback(
    async (id: number | null) => {
      try {
        const next = await api.setSecondarySubtitleTrack(id);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleToggleSubtitles = useCallback(async () => {
    if (!playback.loadedFile) return;
    if (playback.subtitleTrack !== null) {
      lastSubTrackRef.current = playback.subtitleTrack;
      await handleSelectPrimarySub(null);
      showToast(t('toasts.subtitlesOff'));
    } else {
      const subTracks = tracks.filter((tr) => tr.trackType === 'sub');
      const fallback = lastSubTrackRef.current ?? subTracks[0]?.id ?? null;
      if (fallback !== null) {
        await handleSelectPrimarySub(fallback);
        showToast(t('toasts.subtitlesOn'));
      }
    }
  }, [handleSelectPrimarySub, playback.loadedFile, playback.subtitleTrack, showToast, t, tracks]);

  const handleAdjustSubDelay = useCallback(
    async (nextDelaySec: number) => {
      try {
        const next = await api.setSubtitleDelay(nextDelaySec);
        setPlayback(next);
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleAddBookmark = useCallback(
    async (label = '') => {
      if (!playback.loadedFile) return;
      try {
        const created = await api.addBookmark(label, playback.positionSec);
        setBookmarks((prev) =>
          [...prev, created].sort((a, b) => a.timestampSec - b.timestampSec)
        );
        showToast(t('toasts.bookmarkAdded', { time: formatTime(created.timestampSec) }));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [playback.loadedFile, playback.positionSec, showToast, t]
  );

  const handleDeleteBookmark = useCallback(
    async (id: number) => {
      try {
        await api.deleteBookmark(id);
        setBookmarks((prev) => prev.filter((b) => b.id !== id));
        showToast(t('toasts.bookmarkDeleted'));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const handleDeleteHistory = useCallback(
    async (pathHash: string) => {
      try {
        await api.deleteHistoryEntry(pathHash);
        setHistory((prev) => prev.filter((h) => h.pathHash !== pathHash));
      } catch (err) {
        showToast(typeof err === 'string' ? err : t('toasts.genericError'), 'error');
      }
    },
    [showToast, t]
  );

  const scheduleHudHide = useCallback(
    (delayMs: number) => {
      if (hideTimerRef.current !== null) {
        window.clearTimeout(hideTimerRef.current);
        hideTimerRef.current = null;
      }
      hideTimerRef.current = window.setTimeout(() => {
        setHudVisible(false);
      }, delayMs);
    },
    []
  );

  const handleToggleZen = useCallback(() => {
    if (!playback.loadedFile) return;
    setZenMode((prev) => {
      const next = !prev;
      if (next) {
        setShowDrawer(false);
        setShowDiagnostics(false);
        setOpenPopover(null);
        setHudHovered(false);
        setHudVisible(false);
        if (hideTimerRef.current !== null) {
          window.clearTimeout(hideTimerRef.current);
          hideTimerRef.current = null;
        }
        showToast(t('toasts.zenEntered'), 'info', 1500);
      } else {
        setHudVisible(true);
      }
      return next;
    });
  }, [playback.loadedFile, showToast, t]);

  const handleToggleFullscreen = useCallback(async () => {
    try {
      const win = getCurrentWindow();
      const currentlyFs = await win.isFullscreen();
      const entering = !currentlyFs;
      await win.setFullscreen(entering);
      setIsFullscreen(entering);
      if (entering) {
        setShowDrawer(false);
        setShowDiagnostics(false);
        setOpenPopover(null);
        setHudHovered(false);
        scheduleHudHide(FULLSCREEN_AUTO_HIDE_MS);
      } else {
        setHudVisible(true);
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('toasts.genericError'), 'error');
    }
  }, [scheduleHudHide, showToast, t]);

  const handleTogglePip = useCallback(async () => {
    try {
      const win = getCurrentWindow();
      if (!isPip) {
        const factor = await win.scaleFactor();
        const size = await win.innerSize();
        prePipSizeRef.current = {
          width: Math.max(640, Math.round(size.width / factor)),
          height: Math.max(360, Math.round(size.height / factor)),
        };
        setShowDrawer(false);
        setShowDiagnostics(false);
        setOpenPopover(null);
        await win.setMinSize(new LogicalSize(280, 158));
        await win.setSize(new LogicalSize(440, 248));
        await win.setAlwaysOnTop(true);
        await api.syncVideoHost();
        setIsPip(true);
        showToast(t('toasts.pipEntered'));
      } else {
        await win.setAlwaysOnTop(false);
        await win.setMinSize(new LogicalSize(640, 360));
        if (prePipSizeRef.current) {
          await win.setSize(
            new LogicalSize(prePipSizeRef.current.width, prePipSizeRef.current.height)
          );
        }
        await api.syncVideoHost();
        setIsPip(false);
        showToast(t('toasts.pipExited'));
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : t('toasts.genericError'), 'error');
    }
  }, [isPip, showToast, t]);

  // Playlist navigation
  const currentPlaylistIndex = playlist.findIndex((p) => p.pathHash === playback.pathHash);
  const canPrev = currentPlaylistIndex > 0;
  const canNext = currentPlaylistIndex >= 0 && currentPlaylistIndex < playlist.length - 1;

  const handlePrev = useCallback(() => {
    if (canPrev) void openPath(playlist[currentPlaylistIndex - 1].filePath);
  }, [canPrev, currentPlaylistIndex, openPath, playlist]);

  const handleNext = useCallback(() => {
    if (canNext) void openPath(playlist[currentPlaylistIndex + 1].filePath);
  }, [canNext, currentPlaylistIndex, openPath, playlist]);

  // Hover thumbnail requests
  const handleHoverSeekTime = useCallback(
    (sec: number) => {
      if (!playback.loadedFile) return;
      void api.requestThumbnail(sec).then((hit) => {
        if (hit?.dataUrl) {
          setPreviewDataUrl(hit.dataUrl);
          setPreviewBucketSec(hit.bucketSec);
        }
      });
    },
    [playback.loadedFile]
  );

  const handleHoverSeekEnd = useCallback(() => {
    void api.cancelThumbnail();
  }, []);

  // Auto-hide HUD & cursor after 2.0s idle during active playback (0.8s on fullscreen entry).
  // In Zen Mode, ALL chrome stays force-hidden even on slight mouse movement.
  const hudPinned =
    !zenMode &&
    (!playback.loadedFile ||
      !playback.isPlaying ||
      hudHovered ||
      scrubbing ||
      openPopover !== null ||
      showDrawer ||
      showDiagnostics);

  const bumpHudActivity = useCallback(() => {
    if (zenMode) {
      return;
    }
    setHudVisible(true);
    if (hideTimerRef.current !== null) {
      window.clearTimeout(hideTimerRef.current);
      hideTimerRef.current = null;
    }
    if (!hudPinned) {
      scheduleHudHide(HUD_AUTO_HIDE_MS);
    }
  }, [hudPinned, scheduleHudHide, zenMode]);

  useEffect(() => {
    if (zenMode) {
      setHudVisible(false);
      return;
    }
    bumpHudActivity();
    return () => {
      if (hideTimerRef.current !== null) window.clearTimeout(hideTimerRef.current);
    };
  }, [bumpHudActivity, zenMode]);

  // Clear stuck hover state when pointer exits the WebView2 window.
  useEffect(() => {
    const onDocLeave = () => setHudHovered(false);
    document.addEventListener('mouseleave', onDocLeave);
    return () => document.removeEventListener('mouseleave', onDocLeave);
  }, []);

  // Video area mouse handlers: single click = Play/Pause, double click = Fullscreen, wheel = Volume
  const handleVideoAreaClick = () => {
    if (!playback.loadedFile) return;
    setHudHovered(false);
    if (openPopover !== null) {
      setOpenPopover(null);
      return;
    }
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
      return;
    }
    clickTimerRef.current = window.setTimeout(() => {
      clickTimerRef.current = null;
      void handlePlayPause();
    }, 185);
  };

  const handleVideoAreaDoubleClick = () => {
    if (!playback.loadedFile) return;
    if (clickTimerRef.current !== null) {
      window.clearTimeout(clickTimerRef.current);
      clickTimerRef.current = null;
    }
    void handleToggleFullscreen();
  };

  const handleVideoWheel = (e: ReactWheelEvent<HTMLDivElement>) => {
    if (!playback.loadedFile) return;
    e.preventDefault();
    const delta = e.deltaY < 0 ? 5 : -5;
    void handleSetVolume(playback.volume + delta, true);
  };

  // Full YouTube-grade keyboard map + hold Space (>250ms) temporary boost
  useEffect(() => {
    const isTypingTarget = (target: EventTarget | null) => {
      const el = target as HTMLElement | null;
      const tag = el?.tagName?.toLowerCase();
      return tag === 'input' || tag === 'textarea' || tag === 'select' || el?.isContentEditable;
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (isTypingTarget(e.target)) return;

      bumpHudActivity();

      if (e.code === 'Space') {
        if (!playback.loadedFile) return;
        e.preventDefault();
        if (e.repeat || spaceDownRef.current) return;
        spaceDownRef.current = true;
        spaceHoldTimerRef.current = window.setTimeout(() => {
          spaceHoldTimerRef.current = null;
          preBoostSpeedRef.current = playback.speed;
          isBoostingRef.current = true;
          setIsBoosting(true);
          void handleSetSpeed(boostTarget, true);
        }, SPACE_BOOST_DELAY_MS);
        return;
      }

      const key = e.key.toLowerCase();

      if (key === 'k' && playback.loadedFile) {
        e.preventDefault();
        void handlePlayPause();
      } else if (key === 'j' && playback.loadedFile) {
        e.preventDefault();
        void handleSeekRelative(-10);
      } else if (key === 'l' && playback.loadedFile) {
        e.preventDefault();
        void handleSeekRelative(10);
      } else if (e.key === 'ArrowLeft' && playback.loadedFile) {
        e.preventDefault();
        void handleSeekRelative(-5);
      } else if (e.key === 'ArrowRight' && playback.loadedFile) {
        e.preventDefault();
        void handleSeekRelative(5);
      } else if (e.key === 'ArrowUp' && playback.loadedFile) {
        e.preventDefault();
        void handleSetVolume(playback.volume + 5, true);
      } else if (e.key === 'ArrowDown' && playback.loadedFile) {
        e.preventDefault();
        void handleSetVolume(playback.volume - 5, true);
      } else if (key >= '0' && key <= '9' && playback.loadedFile && playback.durationSec > 0) {
        e.preventDefault();
        const pct = Number(key) / 10;
        void handleSeekAbsolute(playback.durationSec * pct);
      } else if (e.key === '<' || e.key === '[') {
        e.preventDefault();
        void handleSetSpeed(stepSpeed(playback.speed, -1));
      } else if (e.key === '>' || e.key === ']') {
        e.preventDefault();
        void handleSetSpeed(stepSpeed(playback.speed, 1));
      } else if (key === 'h' && playback.loadedFile) {
        e.preventDefault();
        handleToggleZen();
      } else if (key === 'f' && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        void handleToggleFullscreen();
      } else if (key === 'm') {
        void handleToggleMute();
      } else if (key === 'c' && playback.loadedFile) {
        void handleToggleSubtitles();
      } else if (key === 'p' && e.shiftKey) {
        e.preventDefault();
        handlePrev();
      } else if (key === 'p' && !e.shiftKey) {
        e.preventDefault();
        void handleTogglePip();
      } else if (key === 'n') {
        handleNext();
      } else if (key === 'b' && playback.loadedFile) {
        void handleAddBookmark('');
      } else if (key === 'o' && !e.ctrlKey) {
        void handleOpenFileDialog();
      } else if (e.key === 'Escape') {
        if (zenMode) {
          setZenMode(false);
          setHudVisible(true);
        } else if (openPopover !== null) setOpenPopover(null);
        else if (showDrawer) setShowDrawer(false);
        else if (showDiagnostics) setShowDiagnostics(false);
        else if (isFullscreen) void handleToggleFullscreen();
      }
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code !== 'Space') return;
      if (!spaceDownRef.current) return;
      spaceDownRef.current = false;

      if (spaceHoldTimerRef.current !== null) {
        window.clearTimeout(spaceHoldTimerRef.current);
        spaceHoldTimerRef.current = null;
        if (playback.loadedFile) {
          void handlePlayPause();
        }
      } else if (isBoostingRef.current) {
        isBoostingRef.current = false;
        setIsBoosting(false);
        void handleSetSpeed(preBoostSpeedRef.current, true);
      }
    };

    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
    };
  }, [
    boostTarget,
    bumpHudActivity,
    handleAddBookmark,
    handleNext,
    handleOpenFileDialog,
    handlePlayPause,
    handlePrev,
    handleSeekAbsolute,
    handleSeekRelative,
    handleSetSpeed,
    handleSetVolume,
    handleToggleFullscreen,
    handleToggleMute,
    handleTogglePip,
    handleToggleSubtitles,
    handleToggleZen,
    isFullscreen,
    openPopover,
    playback.durationSec,
    playback.loadedFile,
    playback.speed,
    playback.volume,
    showDiagnostics,
    showDrawer,
    zenMode,
  ]);

  const hasLoadedVideo = playback.loadedFile !== null;
  const effectiveHudVisible = !zenMode && (hudVisible || hudPinned);

  return (
    <div
      className={`relative h-full w-full bg-transparent text-zinc-100 ${
        hasLoadedVideo && (zenMode || !effectiveHudVisible) ? 'hud-idle' : ''
      }`}
      onMouseMove={bumpHudActivity}
      onMouseDown={bumpHudActivity}
    >
      <TitleBar
        visible={effectiveHudVisible}
        isPip={isPip}
        hasMedia={hasLoadedVideo}
        title={playback.title}
        diagnostics={diagnostics}
        showDrawer={showDrawer && !zenMode}
        showDiagnostics={showDiagnostics && !zenMode}
        onToggleDrawer={() => {
          const next = !showDrawer;
          setShowDrawer(next);
          if (next) {
            void refreshHistory();
            if (playback.pathHash) void refreshBookmarks(playback.pathHash);
          }
        }}
        onToggleDiagnostics={() => setShowDiagnostics((v) => !v)}
        onToggleZen={handleToggleZen}
        onTogglePip={() => void handleTogglePip()}
      />

      {/* Main viewport: solid #09090B when empty; strictly transparent over Win32 HWND during playback */}
      <main
        className={`relative h-full w-full ${
          hasLoadedVideo ? 'bg-transparent' : 'cinema-empty-canvas'
        } ${showDrawer && !isPip ? 'pe-[300px]' : ''}`}
      >
        {!hasLoadedVideo ? (
          <EmptyTheater
            diagnostics={diagnostics}
            history={history}
            dragActive={dragActive}
            onOpenFile={() => void handleOpenFileDialog()}
            onOpenFolder={() => void handleOpenFolderDialog()}
            onLoadPath={(p) => void openPath(p)}
          />
        ) : (
          <div
            className="h-full w-full bg-transparent"
            onClick={handleVideoAreaClick}
            onDoubleClick={handleVideoAreaDoubleClick}
            onWheel={handleVideoWheel}
          />
        )}

        {/* Center Play/Pause click feedback glyph */}
        {centerFeedback && (
          <div
            aria-hidden="true"
            className="pointer-events-none fixed inset-0 z-20 flex items-center justify-center"
          >
            <div className="flex h-16 w-16 items-center justify-center rounded-full bg-[#09090B]/70 border border-white/10 text-white">
              {centerFeedback === 'play' ? (
                <Play className="h-7 w-7 fill-current translate-x-0.5" />
              ) : (
                <Pause className="h-7 w-7 fill-current" />
              )}
            </div>
          </div>
        )}

        {/* Top-center status pills & PiP-safe WebView2 toast stack */}
        <div className="pointer-events-none fixed top-14 inset-x-0 z-50 flex flex-col items-center gap-1.5 px-4">
          {!zenMode && isBoosting && (
            <div className="flex items-center gap-1.5 rounded-full bg-[#F59E0B] px-3 py-1 text-xs font-semibold text-zinc-950 shadow-lg">
              <FastForward className="h-3.5 w-3.5 fill-current" aria-hidden="true" />
              <span dir="ltr" className="tabular-nums">
                {t('controls.boostBadge', { speed: boostTarget })}
              </span>
            </div>
          )}

          {!zenMode && !isBoosting && telemetry?.silenceSkipping && (
            <div className="flex items-center gap-1.5 rounded-full bg-[#F59E0B]/95 px-3 py-1 text-[11px] font-semibold text-zinc-950 shadow-lg">
              <FastForward className="h-3 w-3" aria-hidden="true" />
              <span dir="ltr" className="tabular-nums">
                {t('controls.silenceBadge', { speed: telemetry.silenceSkipSpeed })}
              </span>
            </div>
          )}

          {!zenMode && volumeOsd && (
            <div className="cinema-popover flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium text-zinc-100 shadow-lg">
              {volumeOsd.muted || volumeOsd.value === 0 ? (
                <VolumeX className="h-3.5 w-3.5 text-[#F59E0B]" aria-hidden="true" />
              ) : (
                <Volume2 className="h-3.5 w-3.5 text-zinc-200" aria-hidden="true" />
              )}
              <span dir="ltr" className="tabular-nums">
                {volumeOsd.muted
                  ? t('controls.volumeMuted')
                  : t('controls.volumeOsd', { value: volumeOsd.value })}
              </span>
            </div>
          )}

          {toast && (
            <div
              role={toast.kind === 'error' ? 'alert' : 'status'}
              aria-live={toast.kind === 'error' ? 'assertive' : 'polite'}
              className={`max-w-md rounded-lg border px-3 py-1.5 text-xs shadow-xl ${
                toast.kind === 'error'
                  ? 'border-[#E11D48]/60 bg-[#18181F]/95 text-rose-100'
                  : 'border-white/12 bg-[#18181F]/95 text-zinc-100'
              }`}
            >
              {toast.text}
            </div>
          )}
        </div>
      </main>

      {showDrawer && !isPip && !zenMode && (
        <PlaylistDrawer
          activeTab={drawerTab}
          currentPathHash={playback.pathHash}
          hasMedia={hasLoadedVideo}
          playlist={playlist}
          bookmarks={bookmarks}
          history={history}
          onTabChange={setDrawerTab}
          onSelectFile={(fp) => void openPath(fp)}
          onOpenFolder={() => void handleOpenFolderDialog()}
          onAddBookmark={(label) => void handleAddBookmark(label)}
          onSeekTo={(sec) => void handleSeekAbsolute(sec)}
          onDeleteBookmark={(id) => void handleDeleteBookmark(id)}
          onDeleteHistory={(hash) => void handleDeleteHistory(hash)}
          onClose={() => setShowDrawer(false)}
        />
      )}

      {showDiagnostics && !isPip && !zenMode && (
        <DiagnosticsPanel
          diagnostics={diagnostics}
          onRefresh={() => void refreshDiagnostics()}
          onClose={() => setShowDiagnostics(false)}
        />
      )}

      {hasLoadedVideo && (
        <div
          onMouseEnter={() => setHudHovered(true)}
          onMouseLeave={() => setHudHovered(false)}
        >
          <ControlBar
            visible={effectiveHudVisible}
            isPip={isPip}
            drawerOpen={showDrawer && !zenMode}
            playback={playback}
            telemetry={telemetry}
            chapters={chapters}
            bookmarks={bookmarks}
            tracks={tracks}
            canPrev={canPrev}
            canNext={canNext}
            isFullscreen={isFullscreen}
            openPopover={openPopover}
            boostTarget={boostTarget}
            previewDataUrl={previewDataUrl}
            previewBucketSec={previewBucketSec}
            onSetPopover={setOpenPopover}
            onOpenFile={() => void handleOpenFileDialog()}
            onPlayPause={() => void handlePlayPause()}
            onPrev={handlePrev}
            onNext={handleNext}
            onSeekAbsolute={(sec) => void handleSeekAbsolute(sec)}
            onSeekRelative={(offset) => void handleSeekRelative(offset)}
            onSetSpeed={(spd) => void handleSetSpeed(spd)}
            onSetVolume={(vol) => void handleSetVolume(vol)}
            onToggleMute={() => void handleToggleMute()}
            onToggleVoiceClarity={(en) => void handleToggleVoiceClarity(en)}
            onToggleSilenceSkip={(en) => void handleToggleSilenceSkip(en)}
            onSetBoostTarget={handleSetBoostTarget}
            onSelectAudio={(id) => void handleSelectAudio(id)}
            onSelectPrimarySub={(id) => void handleSelectPrimarySub(id)}
            onSelectSecondarySub={(id) => void handleSelectSecondarySub(id)}
            onAdjustSubDelay={(sec) => void handleAdjustSubDelay(sec)}
            onAddBookmark={() => void handleAddBookmark('')}
            onToggleZen={handleToggleZen}
            onTogglePip={() => void handleTogglePip()}
            onToggleFullscreen={() => void handleToggleFullscreen()}
            onHoverSeekTime={handleHoverSeekTime}
            onHoverSeekEnd={handleHoverSeekEnd}
            onScrubChange={setScrubbing}
          />
        </div>
      )}
    </div>
  );
}

export function App() {
  const [initialLocale, setInitialLocale] = useState<Locale>('en');

  useEffect(() => {
    void api
      .getSetting('language')
      .then((val) => {
        if (val === 'ar' || val === 'en') {
          setInitialLocale(val);
        }
      })
      .catch(() => {
        // Ignore outside Tauri runtime
      });
  }, []);

  const handleLocaleChange = useCallback((next: Locale) => {
    void api.setSetting('language', next).catch(() => {
      // Ignore outside Tauri runtime
    });
  }, []);

  return (
    <I18nProvider initialLocale={initialLocale} onLocaleChange={handleLocaleChange}>
      <CinemaFlowShell />
    </I18nProvider>
  );
}

export default App;
