import {
  Bookmark,
  EyeOff,
  FolderOpen,
  Maximize,
  Minimize,
  Pause,
  PictureInPicture2,
  Play,
  RotateCcw,
  RotateCw,
  SkipBack,
  SkipForward,
  Subtitles,
  Volume2,
  VolumeX,
} from 'lucide-react';
import { useI18n } from '../i18n';
import { formatSpeed } from '../lib/format';
import type {
  BookmarkEntry,
  ChapterInfo,
  EngineTelemetry,
  PlaybackState,
  TrackInfo,
} from '../types';
import { RangeSlider } from './RangeSlider';
import { SeekBar } from './SeekBar';
import { SpeedPopover } from './SpeedPopover';
import { TracksPopover } from './TracksPopover';

interface ControlBarProps {
  visible: boolean;
  isPip: boolean;
  drawerOpen: boolean;
  playback: PlaybackState;
  telemetry: EngineTelemetry | null;
  chapters: ChapterInfo[];
  bookmarks: BookmarkEntry[];
  tracks: TrackInfo[];
  canPrev: boolean;
  canNext: boolean;
  isFullscreen: boolean;
  openPopover: 'speed' | 'tracks' | null;
  boostTarget: number;
  previewDataUrl: string | null;
  previewBucketSec: number | null;
  onSetPopover: (p: 'speed' | 'tracks' | null) => void;
  onOpenFile: () => void;
  onPlayPause: () => void;
  onPrev: () => void;
  onNext: () => void;
  onSeekAbsolute: (sec: number) => void;
  onSeekRelative: (offset: number) => void;
  onSetSpeed: (speed: number) => void;
  onSetVolume: (volume: number) => void;
  onToggleMute: () => void;
  onToggleVoiceClarity: (enabled: boolean) => void;
  onToggleSilenceSkip: (enabled: boolean) => void;
  onSetBoostTarget: (speed: number) => void;
  onSelectAudio: (id: number) => void;
  onSelectPrimarySub: (id: number | null) => void;
  onSelectSecondarySub: (id: number | null) => void;
  onAdjustSubDelay: (sec: number) => void;
  onAddBookmark: () => void;
  onToggleZen: () => void;
  onTogglePip: () => void;
  onToggleFullscreen: () => void;
  onHoverSeekTime: (sec: number) => void;
  onHoverSeekEnd: () => void;
  onScrubChange: (scrubbing: boolean) => void;
}

export function ControlBar({
  visible,
  isPip,
  drawerOpen,
  playback,
  telemetry,
  chapters,
  bookmarks,
  tracks,
  canPrev,
  canNext,
  isFullscreen,
  openPopover,
  boostTarget,
  previewDataUrl,
  previewBucketSec,
  onSetPopover,
  onOpenFile,
  onPlayPause,
  onPrev,
  onNext,
  onSeekAbsolute,
  onSeekRelative,
  onSetSpeed,
  onSetVolume,
  onToggleMute,
  onToggleVoiceClarity,
  onToggleSilenceSkip,
  onSetBoostTarget,
  onSelectAudio,
  onSelectPrimarySub,
  onSelectSecondarySub,
  onAdjustSubDelay,
  onAddBookmark,
  onToggleZen,
  onTogglePip,
  onToggleFullscreen,
  onHoverSeekTime,
  onHoverSeekEnd,
  onScrubChange,
}: ControlBarProps) {
  const { t } = useI18n();
  const hasMedia = playback.loadedFile !== null && playback.mpvReady;
  const speedIsFast = playback.speed > 2;

  return (
    <footer
      aria-label={t('controls.regionLabel')}
      className={`cinema-scrim-bottom fixed start-0 bottom-0 z-30 transition-opacity duration-200 ${
        drawerOpen && !isPip ? 'end-[300px]' : 'end-0'
      } ${
        isPip ? 'px-2.5 pb-2 pt-5' : 'px-4 pb-3 pt-8'
      } ${
        visible
          ? 'opacity-100 pointer-events-auto'
          : 'opacity-0 pointer-events-none'
      }`}
    >
      <div className="mx-auto w-full max-w-6xl space-y-1.5">
        <SeekBar
          positionSec={playback.positionSec}
          durationSec={playback.durationSec}
          disabled={!hasMedia}
          chapters={chapters}
          bookmarks={bookmarks}
          previewDataUrl={previewDataUrl}
          previewBucketSec={previewBucketSec}
          onSeek={onSeekAbsolute}
          onHoverTime={onHoverSeekTime}
          onHoverEnd={onHoverSeekEnd}
          onScrubChange={onScrubChange}
        />

        <div className="flex items-center justify-between gap-2">
          {/* Primary transport cluster */}
          <div className="flex items-center gap-1 min-w-0">
            {!isPip && (
              <button
                type="button"
                onClick={onPrev}
                disabled={!canPrev}
                aria-label={t('controls.prev')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-200 hover:bg-white/10 disabled:opacity-35 disabled:cursor-not-allowed cursor-pointer"
              >
                <SkipBack className="h-4 w-4 rtl:scale-x-[-1]" aria-hidden="true" />
              </button>
            )}

            <button
              type="button"
              onClick={onPlayPause}
              disabled={!hasMedia}
              aria-label={playback.isPlaying ? t('controls.pause') : t('controls.play')}
              className={`flex items-center justify-center rounded-full bg-[#E11D48] text-white hover:bg-[#f43f5e] disabled:bg-zinc-800 disabled:text-zinc-500 disabled:cursor-not-allowed transition-colors cursor-pointer ${
                isPip ? 'h-8 w-8' : 'h-9 w-9'
              }`}
            >
              {playback.isPlaying ? (
                <Pause className="h-4 w-4 fill-current" aria-hidden="true" />
              ) : (
                <Play className="h-4 w-4 fill-current translate-x-px" aria-hidden="true" />
              )}
            </button>

            {!isPip && (
              <>
                <button
                  type="button"
                  onClick={onNext}
                  disabled={!canNext}
                  aria-label={t('controls.next')}
                  className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-200 hover:bg-white/10 disabled:opacity-35 disabled:cursor-not-allowed cursor-pointer"
                >
                  <SkipForward className="h-4 w-4 rtl:scale-x-[-1]" aria-hidden="true" />
                </button>

                <button
                  type="button"
                  onClick={() => onSeekRelative(-10)}
                  disabled={!hasMedia}
                  aria-label={t('controls.seekBack')}
                  className="hidden sm:flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 disabled:opacity-35 cursor-pointer"
                >
                  <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  onClick={() => onSeekRelative(10)}
                  disabled={!hasMedia}
                  aria-label={t('controls.seekForward')}
                  className="hidden sm:flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 disabled:opacity-35 cursor-pointer"
                >
                  <RotateCw className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              </>
            )}

            {/* Volume cluster (supports up to 200% headroom) */}
            <div className="ms-1 flex items-center gap-1">
              <button
                type="button"
                onClick={onToggleMute}
                aria-label={playback.muted ? t('controls.unmute') : t('controls.mute')}
                aria-pressed={playback.muted}
                className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-200 hover:bg-white/10 cursor-pointer"
              >
                {playback.muted || playback.volume <= 0.01 ? (
                  <VolumeX className="h-4 w-4 text-[#F59E0B]" aria-hidden="true" />
                ) : (
                  <Volume2 className="h-4 w-4" aria-hidden="true" />
                )}
              </button>
              {!isPip && (
                <>
                  <RangeSlider
                    id="volume-slider"
                    label={t('controls.volumeLabel')}
                    min={0}
                    max={200}
                    step={2}
                    value={playback.muted ? 0 : Math.min(playback.volume, 200)}
                    valueText={
                      playback.muted
                        ? t('controls.volumeMuted')
                        : t('controls.volumePercent', { value: Math.round(playback.volume) })
                    }
                    variant={playback.volume > 100 && !playback.muted ? 'amber' : 'subtle'}
                    forceLtr
                    className="w-20 md:w-24"
                    onChange={onSetVolume}
                  />
                  <span
                    dir="ltr"
                    className={`hidden md:inline w-9 text-[11px] tabular-nums ${
                      playback.volume > 100 && !playback.muted ? 'text-[#F59E0B]' : 'text-zinc-400'
                    }`}
                  >
                    {playback.muted ? '0%' : `${Math.round(playback.volume)}%`}
                  </span>
                </>
              )}
            </div>
          </div>

          {/* Secondary utility cluster */}
          <div className="relative flex items-center gap-1 shrink-0">
            {!isPip && (
              <>
                <button
                  type="button"
                  onClick={onAddBookmark}
                  disabled={!hasMedia}
                  aria-label={t('controls.bookmarkAdd')}
                  className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-[#F59E0B] disabled:opacity-35 cursor-pointer"
                >
                  <Bookmark className="h-4 w-4" aria-hidden="true" />
                </button>

                {/* Speed popover trigger (pulseless crisp amber badge when >2x) */}
                <div className="relative">
                  <button
                    type="button"
                    onClick={() => onSetPopover(openPopover === 'speed' ? null : 'speed')}
                    aria-expanded={openPopover === 'speed'}
                    aria-label={t('controls.speedButton', {
                      speed: formatSpeed(playback.speed),
                    })}
                    className={`flex h-8 items-center rounded-md border px-2 text-xs font-semibold tabular-nums transition-colors cursor-pointer ${
                      speedIsFast
                        ? 'border-[#F59E0B]/50 bg-[#F59E0B]/20 text-[#F59E0B]'
                        : openPopover === 'speed'
                          ? 'border-white/20 bg-white/15 text-white'
                          : 'border-white/10 bg-white/[0.04] text-zinc-200 hover:bg-white/10'
                    }`}
                  >
                    <span dir="ltr">{`${formatSpeed(playback.speed)}×`}</span>
                  </button>

                  {openPopover === 'speed' && (
                    <SpeedPopover
                      speed={playback.speed}
                      boostTarget={boostTarget}
                      telemetry={telemetry}
                      disabled={!hasMedia}
                      onSetSpeed={onSetSpeed}
                      onToggleVoiceClarity={onToggleVoiceClarity}
                      onToggleSilenceSkip={onToggleSilenceSkip}
                      onSetBoostTarget={onSetBoostTarget}
                      onClose={() => onSetPopover(null)}
                    />
                  )}
                </div>

                {/* Tracks & Subtitles popover trigger */}
                <div className="relative">
                  <button
                    type="button"
                    onClick={() => onSetPopover(openPopover === 'tracks' ? null : 'tracks')}
                    aria-expanded={openPopover === 'tracks'}
                    aria-label={t('controls.tracksButton')}
                    className={`flex h-8 w-8 items-center justify-center rounded-md transition-colors cursor-pointer ${
                      playback.subtitleTrack !== null || openPopover === 'tracks'
                        ? 'bg-white/15 text-white'
                        : 'text-zinc-300 hover:bg-white/10 hover:text-white'
                    }`}
                  >
                    <Subtitles className="h-4 w-4" aria-hidden="true" />
                  </button>

                  {openPopover === 'tracks' && (
                    <TracksPopover
                      tracks={tracks}
                      audioTrack={playback.audioTrack}
                      subtitleTrack={playback.subtitleTrack}
                      secondarySubtitleTrack={playback.secondarySubtitleTrack}
                      subDelaySec={playback.subDelaySec}
                      disabled={!hasMedia}
                      onSelectAudio={onSelectAudio}
                      onSelectPrimarySub={onSelectPrimarySub}
                      onSelectSecondarySub={onSelectSecondarySub}
                      onAdjustSubDelay={onAdjustSubDelay}
                      onClose={() => onSetPopover(null)}
                    />
                  )}
                </div>

                <button
                  type="button"
                  onClick={onOpenFile}
                  aria-label={t('controls.openButton')}
                  className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white cursor-pointer"
                >
                  <FolderOpen className="h-4 w-4" aria-hidden="true" />
                </button>
              </>
            )}

            <button
              type="button"
              onClick={onToggleZen}
              aria-label={t('controls.zenEnter')}
              title={t('controls.zenEnter')}
              className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <EyeOff className="h-4 w-4" aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={onTogglePip}
              aria-pressed={isPip}
              aria-label={isPip ? t('controls.pipExit') : t('controls.pipEnter')}
              className={`flex h-8 w-8 items-center justify-center rounded-md transition-colors cursor-pointer ${
                isPip ? 'bg-[#E11D48]/25 text-white' : 'text-zinc-300 hover:bg-white/10 hover:text-white'
              }`}
            >
              <PictureInPicture2 className="h-4 w-4" aria-hidden="true" />
            </button>

            {!isPip && (
              <button
                type="button"
                onClick={onToggleFullscreen}
                aria-pressed={isFullscreen}
                aria-label={
                  isFullscreen ? t('controls.fullscreenExit') : t('controls.fullscreenEnter')
                }
                className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white cursor-pointer"
              >
                {isFullscreen ? (
                  <Minimize className="h-4 w-4" aria-hidden="true" />
                ) : (
                  <Maximize className="h-4 w-4" aria-hidden="true" />
                )}
              </button>
            )}
          </div>
        </div>
      </div>
    </footer>
  );
}
