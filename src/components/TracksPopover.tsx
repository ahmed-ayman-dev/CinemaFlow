import { Subtitles, Volume2, X } from 'lucide-react';
import { useI18n } from '../i18n';
import type { TrackInfo } from '../types';

interface TracksPopoverProps {
  tracks: TrackInfo[];
  audioTrack: number | null;
  subtitleTrack: number | null;
  secondarySubtitleTrack: number | null;
  subDelaySec: number;
  disabled: boolean;
  onSelectAudio: (trackId: number) => void;
  onSelectPrimarySub: (trackId: number | null) => void;
  onSelectSecondarySub: (trackId: number | null) => void;
  onAdjustSubDelay: (nextDelaySec: number) => void;
  onClose: () => void;
}

export function TracksPopover({
  tracks,
  audioTrack,
  subtitleTrack,
  secondarySubtitleTrack,
  subDelaySec,
  disabled,
  onSelectAudio,
  onSelectPrimarySub,
  onSelectSecondarySub,
  onAdjustSubDelay,
  onClose,
}: TracksPopoverProps) {
  const { t } = useI18n();
  const audioTracks = tracks.filter((tr) => tr.trackType === 'audio');
  const subTracks = tracks.filter((tr) => tr.trackType === 'sub');
  const delayMs = Math.round(subDelaySec * 1000);

  const formatTrackLabel = (tr: TrackInfo) => {
    const parts: string[] = [];
    if (tr.title) parts.push(tr.title);
    if (tr.lang) parts.push(tr.lang.toUpperCase());
    if (tr.codec) parts.push(tr.codec.toUpperCase());
    if (tr.demuxChannelCount) {
      parts.push(t('tracksPopover.channelsTag', { count: tr.demuxChannelCount }));
    }
    if (tr.external) parts.push(t('tracksPopover.externalTag'));
    return parts.length > 0
      ? parts.join(' · ')
      : t('tracksPopover.trackFallback', { id: tr.id });
  };

  return (
    <div
      role="dialog"
      aria-label={t('tracksPopover.title')}
      className="cinema-popover cinema-scroll absolute bottom-[4.75rem] end-0 z-50 w-76 max-h-[min(30rem,calc(100vh-10rem))] overflow-y-auto rounded-xl p-3 shadow-2xl space-y-2.5"
    >
      <div className="flex items-center justify-between border-b border-white/8 pb-2">
        <h3 className="text-xs font-semibold text-zinc-100">
          {t('tracksPopover.title')}
        </h3>
        <button
          type="button"
          onClick={onClose}
          aria-label={t('drawer.close')}
          className="flex h-6 w-6 items-center justify-center rounded text-zinc-400 hover:bg-white/10 hover:text-white cursor-pointer"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      </div>

      {/* Audio Track Selector */}
      <section className="space-y-1.5">
        <div className="flex items-center gap-1.5 text-[11px] font-medium text-zinc-400">
          <Volume2 className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{t('tracksPopover.audioHeading')}</span>
        </div>
        {audioTracks.length === 0 ? (
          <p className="text-[11px] text-zinc-500 px-1">
            {t('tracksPopover.noneAvailable')}
          </p>
        ) : (
          <div className="space-y-1">
            {audioTracks.map((tr) => {
              const selected = audioTrack === tr.id || (audioTrack === null && tr.selected);
              return (
                <button
                  key={`a-${tr.id}`}
                  type="button"
                  disabled={disabled}
                  onClick={() => onSelectAudio(tr.id)}
                  className={`flex w-full items-center justify-between rounded-md border px-2.5 py-1.5 text-start text-[11px] transition-colors cursor-pointer ${
                    selected
                      ? 'border-[#E11D48]/60 bg-[#E11D48]/15 text-white'
                      : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
                  }`}
                >
                  <span className="truncate">{formatTrackLabel(tr)}</span>
                </button>
              );
            })}
          </div>
        )}
      </section>

      {/* Primary Subtitle Selector */}
      <section className="space-y-1.5 border-t border-white/8 pt-2.5">
        <div className="flex items-center gap-1.5 text-[11px] font-medium text-zinc-400">
          <Subtitles className="h-3.5 w-3.5" aria-hidden="true" />
          <span>{t('tracksPopover.primarySubHeading')}</span>
        </div>
        <div className="space-y-1">
          <button
            type="button"
            disabled={disabled}
            onClick={() => onSelectPrimarySub(null)}
            className={`flex w-full items-center rounded-md border px-2.5 py-1.5 text-start text-[11px] cursor-pointer ${
              subtitleTrack === null
                ? 'border-[#E11D48]/60 bg-[#E11D48]/15 text-white'
                : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
            }`}
          >
            {t('tracksPopover.off')}
          </button>
          {subTracks.map((tr) => {
            const selected = subtitleTrack === tr.id;
            return (
              <button
                key={`s1-${tr.id}`}
                type="button"
                disabled={disabled}
                onClick={() => onSelectPrimarySub(tr.id)}
                className={`flex w-full items-center rounded-md border px-2.5 py-1.5 text-start text-[11px] cursor-pointer ${
                  selected
                    ? 'border-[#E11D48]/60 bg-[#E11D48]/15 text-white'
                    : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
                }`}
              >
                <span className="truncate">{formatTrackLabel(tr)}</span>
              </button>
            );
          })}
        </div>
      </section>

      {/* Secondary Dual Subtitle Selector */}
      <section className="space-y-1.5 border-t border-white/8 pt-2.5">
        <div className="flex items-center gap-1.5 text-[11px] font-medium text-zinc-400">
          <Subtitles className="h-3.5 w-3.5 text-[#F59E0B]" aria-hidden="true" />
          <span>{t('tracksPopover.secondarySubHeading')}</span>
        </div>
        <div className="space-y-1">
          <button
            type="button"
            disabled={disabled}
            onClick={() => onSelectSecondarySub(null)}
            className={`flex w-full items-center rounded-md border px-2.5 py-1.5 text-start text-[11px] cursor-pointer ${
              secondarySubtitleTrack === null
                ? 'border-[#F59E0B]/60 bg-[#F59E0B]/15 text-white'
                : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
            }`}
          >
            {t('tracksPopover.off')}
          </button>
          {subTracks.map((tr) => {
            const selected = secondarySubtitleTrack === tr.id;
            return (
              <button
                key={`s2-${tr.id}`}
                type="button"
                disabled={disabled}
                onClick={() => onSelectSecondarySub(tr.id)}
                className={`flex w-full items-center rounded-md border px-2.5 py-1.5 text-start text-[11px] cursor-pointer ${
                  selected
                    ? 'border-[#F59E0B]/60 bg-[#F59E0B]/15 text-white'
                    : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
                }`}
              >
                <span className="truncate">{formatTrackLabel(tr)}</span>
              </button>
            );
          })}
        </div>
      </section>

      {/* Subtitle Sync Offset ±50ms */}
      <section className="space-y-1.5 border-t border-white/8 pt-2.5">
        <div className="flex items-center justify-between text-[11px]">
          <span className="font-medium text-zinc-400">
            {t('tracksPopover.subDelayHeading')}
          </span>
          <span dir="ltr" className="font-mono tabular-nums text-zinc-200">
            {t('tracksPopover.subDelayValue', { ms: delayMs })}
          </span>
        </div>
        <div dir="ltr" className="grid grid-cols-3 gap-1.5">
          <button
            type="button"
            disabled={disabled}
            onClick={() => onAdjustSubDelay(subDelaySec - 0.05)}
            className="h-7 rounded-md border border-white/8 bg-white/[0.04] text-[11px] font-medium text-zinc-200 hover:bg-white/10 cursor-pointer"
          >
            {t('tracksPopover.subDelayMinus')}
          </button>
          <button
            type="button"
            disabled={disabled}
            onClick={() => onAdjustSubDelay(0)}
            className="h-7 rounded-md border border-white/8 bg-white/[0.04] text-[11px] font-medium text-zinc-300 hover:bg-white/10 cursor-pointer"
          >
            {t('tracksPopover.subDelayReset')}
          </button>
          <button
            type="button"
            disabled={disabled}
            onClick={() => onAdjustSubDelay(subDelaySec + 0.05)}
            className="h-7 rounded-md border border-white/8 bg-white/[0.04] text-[11px] font-medium text-zinc-200 hover:bg-white/10 cursor-pointer"
          >
            {t('tracksPopover.subDelayPlus')}
          </button>
        </div>
        <p className="text-[10px] text-zinc-500">
          {t('tracksPopover.subToggleHint')}
        </p>
      </section>
    </div>
  );
}
