import { AlertTriangle, CheckCircle2, FastForward, Mic, X } from 'lucide-react';
import { useI18n } from '../i18n';
import { BOOST_SPEED_OPTIONS, formatSpeed, SPEED_OPTIONS } from '../lib/format';
import type { EngineTelemetry } from '../types';
import { RangeSlider } from './RangeSlider';

interface SpeedPopoverProps {
  speed: number;
  boostTarget: number;
  telemetry: EngineTelemetry | null;
  disabled: boolean;
  onSetSpeed: (speed: number) => void;
  onToggleVoiceClarity: (enabled: boolean) => void;
  onToggleSilenceSkip: (enabled: boolean) => void;
  onSetBoostTarget: (speed: number) => void;
  onClose: () => void;
}

export function SpeedPopover({
  speed,
  boostTarget,
  telemetry,
  disabled,
  onSetSpeed,
  onToggleVoiceClarity,
  onToggleSilenceSkip,
  onSetBoostTarget,
  onClose,
}: SpeedPopoverProps) {
  const { t } = useI18n();
  const voiceClarity = telemetry?.voiceClarity ?? false;
  const silenceSkip = telemetry?.silenceSkipEnabled ?? false;
  const fallbackActive = telemetry?.fallbackActive ?? false;

  return (
    <div
      role="dialog"
      aria-label={t('speedPopover.title')}
      className="cinema-popover absolute bottom-[4.75rem] end-0 z-50 w-76 rounded-xl p-3.5 shadow-2xl space-y-3"
    >
      <div className="flex items-center justify-between border-b border-white/8 pb-2">
        <h3 className="text-xs font-semibold text-zinc-100">
          {t('speedPopover.title')}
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

      {/* Presets grid */}
      <div className="space-y-1.5">
        <p className="text-[11px] font-medium text-zinc-400">
          {t('speedPopover.presetsLabel')}
        </p>
        <div dir="ltr" className="grid grid-cols-5 gap-1">
          {SPEED_OPTIONS.map((preset) => {
            const active = Math.abs(speed - preset) < 0.01;
            const isFast = preset > 2;
            return (
              <button
                key={preset}
                type="button"
                disabled={disabled}
                onClick={() => onSetSpeed(preset)}
                className={`h-7 rounded-md text-[11px] font-semibold tabular-nums border transition-colors disabled:opacity-40 cursor-pointer ${
                  active
                    ? isFast
                      ? 'border-[#F59E0B] bg-[#F59E0B] text-zinc-950'
                      : 'border-[#E11D48] bg-[#E11D48] text-white'
                    : 'border-white/8 bg-white/[0.04] text-zinc-200 hover:bg-white/10'
                }`}
              >
                {`${preset}×`}
              </button>
            );
          })}
        </div>
      </div>

      {/* Fine slider 0.25x - 8.0x */}
      <div className="space-y-1">
        <div className="flex items-center justify-between text-[11px]">
          <span className="text-zinc-400">{t('speedPopover.fineSliderLabel')}</span>
          <span
            dir="ltr"
            className={`font-semibold tabular-nums ${speed > 2 ? 'text-[#F59E0B]' : 'text-zinc-100'}`}
          >
            {`${formatSpeed(speed)}×`}
          </span>
        </div>
        <RangeSlider
          id="speed-fine-slider"
          label={t('speedPopover.fineSliderLabel')}
          min={0.25}
          max={8.0}
          step={0.05}
          value={speed}
          valueText={t('speedPopover.fineSliderValue', { speed: formatSpeed(speed) })}
          disabled={disabled}
          variant={speed > 2 ? 'amber' : 'crimson'}
          forceLtr
          onChange={onSetSpeed}
        />
      </div>

      {/* Hold Space boost target */}
      <div className="flex items-center justify-between gap-2 pt-1 border-t border-white/8">
        <span className="text-[11px] text-zinc-300">
          {t('speedPopover.boostTargetLabel')}
        </span>
        <div dir="ltr" className="flex gap-1">
          {BOOST_SPEED_OPTIONS.map((opt) => (
            <button
              key={opt}
              type="button"
              onClick={() => onSetBoostTarget(opt)}
              aria-pressed={boostTarget === opt}
              className={`h-6 rounded px-2 text-[11px] font-semibold tabular-nums border cursor-pointer ${
                boostTarget === opt
                  ? 'border-[#F59E0B]/60 bg-[#F59E0B]/20 text-[#F59E0B]'
                  : 'border-white/8 bg-white/[0.03] text-zinc-300 hover:bg-white/10'
              }`}
            >
              {`${opt}×`}
            </button>
          ))}
        </div>
      </div>

      {/* Audio & Silence Skip toggles */}
      <div className="space-y-1.5 pt-1 border-t border-white/8">
        <button
          type="button"
          disabled={disabled}
          aria-pressed={voiceClarity}
          onClick={() => onToggleVoiceClarity(!voiceClarity)}
          className={`flex w-full items-start gap-2.5 rounded-lg border p-2 text-start transition-colors disabled:opacity-40 cursor-pointer ${
            voiceClarity
              ? 'border-[#E11D48]/50 bg-[#E11D48]/12'
              : 'border-white/8 bg-white/[0.03] hover:bg-white/[0.07]'
          }`}
        >
          <Mic
            className={`h-4 w-4 shrink-0 mt-0.5 ${voiceClarity ? 'text-[#E11D48]' : 'text-zinc-400'}`}
            aria-hidden="true"
          />
          <div className="min-w-0 flex-1">
            <p className="text-xs font-medium text-zinc-100">
              {t('speedPopover.voiceClarity')}
            </p>
            <p className="text-[10px] text-zinc-400">
              {t('speedPopover.voiceClarityHint')}
            </p>
          </div>
        </button>

        <button
          type="button"
          disabled={disabled}
          aria-pressed={silenceSkip}
          onClick={() => onToggleSilenceSkip(!silenceSkip)}
          className={`flex w-full items-start gap-2.5 rounded-lg border p-2 text-start transition-colors disabled:opacity-40 cursor-pointer ${
            silenceSkip
              ? 'border-[#F59E0B]/50 bg-[#F59E0B]/12'
              : 'border-white/8 bg-white/[0.03] hover:bg-white/[0.07]'
          }`}
        >
          <FastForward
            className={`h-4 w-4 shrink-0 mt-0.5 ${silenceSkip ? 'text-[#F59E0B]' : 'text-zinc-400'}`}
            aria-hidden="true"
          />
          <div className="min-w-0 flex-1">
            <p className="text-xs font-medium text-zinc-100">
              {t('speedPopover.silenceSkip')}
            </p>
            <p className="text-[10px] text-zinc-400">
              {t('speedPopover.silenceSkipHint')}
            </p>
          </div>
        </button>
      </div>

      {/* Hardware decode telemetry footer */}
      {telemetry && (
        <div
          className={`flex items-center gap-2 rounded-lg border px-2.5 py-1.5 text-[11px] ${
            fallbackActive
              ? 'border-[#F59E0B]/35 bg-[#F59E0B]/10 text-[#F59E0B]'
              : 'border-white/8 bg-white/[0.02] text-zinc-400'
          }`}
        >
          {fallbackActive ? (
            <AlertTriangle className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
          ) : (
            <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-400" aria-hidden="true" />
          )}
          <span className="truncate">
            {fallbackActive
              ? t('speedPopover.hwStatusSw', { drop: telemetry.dropRatePct.toFixed(1) })
              : t('speedPopover.hwStatusHw', { mode: telemetry.hwdecCurrent ?? telemetry.hwdecMode })}
          </span>
        </div>
      )}
    </div>
  );
}
