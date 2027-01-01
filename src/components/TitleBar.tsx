import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Activity,
  AlertTriangle,
  CheckCircle2,
  Film,
  Languages,
  Minus,
  PanelRight,
  PictureInPicture2,
  Square,
  X,
} from 'lucide-react';
import { useI18n } from '../i18n';
import type { DiagnosticReport } from '../types';

interface TitleBarProps {
  visible: boolean;
  isPip: boolean;
  title: string | null;
  diagnostics: DiagnosticReport | null;
  showDrawer: boolean;
  showDiagnostics: boolean;
  onToggleDrawer: () => void;
  onToggleDiagnostics: () => void;
  onTogglePip: () => void;
}

export function TitleBar({
  visible,
  isPip,
  title,
  diagnostics,
  showDrawer,
  showDiagnostics,
  onToggleDrawer,
  onToggleDiagnostics,
  onTogglePip,
}: TitleBarProps) {
  const { t, toggleLocale } = useI18n();
  const isReady = diagnostics?.readyForPlayback ?? false;

  const handleMinimize = () => {
    void getCurrentWindow().minimize();
  };
  const handleToggleMaximize = () => {
    void getCurrentWindow().toggleMaximize();
  };
  const handleClose = () => {
    void getCurrentWindow().close();
  };

  return (
    <header
      className={`cinema-scrim-top fixed inset-x-0 top-0 z-30 flex items-center justify-between px-3 transition-opacity duration-200 ${
        isPip ? 'h-9' : 'h-12'
      } ${
        visible
          ? 'opacity-100 pointer-events-auto'
          : 'opacity-0 pointer-events-none'
      }`}
    >
      <div
        data-tauri-drag-region
        className="flex min-w-0 flex-1 items-center gap-2.5 pe-3 h-full"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 shrink-0 text-[#E11D48]"
        >
          <Film className="h-4 w-4" aria-hidden="true" />
          <span
            data-tauri-drag-region
            className={`font-semibold tracking-tight text-zinc-100 ${isPip ? 'text-[11px]' : 'text-xs'}`}
          >
            {t('app.name')}
          </span>
        </div>

        {!isPip && title && (
          <span
            data-tauri-drag-region
            className="truncate text-xs text-zinc-300 border-s border-white/15 ps-2.5"
          >
            {title}
          </span>
        )}
      </div>

      <nav
        aria-label={t('titlebar.windowActions')}
        className="flex items-center gap-1 shrink-0"
      >
        {!isPip && (
          <>
            <button
              type="button"
              onClick={toggleLocale}
              aria-label={t('titlebar.languageToggle')}
              className="flex h-7 items-center gap-1 rounded-md border border-white/10 bg-[#18181F]/80 px-2 text-[11px] font-semibold text-zinc-200 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <Languages className="h-3.5 w-3.5 text-zinc-400" aria-hidden="true" />
              <span>{t('titlebar.languageShort')}</span>
            </button>

            <button
              type="button"
              onClick={onToggleDiagnostics}
              aria-pressed={showDiagnostics}
              aria-label={
                isReady
                  ? t('titlebar.diagnosticsReadyLabel')
                  : t('titlebar.diagnosticsOfflineLabel')
              }
              className={`flex h-7 items-center gap-1.5 rounded-md border px-2 text-[11px] font-medium transition-colors cursor-pointer ${
                isReady
                  ? 'border-emerald-500/30 bg-emerald-500/12 text-emerald-300 hover:bg-emerald-500/20'
                  : 'border-[#F59E0B]/40 bg-[#F59E0B]/12 text-[#F59E0B] hover:bg-[#F59E0B]/20'
              }`}
            >
              {isReady ? (
                <CheckCircle2 className="h-3.5 w-3.5" aria-hidden="true" />
              ) : (
                <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
              )}
              <span className="hidden lg:inline">
                {isReady ? t('titlebar.engineReady') : t('titlebar.engineOffline')}
              </span>
              <Activity className="h-3 w-3 opacity-75" aria-hidden="true" />
            </button>

            <button
              type="button"
              onClick={onToggleDrawer}
              aria-pressed={showDrawer}
              aria-label={t('titlebar.toggleDrawer')}
              className={`flex h-8 w-8 items-center justify-center rounded-md transition-colors cursor-pointer ${
                showDrawer
                  ? 'bg-white/15 text-white'
                  : 'text-zinc-300 hover:bg-white/10 hover:text-white'
              }`}
            >
              <PanelRight className="h-4 w-4 rtl:scale-x-[-1]" aria-hidden="true" />
            </button>
          </>
        )}

        <button
          type="button"
          onClick={onTogglePip}
          aria-pressed={isPip}
          aria-label={isPip ? t('titlebar.exitPip') : t('titlebar.togglePip')}
          className={`flex h-7 w-7 items-center justify-center rounded-md transition-colors cursor-pointer ${
            isPip
              ? 'bg-[#E11D48]/25 text-white'
              : 'text-zinc-300 hover:bg-white/10 hover:text-white'
          }`}
        >
          <PictureInPicture2 className="h-3.5 w-3.5" aria-hidden="true" />
        </button>

        {!isPip && (
          <>
            <div className="mx-1 h-4 w-px bg-white/10" aria-hidden="true" />
            <button
              type="button"
              onClick={handleMinimize}
              aria-label={t('titlebar.minimize')}
              className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={handleToggleMaximize}
              aria-label={t('titlebar.maximize')}
              className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <Square className="h-3 w-3" aria-hidden="true" />
            </button>
          </>
        )}

        <button
          type="button"
          onClick={handleClose}
          aria-label={t('titlebar.close')}
          className={`flex items-center justify-center rounded-md text-zinc-300 hover:bg-[#E11D48] hover:text-white transition-colors cursor-pointer ${
            isPip ? 'h-7 w-7' : 'h-8 w-8'
          }`}
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </nav>
    </header>
  );
}
