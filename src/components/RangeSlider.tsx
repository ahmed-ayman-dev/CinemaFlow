import type { CSSProperties, ChangeEvent, PointerEvent as ReactPointerEvent } from 'react';

interface RangeSliderProps {
  id: string;
  label: string;
  min: number;
  max: number;
  step?: number;
  value: number;
  valueText: string;
  disabled?: boolean;
  variant?: 'crimson' | 'subtle' | 'amber';
  forceLtr?: boolean;
  className?: string;
  onChange: (value: number) => void;
  onScrubStart?: () => void;
  onScrubEnd?: () => void;
}

export function RangeSlider({
  id,
  label,
  min,
  max,
  step = 0.1,
  value,
  valueText,
  disabled = false,
  variant = 'crimson',
  forceLtr = false,
  className = '',
  onChange,
  onScrubStart,
  onScrubEnd,
}: RangeSliderProps) {
  const safeMax = max > min ? max : min + 1;
  const clamped = Math.min(Math.max(value, min), safeMax);

  const style = {
    '--attr-min': String(min),
    '--attr-max': String(safeMax),
    '--control-value': String(clamped),
  } as CSSProperties;

  const handleChange = (e: ChangeEvent<HTMLInputElement>) => {
    const next = Number(e.target.value);
    if (Number.isFinite(next)) onChange(next);
  };

  const handlePointerDown = (_e: ReactPointerEvent<HTMLInputElement>) => {
    onScrubStart?.();
  };

  const handlePointerUp = (_e: ReactPointerEvent<HTMLInputElement>) => {
    onScrubEnd?.();
  };

  const variantClass =
    variant === 'subtle'
      ? 'cf-slider-subtle'
      : variant === 'amber'
        ? 'cf-slider-amber'
        : '';

  return (
    <div dir={forceLtr ? 'ltr' : undefined} className={`flex items-center ${className}`}>
      <label htmlFor={id} className="visually-hidden">
        {label}
      </label>
      <input
        id={id}
        type="range"
        min={min}
        max={safeMax}
        step={step}
        value={clamped}
        disabled={disabled}
        aria-valuetext={valueText}
        style={style}
        onChange={handleChange}
        onPointerDown={handlePointerDown}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerUp}
        className={`cf-slider ${variantClass}`}
      />
    </div>
  );
}
