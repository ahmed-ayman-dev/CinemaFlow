import { useMemo, useRef, useState, type MouseEvent as ReactMouseEvent } from 'react';
import { useI18n } from '../i18n';
import { formatTime, snapBucketSec } from '../lib/format';
import type { BookmarkEntry, ChapterInfo } from '../types';
import { RangeSlider } from './RangeSlider';

interface SeekBarProps {
  positionSec: number;
  durationSec: number;
  disabled: boolean;
  chapters: ChapterInfo[];
  bookmarks: BookmarkEntry[];
  previewDataUrl: string | null;
  previewBucketSec: number | null;
  onSeek: (sec: number) => void;
  onHoverTime: (sec: number) => void;
  onHoverEnd: () => void;
  onScrubChange: (scrubbing: boolean) => void;
}

export function SeekBar({
  positionSec,
  durationSec,
  disabled,
  chapters,
  bookmarks,
  previewDataUrl,
  previewBucketSec,
  onSeek,
  onHoverTime,
  onHoverEnd,
  onScrubChange,
}: SeekBarProps) {
  const { t } = useI18n();
  const trackRef = useRef<HTMLDivElement>(null);
  const [hoverPct, setHoverPct] = useState<number | null>(null);
  const [hoverSec, setHoverSec] = useState<number | null>(null);

  const safeDuration = durationSec > 0 ? durationSec : 1;

  const activeChapter = useMemo(() => {
    if (hoverSec === null || chapters.length === 0) return null;
    let match: ChapterInfo | null = null;
    for (const ch of chapters) {
      if (ch.timeSec <= hoverSec) {
        match = ch;
      } else {
        break;
      }
    }
    return match;
  }, [hoverSec, chapters]);

  const handleMouseMove = (e: ReactMouseEvent<HTMLDivElement>) => {
    if (disabled || durationSec <= 0 || !trackRef.current) return;
    const rect = trackRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.min(Math.max((e.clientX - rect.left) / rect.width, 0), 1);
    const sec = ratio * durationSec;
    setHoverPct(ratio * 100);
    setHoverSec(sec);
    onHoverTime(sec);
  };

  const handleMouseLeave = () => {
    setHoverPct(null);
    setHoverSec(null);
    onHoverEnd();
  };

  const clampedCardLeftPct = hoverPct !== null ? Math.min(Math.max(hoverPct, 10), 90) : 50;
  const hoverBucket = hoverSec !== null ? snapBucketSec(hoverSec) : null;
  const showPreviewImage =
    previewDataUrl !== null && previewBucketSec !== null && hoverBucket !== null && Math.abs(previewBucketSec - hoverBucket) <= 5;

  return (
    <div dir="ltr" className="relative flex items-center gap-3 w-full">
      <span className="w-12 text-right text-[11px] font-medium tabular-nums text-zinc-200 shrink-0">
        {formatTime(positionSec)}
      </span>

      <div
        ref={trackRef}
        className="relative flex-1 flex items-center"
        onMouseMove={handleMouseMove}
        onMouseLeave={handleMouseLeave}
      >
        {/* Hover preview thumbnail card */}
        {hoverSec !== null && hoverPct !== null && durationSec > 0 && (
          <div
            data-testid="seek-preview-card"
            className="cinema-popover pointer-events-none absolute bottom-8 z-40 -translate-x-1/2 rounded-lg p-1.5 shadow-2xl w-44"
            style={{ left: `${clampedCardLeftPct}%` }}
          >
            <div className="relative aspect-video w-full overflow-hidden rounded bg-[#09090B] flex items-center justify-center border border-white/8">
              {showPreviewImage && previewDataUrl ? (
                <img
                  src={previewDataUrl}
                  alt=""
                  className="h-full w-full object-cover"
                />
              ) : (
                <span className="text-[10px] text-zinc-400">
                  {t('preview.loading')}
                </span>
              )}
            </div>
            <div className="mt-1 flex flex-col items-center gap-0.5 text-center">
              <span className="text-[11px] font-semibold tabular-nums text-zinc-100">
                {formatTime(hoverSec)}
              </span>
              {activeChapter && (
                <span className="max-w-full truncate text-[10px] text-zinc-400">
                  {activeChapter.title ||
                    t('preview.chapterFallback', { index: activeChapter.index + 1 })}
                </span>
              )}
            </div>
          </div>
        )}

        {/* Chapter notches overlaid on track */}
        {durationSec > 0 && chapters.length > 1 && (
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 h-1.5 z-10"
          >
            {chapters.slice(1).map((ch) => {
              const pct = (ch.timeSec / durationSec) * 100;
              if (pct <= 0 || pct >= 100) return null;
              return (
                <span
                  key={ch.index}
                  className="absolute top-0 bottom-0 w-0.5 bg-[#09090B]/90"
                  style={{ left: `${pct}%` }}
                />
              );
            })}
          </div>
        )}

        {/* Saved bookmark pins */}
        {durationSec > 0 && bookmarks.length > 0 && (
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-x-0 top-1/2 -translate-y-1/2 h-3 z-10"
          >
            {bookmarks.map((bm) => {
              const pct = Math.min(Math.max((bm.timestampSec / durationSec) * 100, 0), 100);
              return (
                <span
                  key={bm.id}
                  className="absolute top-0 h-1.5 w-1.5 -translate-x-1/2 rounded-full bg-[#F59E0B] ring-1 ring-[#09090B]"
                  style={{ left: `${pct}%` }}
                />
              );
            })}
          </div>
        )}

        <RangeSlider
          id="playback-seek"
          label={t('controls.seekLabel')}
          min={0}
          max={safeDuration}
          step={0.25}
          value={Math.min(positionSec, safeDuration)}
          valueText={t('controls.seekValue', {
            current: formatTime(positionSec),
            total: formatTime(durationSec),
          })}
          disabled={disabled || durationSec <= 0}
          variant="crimson"
          forceLtr
          className="flex-1 relative z-20"
          onChange={onSeek}
          onScrubStart={() => onScrubChange(true)}
          onScrubEnd={() => onScrubChange(false)}
        />
      </div>

      <span className="w-12 text-left text-[11px] font-medium tabular-nums text-zinc-400 shrink-0">
        {formatTime(durationSec)}
      </span>
    </div>
  );
}
