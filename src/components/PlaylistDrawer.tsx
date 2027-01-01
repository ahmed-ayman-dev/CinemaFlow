import { useState, type FormEvent } from 'react';
import {
  Bookmark,
  Clock,
  FolderOpen,
  ListVideo,
  Play,
  Trash2,
  X,
} from 'lucide-react';
import { useI18n } from '../i18n';
import { formatTime } from '../lib/format';
import type { BookmarkEntry, PlaylistItem, WatchHistoryEntry } from '../types';

export type DrawerTab = 'playlist' | 'bookmarks' | 'history';

interface PlaylistDrawerProps {
  activeTab: DrawerTab;
  currentPathHash: string | null;
  hasMedia: boolean;
  playlist: PlaylistItem[];
  bookmarks: BookmarkEntry[];
  history: WatchHistoryEntry[];
  onTabChange: (tab: DrawerTab) => void;
  onSelectFile: (filePath: string) => void;
  onOpenFolder: () => void;
  onAddBookmark: (label: string) => void;
  onSeekTo: (sec: number) => void;
  onDeleteBookmark: (id: number) => void;
  onDeleteHistory: (pathHash: string) => void;
  onClose: () => void;
}

export function PlaylistDrawer({
  activeTab,
  currentPathHash,
  hasMedia,
  playlist,
  bookmarks,
  history,
  onTabChange,
  onSelectFile,
  onOpenFolder,
  onAddBookmark,
  onSeekTo,
  onDeleteBookmark,
  onDeleteHistory,
  onClose,
}: PlaylistDrawerProps) {
  const { t } = useI18n();
  const [bookmarkNote, setBookmarkNote] = useState('');

  const handleBookmarkSubmit = (e: FormEvent) => {
    e.preventDefault();
    onAddBookmark(bookmarkNote);
    setBookmarkNote('');
  };

  const relativeLabel = (unixSec: number) => {
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
    if (diff < 60) return t('drawer.justNow');
    if (diff < 3600) return t('drawer.minutesAgo', { count: Math.floor(diff / 60) });
    if (diff < 86400) return t('drawer.hoursAgo', { count: Math.floor(diff / 3600) });
    return t('drawer.daysAgo', { count: Math.floor(diff / 86400) });
  };

  return (
    <aside
      aria-label={t('drawer.regionLabel')}
      className="cinema-drawer fixed top-12 bottom-0 end-0 z-30 flex w-[300px] max-w-[85vw] flex-col border-s shadow-2xl"
    >
      {/* Header + tabs */}
      <div className="flex items-center justify-between border-b border-white/8 px-3 py-2.5">
        <div role="tablist" className="flex items-center gap-1">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'playlist'}
            onClick={() => onTabChange('playlist')}
            className={`flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px] font-medium transition-colors cursor-pointer ${
              activeTab === 'playlist'
                ? 'bg-white/12 text-white'
                : 'text-zinc-400 hover:bg-white/6 hover:text-zinc-200'
            }`}
          >
            <ListVideo className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t('drawer.tabPlaylist')}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'bookmarks'}
            onClick={() => onTabChange('bookmarks')}
            className={`flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px] font-medium transition-colors cursor-pointer ${
              activeTab === 'bookmarks'
                ? 'bg-white/12 text-white'
                : 'text-zinc-400 hover:bg-white/6 hover:text-zinc-200'
            }`}
          >
            <Bookmark className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t('drawer.tabBookmarks')}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'history'}
            onClick={() => onTabChange('history')}
            className={`flex h-7 items-center gap-1.5 rounded-md px-2 text-[11px] font-medium transition-colors cursor-pointer ${
              activeTab === 'history'
                ? 'bg-white/12 text-white'
                : 'text-zinc-400 hover:bg-white/6 hover:text-zinc-200'
            }`}
          >
            <Clock className="h-3.5 w-3.5" aria-hidden="true" />
            <span>{t('drawer.tabHistory')}</span>
          </button>
        </div>

        <button
          type="button"
          onClick={onClose}
          aria-label={t('drawer.close')}
          className="flex h-7 w-7 items-center justify-center rounded-md text-zinc-400 hover:bg-white/10 hover:text-white cursor-pointer"
        >
          <X className="h-4 w-4" aria-hidden="true" />
        </button>
      </div>

      {/* Body */}
      <div className="cinema-scroll flex-1 overflow-y-auto p-3 pb-24 space-y-2">
        {activeTab === 'playlist' && (
          <>
            <div className="flex items-center justify-between px-0.5 pb-1">
              <span className="text-[11px] text-zinc-400 tabular-nums">
                {t('drawer.itemCount', { count: playlist.length })}
              </span>
              <button
                type="button"
                onClick={onOpenFolder}
                className="flex items-center gap-1 rounded-md border border-white/8 bg-white/[0.04] px-2 py-1 text-[11px] text-zinc-200 hover:bg-white/10 cursor-pointer"
              >
                <FolderOpen className="h-3 w-3 text-[#E11D48]" aria-hidden="true" />
                <span>{t('drawer.openFolderAction')}</span>
              </button>
            </div>

            {playlist.length === 0 ? (
              <p className="py-8 text-center text-xs text-zinc-500">
                {t('drawer.emptyPlaylist')}
              </p>
            ) : (
              <ul className="space-y-1.5">
                {playlist.map((item) => {
                  const isCurrent = item.pathHash === currentPathHash;
                  const pct =
                    item.durationSec > 0
                      ? Math.min(100, Math.round((item.lastPosSec / item.durationSec) * 100))
                      : 0;
                  return (
                    <li key={item.pathHash}>
                      <button
                        type="button"
                        onClick={() => onSelectFile(item.filePath)}
                        className={`group w-full rounded-lg border p-2.5 text-start transition-colors cursor-pointer ${
                          isCurrent
                            ? 'border-[#E11D48]/50 bg-[#E11D48]/12'
                            : 'border-white/8 bg-white/[0.02] hover:bg-white/[0.07]'
                        }`}
                      >
                        <div className="flex items-center justify-between gap-2">
                          <span className="truncate text-xs font-medium text-zinc-100">
                            {item.title}
                          </span>
                          {isCurrent ? (
                            <span className="shrink-0 rounded bg-[#E11D48] px-1.5 py-0.5 text-[9px] font-semibold uppercase text-white">
                              {t('drawer.nowPlaying')}
                            </span>
                          ) : (
                            <Play
                              className="h-3 w-3 shrink-0 text-zinc-400 group-hover:text-white"
                              aria-hidden="true"
                            />
                          )}
                        </div>
                        {item.durationSec > 0 && (
                          <>
                            <div
                              dir="ltr"
                              className="mt-1 flex justify-between text-[10px] tabular-nums text-zinc-400"
                            >
                              <span>{formatTime(item.lastPosSec)}</span>
                              <span>{formatTime(item.durationSec)}</span>
                            </div>
                            <div dir="ltr" className="mt-1 h-1 w-full overflow-hidden rounded-full bg-white/10">
                              <div
                                className="h-full rounded-full bg-[#E11D48]"
                                style={{ width: `${pct}%` }}
                              />
                            </div>
                          </>
                        )}
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </>
        )}

        {activeTab === 'bookmarks' && (
          <>
            {hasMedia && (
              <form onSubmit={handleBookmarkSubmit} className="flex gap-1.5 pb-2">
                <input
                  type="text"
                  value={bookmarkNote}
                  onChange={(e) => setBookmarkNote(e.target.value)}
                  placeholder={t('drawer.bookmarkPlaceholder')}
                  className="min-w-0 flex-1 rounded-md border border-white/10 bg-[#09090B] px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500"
                />
                <button
                  type="submit"
                  aria-label={t('drawer.addBookmarkAction')}
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md bg-[#F59E0B] text-zinc-950 hover:bg-[#fbbf24] cursor-pointer"
                >
                  <Bookmark className="h-3.5 w-3.5" aria-hidden="true" />
                </button>
              </form>
            )}

            {bookmarks.length === 0 ? (
              <p className="py-8 text-center text-xs text-zinc-500">
                {t('drawer.emptyBookmarks')}
              </p>
            ) : (
              <ul className="space-y-1.5">
                {bookmarks.map((bm) => (
                  <li
                    key={bm.id}
                    className="flex items-center gap-1 rounded-lg border border-white/8 bg-white/[0.03] p-1.5"
                  >
                    <button
                      type="button"
                      onClick={() => onSeekTo(bm.timestampSec)}
                      className="flex min-w-0 flex-1 items-center gap-2 rounded px-1.5 py-1 text-start hover:bg-white/8 cursor-pointer"
                    >
                      <span
                        dir="ltr"
                        className="shrink-0 rounded bg-[#F59E0B]/20 px-1.5 py-0.5 text-[10px] font-semibold tabular-nums text-[#F59E0B]"
                      >
                        {formatTime(bm.timestampSec)}
                      </span>
                      <span className="truncate text-xs text-zinc-200">
                        {bm.label ||
                          t('drawer.bookmarkDefault', { time: formatTime(bm.timestampSec) })}
                      </span>
                    </button>
                    <button
                      type="button"
                      onClick={() => onDeleteBookmark(bm.id)}
                      aria-label={t('drawer.deleteBookmark')}
                      className="flex h-7 w-7 shrink-0 items-center justify-center rounded text-zinc-500 hover:bg-white/10 hover:text-[#E11D48] cursor-pointer"
                    >
                      <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}

        {activeTab === 'history' && (
          <>
            {history.length === 0 ? (
              <p className="py-8 text-center text-xs text-zinc-500">
                {t('drawer.emptyHistory')}
              </p>
            ) : (
              <ul className="space-y-1.5">
                {history.map((entry) => {
                  const pct =
                    entry.durationSec > 0
                      ? Math.min(100, Math.round((entry.lastPosSec / entry.durationSec) * 100))
                      : 0;
                  return (
                    <li
                      key={entry.pathHash}
                      className="flex items-start gap-1 rounded-lg border border-white/8 bg-white/[0.02] p-1.5"
                    >
                      <button
                        type="button"
                        onClick={() => onSelectFile(entry.filePath)}
                        className="min-w-0 flex-1 rounded p-1.5 text-start hover:bg-white/8 cursor-pointer"
                      >
                        <p className="truncate text-xs font-medium text-zinc-100">
                          {entry.title}
                        </p>
                        <div className="mt-1 flex items-center justify-between text-[10px] text-zinc-400">
                          <span dir="ltr" className="tabular-nums">
                            {formatTime(entry.lastPosSec)}
                            {entry.durationSec > 0 ? ` / ${formatTime(entry.durationSec)}` : ''}
                          </span>
                          <span>{relativeLabel(entry.updatedAt)}</span>
                        </div>
                        {entry.durationSec > 0 && (
                          <div dir="ltr" className="mt-1 h-1 w-full overflow-hidden rounded-full bg-white/10">
                            <div
                              className="h-full rounded-full bg-[#E11D48]"
                              style={{ width: `${pct}%` }}
                            />
                          </div>
                        )}
                      </button>
                      <button
                        type="button"
                        onClick={() => onDeleteHistory(entry.pathHash)}
                        aria-label={t('drawer.deleteHistory')}
                        className="mt-1 flex h-7 w-7 shrink-0 items-center justify-center rounded text-zinc-500 hover:bg-white/10 hover:text-[#E11D48] cursor-pointer"
                      >
                        <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}
          </>
        )}
      </div>
    </aside>
  );
}
