export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return '00:00';
  const total = Math.floor(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const mm = String(m).padStart(2, '0');
  const ss = String(s).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function formatSpeed(speed: number): string {
  if (!Number.isFinite(speed)) return '1';
  const rounded = Math.round(speed * 100) / 100;
  return Number.isInteger(rounded) ? String(rounded) : String(rounded);
}

export function stepSpeed(current: number, direction: 1 | -1): number {
  const presets = [...SPEED_OPTIONS];
  if (direction === 1) {
    for (const p of presets) {
      if (p > current + 0.001) return p;
    }
    return presets[presets.length - 1];
  } else {
    for (let i = presets.length - 1; i >= 0; i--) {
      if (presets[i] < current - 0.001) return presets[i];
    }
    return 0.25;
  }
}

export function snapBucketSec(timestampSec: number): number {
  if (!Number.isFinite(timestampSec) || timestampSec <= 0) return 0;
  return Math.floor(timestampSec / 5) * 5;
}

export const SPEED_OPTIONS = [0.5, 1, 1.25, 1.5, 2, 3, 4, 6, 8] as const;
export const BOOST_SPEED_OPTIONS = [2, 4] as const;
export const VIDEO_EXTENSIONS = new Set([
  'mp4', 'mkv', 'avi', 'mov', 'webm', 'm4v', 'wmv', 'flv', 'ts', 'm2ts', 'mpg', 'mpeg', 'ogv', '3gp',
  'mp3', 'flac', 'wav', 'opus',
]);
