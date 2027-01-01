import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Activity,
  AlertTriangle,
  EyeOff,
  Film,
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
  hasMedia: boolean;
  title: string | null;
  diagnostics: DiagnosticReport | null;
  showDrawer: boolean;
  showDiagnostics: boolean;
  onToggleDrawer: () => void;
  onToggleDiagnostics: () => void;
  onToggleZen: () => void;
  onTogglePip: () => void;
}

export function TitleBar({
  visible,
  isPip,
  hasMedia,
  title,
  diagnostics,
  showDrawer,
  showDiagnostics,
  onToggleDrawer,
  onToggleDiagnostics,
  onToggleZen,
  onTogglePip,
}: TitleBarProps) {
  const { t, locale, setLocale } = useI18n();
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
        className="flex items-center gap-1.5 shrink-0"
      >
        {!isPip && (
          <>
            {/* Crystal-clear segmented EN | ع toggle highlighting the active language */}
            <div
              role="group"
              dir="ltr"
              aria-label={t('titlebar.languageGroup')}
              className="flex h-7 items-center rounded-md border border-white/10 bg-[#18181F]/90 p-0.5"
            >
              <button
                type="button"
                aria-pressed={locale === 'en'}
                aria-label={t('titlebar.languageEnLabel')}
                onClick={() => setLocale('en')}
                className={`h-6 rounded px-2 text-[11px] font-semibold transition-colors cursor-pointer ${
                  locale === 'en'
                    ? 'bg-zinc-100 text-zinc-950'
                    : 'text-zinc-400 hover:text-zinc-100'
                }`}
              >
                {t('titlebar.languageEn')}
              </button>
              <button
                type="button"
                aria-pressed={locale === 'ar'}
                aria-label={t('titlebar.languageArLabel')}
                onClick={() => setLocale('ar')}
                className={`h-6 rounded px-2 text-[11px] font-semibold transition-colors cursor-pointer ${
                  locale === 'ar'
                    ? 'bg-zinc-100 text-zinc-950'
                    : 'text-zinc-400 hover:text-zinc-100'
                }`}
              >
                {t('titlebar.languageAr')}
              </button>
            </div>

            {/* Sleek compact green dot when healthy; expands into amber pill only on warning/error */}
            {isReady ? (
              <button
                type="button"
                onClick={onToggleDiagnostics}
                aria-pressed={showDiagnostics}
                aria-label={t('titlebar.diagnosticsReadyLabel')}
                title={t('titlebar.engineReadyTooltip')}
                className={`flex h-7 w-7 items-center justify-center rounded-md transition-colors cursor-pointer ${
                  showDiagnostics
                    ? 'bg-white/15'
                    : 'hover:bg-white/10'
                }`}
              >
                <span
                  aria-hidden="true"
                  className="h-2 w-2 rounded-full bg-emerald-400"
                />
              </button>
            ) : (
              <button
                type="button"
                onClick={onToggleDiagnostics}
                aria-pressed={showDiagnostics}
                aria-label={t('titlebar.diagnosticsOfflineLabel')}
                className="flex h-7 items-center gap-1.5 rounded-md border border-[#F59E0B]/40 bg-[#F59E0B]/12 px-2 text-[11px] font-medium text-[#F59E0B] hover:bg-[#F59E0B]/20 transition-colors cursor-pointer"
              >
                <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
                <span className="hidden sm:inline">{t('titlebar.engineOffline')}</span>
                <Activity className="h-3 w-3 opacity-75" aria-hidden="true" />
              </button>
            )}

            {hasMedia && (
              <button
                type="button"
                onClick={onToggleZen}
                aria-label={t('controls.zenEnter')}
                title={t('controls.zenEnter')}
                className="flex h-8 w-8 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
              >
                <EyeOff className="h-4 w-4" aria-hidden="true" />
              </button>
            )}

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
            <div className="mx-0.5 h-4 w-px bg-white/10" aria-hidden="true" />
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
