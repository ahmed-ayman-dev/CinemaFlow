import { AlertTriangle, CheckCircle2, RefreshCw, X } from 'lucide-react';
import { useI18n } from '../i18n';
import type { DiagnosticReport } from '../types';

interface DiagnosticsPanelProps {
  diagnostics: DiagnosticReport | null;
  onRefresh: () => void;
  onClose: () => void;
}

function StatusRow({
  label,
  ok,
  detail,
}: {
  label: string;
  ok: boolean;
  detail: string;
}) {
  return (
    <div className="flex items-start justify-between gap-3 py-1.5 border-b border-white/8 last:border-b-0">
      <div className="flex items-center gap-2 min-w-0">
        {ok ? (
          <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-400" aria-hidden="true" />
        ) : (
          <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-[#F59E0B]" aria-hidden="true" />
        )}
        <span className="text-xs font-medium text-zinc-200">{label}</span>
      </div>
      <span
        dir="ltr"
        className="text-[11px] font-mono text-zinc-300 text-right break-all max-w-[60%]"
      >
        {detail}
      </span>
    </div>
  );
}

export function DiagnosticsPanel({
  diagnostics,
  onRefresh,
  onClose,
}: DiagnosticsPanelProps) {
  const { t } = useI18n();

  return (
    <aside
      aria-label={t('diagnostics.regionLabel')}
      className="cinema-popover cinema-scroll fixed top-14 end-3 z-40 w-[min(28rem,calc(100vw-1.5rem))] max-h-[calc(100vh-8rem)] overflow-y-auto rounded-xl p-4 shadow-2xl"
    >
      <div className="flex items-center justify-between mb-3">
        <h2 className="text-sm font-semibold text-zinc-100">
          {t('diagnostics.title')}
        </h2>
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={onRefresh}
            aria-label={t('diagnostics.refresh')}
            className="flex h-7 w-7 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white cursor-pointer"
          >
            <RefreshCw className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={t('diagnostics.close')}
            className="flex h-7 w-7 items-center justify-center rounded-md text-zinc-300 hover:bg-white/10 hover:text-white cursor-pointer"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>
      </div>

      {!diagnostics ? (
        <p className="text-xs text-zinc-400">{t('diagnostics.loading')}</p>
      ) : (
        <div className="space-y-3">
          {!diagnostics.mpv.loaded && (
            <div
              role="alert"
              className="rounded-lg border border-[#F59E0B]/35 bg-[#F59E0B]/10 p-3 text-xs text-amber-100 space-y-1.5"
            >
              <p className="font-semibold">
                {diagnostics.mpv.osErrorCode !== null
                  ? t('diagnostics.dllErrorTitleWithCode', {
                      kind: diagnostics.mpv.errorKind,
                      code: diagnostics.mpv.osErrorCode,
                    })
                  : t('diagnostics.dllErrorTitle', {
                      kind: diagnostics.mpv.errorKind,
                    })}
              </p>
              {diagnostics.mpv.errorMessage && (
                <p dir="ltr" className="font-mono text-[11px] text-amber-200/90 break-words">
                  {diagnostics.mpv.errorMessage}
                </p>
              )}
              {diagnostics.mpv.recommendations.length > 0 && (
                <ul className="list-disc ps-4 space-y-0.5 text-[11px] text-amber-100/90">
                  {diagnostics.mpv.recommendations.map((rec, i) => (
                    <li key={i}>{rec}</li>
                  ))}
                </ul>
              )}
            </div>
          )}

          <div className="rounded-lg bg-[#09090B]/70 border border-white/8 px-3 py-1">
            <StatusRow
              label={t('diagnostics.rowMpv')}
              ok={diagnostics.mpv.loaded}
              detail={
                diagnostics.mpv.loaded
                  ? diagnostics.mpv.apiVersion
                    ? t('diagnostics.rowMpvLoaded', { version: diagnostics.mpv.apiVersion })
                    : t('diagnostics.rowMpvGeneric')
                  : diagnostics.mpv.errorKind
              }
            />
            <StatusRow
              label={t('diagnostics.rowHwnd')}
              ok={diagnostics.childHwnd !== null}
              detail={
                diagnostics.childHwnd !== null
                  ? `0x${diagnostics.childHwnd.toString(16).toUpperCase()}`
                  : diagnostics.childHwndError ?? t('diagnostics.unavailable')
              }
            />
            <StatusRow
              label={t('diagnostics.rowDb')}
              ok={diagnostics.dbError === null}
              detail={
                diagnostics.dbJournalMode
                  ? t('diagnostics.rowDbMode', {
                      mode: diagnostics.dbJournalMode.toUpperCase(),
                    })
                  : diagnostics.dbError ?? t('diagnostics.unavailable')
              }
            />
            <StatusRow
              label={t('diagnostics.rowDllGuard')}
              ok={diagnostics.guards.dllSecurityEnabled}
              detail={
                diagnostics.guards.dllSecurityEnabled
                  ? t('diagnostics.rowDllGuardOn')
                  : diagnostics.guards.dllSecurityError ?? t('diagnostics.disabled')
              }
            />
            <StatusRow
              label={t('diagnostics.rowEcoQos')}
              ok={diagnostics.guards.ecoqosOptOut}
              detail={
                diagnostics.guards.ecoqosOptOut
                  ? t('diagnostics.rowEcoQosOn')
                  : diagnostics.guards.ecoqosError ?? t('diagnostics.disabled')
              }
            />
            <StatusRow
              label={t('diagnostics.rowWebViewEnv')}
              ok={diagnostics.guards.webview2BackgroundEnv === '00FFFFFF'}
              detail={diagnostics.guards.webview2BackgroundEnv ?? t('diagnostics.unset')}
            />
          </div>

          {diagnostics.dbPath && (
            <div className="space-y-1">
              <p className="text-[11px] font-medium text-zinc-400">
                {t('diagnostics.dbFileHeading')}
              </p>
              <p dir="ltr" className="font-mono text-[11px] text-zinc-300 break-all">
                {diagnostics.dbPath}
              </p>
            </div>
          )}

          {diagnostics.mpv.attemptedPaths.length > 0 && (
            <div className="space-y-1">
              <p className="text-[11px] font-medium text-zinc-400">
                {t('diagnostics.attemptedPathsHeading')}
              </p>
              <ul dir="ltr" className="space-y-1 font-mono text-[10px] text-zinc-400 break-all">
                {diagnostics.mpv.attemptedPaths.map((p, idx) => (
                  <li key={idx}>{p}</li>
                ))}
              </ul>
            </div>
          )}
        </div>
      )}
    </aside>
  );
}
