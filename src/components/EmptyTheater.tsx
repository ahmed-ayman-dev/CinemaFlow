import { useState, type FormEvent } from 'react';
import {
  AlertTriangle,
  Clapperboard,
  FolderOpen,
  FolderPlus,
  Play,
} from 'lucide-react';
import { useI18n } from '../i18n';
import { formatTime } from '../lib/format';
import type { DiagnosticReport, WatchHistoryEntry } from '../types';

interface EmptyTheaterProps {
  diagnostics: DiagnosticReport | null;
  history: WatchHistoryEntry[];
  dragActive: boolean;
  onOpenFile: () => void;
  onOpenFolder: () => void;
  onLoadPath: (rawPath: string) => void;
}

export function EmptyTheater({
  diagnostics,
  history,
  dragActive,
  onOpenFile,
  onOpenFolder,
  onLoadPath,
}: EmptyTheaterProps) {
  const { t } = useI18n();
  const [pathInput, setPathInput] = useState('');

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (!pathInput.trim()) return;
    onLoadPath(pathInput);
    setPathInput('');
  };

  return (
    <section
      aria-label={t('empty.sectionLabel')}
      className="cinema-empty-canvas cinema-scroll flex h-full w-full flex-col items-center justify-center overflow-y-auto px-6 py-16"
    >
      <div className="w-full max-w-3xl space-y-6">
        {/* Drop Theater Card */}
        <div
          className={`rounded-2xl border p-8 text-center transition-colors ${
            dragActive
              ? 'border-[#E11D48] bg-[#E11D48]/10'
              : 'border-white/8 bg-[#121216]'
          }`}
        >
          <div className="mx-auto mb-4 flex h-14 w-14 items-center justify-center rounded-2xl bg-[#E11D48]/15 border border-[#E11D48]/30 text-[#E11D48]">
            <Clapperboard className="h-7 w-7" aria-hidden="true" />
          </div>
          <h1 className="text-xl font-semibold tracking-tight text-zinc-50">
            {dragActive ? t('empty.dropActive') : t('empty.dropHeadline')}
          </h1>
          <p className="mt-1.5 text-xs text-zinc-400">
            {t('empty.dropHint')}
          </p>

          {diagnostics && !diagnostics.mpv.loaded && (
            <div
              role="alert"
              className="mx-auto mt-4 flex max-w-lg items-start gap-2.5 rounded-lg border border-[#F59E0B]/35 bg-[#F59E0B]/10 p-3 text-start text-xs text-amber-100"
            >
              <AlertTriangle
                className="h-4 w-4 shrink-0 text-[#F59E0B] mt-0.5"
                aria-hidden="true"
              />
              <div className="space-y-0.5">
                <p className="font-semibold">{t('empty.dllMissingTitle')}</p>
                <p className="text-[11px] text-amber-200/85">
                  {t('empty.dllMissingBody')}
                </p>
              </div>
            </div>
          )}

          <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
            <button
              type="button"
              onClick={onOpenFile}
              className="flex h-10 items-center gap-2 rounded-lg bg-[#E11D48] px-5 text-sm font-semibold text-white hover:bg-[#f43f5e] transition-colors cursor-pointer"
            >
              <FolderOpen className="h-4 w-4" aria-hidden="true" />
              <span>{t('empty.openFile')}</span>
            </button>
            <button
              type="button"
              onClick={onOpenFolder}
              className="flex h-10 items-center gap-2 rounded-lg border border-white/10 bg-[#18181F] px-4 text-sm font-medium text-zinc-100 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <FolderPlus className="h-4 w-4 text-zinc-300" aria-hidden="true" />
              <span>{t('empty.openFolder')}</span>
            </button>
          </div>

          <form
            onSubmit={handleSubmit}
            className="mx-auto mt-5 max-w-md space-y-1.5 text-start"
          >
            <label
              htmlFor="direct-file-path"
              className="block text-[11px] font-medium text-zinc-400"
            >
              {t('empty.pathLabel')}
            </label>
            <div className="flex gap-2">
              <input
                id="direct-file-path"
                type="text"
                dir="ltr"
                value={pathInput}
                onChange={(e) => setPathInput(e.target.value)}
                placeholder={t('empty.pathPlaceholder')}
                className="min-w-0 flex-1 rounded-lg border border-white/10 bg-[#09090B] px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600"
              />
              <button
                type="submit"
                className="rounded-lg border border-white/10 bg-[#18181F] px-3.5 py-2 text-xs font-medium text-zinc-100 hover:bg-white/10 transition-colors cursor-pointer"
              >
                {t('empty.load')}
              </button>
            </div>
          </form>
        </div>

        {/* Recent History Grid */}
        <div className="space-y-2.5">
          <h2 className="text-xs font-semibold text-zinc-300 px-1">
            {t('empty.recentHeading')}
          </h2>

          {history.length === 0 ? (
            <p className="rounded-xl border border-white/8 bg-[#121216]/70 px-4 py-6 text-center text-xs text-zinc-500">
              {t('empty.noHistory')}
            </p>
          ) : (
            <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
              {history.slice(0, 6).map((item) => {
                const pct =
                  item.durationSec > 0
                    ? Math.min(100, Math.round((item.lastPosSec / item.durationSec) * 100))
                    : 0;
                return (
                  <button
                    key={item.pathHash}
                    type="button"
                    onClick={() => onLoadPath(item.filePath)}
                    className="group rounded-xl border border-white/8 bg-[#121216] p-3 text-start hover:border-white/18 hover:bg-[#18181F] transition-colors cursor-pointer"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="truncate text-xs font-medium text-zinc-100 group-hover:text-white">
                        {item.title}
                      </span>
                      <Play
                        className="h-3.5 w-3.5 shrink-0 text-[#E11D48] opacity-70 group-hover:opacity-100 mt-0.5"
                        aria-hidden="true"
                      />
                    </div>
                    <p
                      dir="ltr"
                      className="mt-1.5 text-[11px] tabular-nums text-zinc-400 text-start"
                    >
                      {t('empty.resumeAt', { time: formatTime(item.lastPosSec) })}
                      {item.lastSpeed !== 1 ? ` · ${item.lastSpeed}×` : ''}
                    </p>
                    {item.durationSec > 0 && (
                      <div dir="ltr" className="mt-2 h-1 w-full overflow-hidden rounded-full bg-white/10">
                        <div
                          className="h-full rounded-full bg-[#E11D48]"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
