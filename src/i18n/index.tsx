import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import en from './en.json';
import ar from './ar.json';

export type Locale = 'en' | 'ar';
export type Direction = 'ltr' | 'rtl';

type Dict = typeof en;

const DICTIONARIES: Record<Locale, Dict> = { en, ar };

export type TranslationVars = Record<string, string | number>;

function lookup(dict: unknown, key: string): string | undefined {
  const parts = key.split('.');
  let current: unknown = dict;
  for (const part of parts) {
    if (current && typeof current === 'object' && part in (current as Record<string, unknown>)) {
      current = (current as Record<string, unknown>)[part];
    } else {
      return undefined;
    }
  }
  return typeof current === 'string' ? current : undefined;
}

export function translate(locale: Locale, key: string, vars?: TranslationVars): string {
  const raw = lookup(DICTIONARIES[locale], key) ?? lookup(DICTIONARIES.en, key) ?? key;
  if (!vars) return raw;
  return raw.replace(/\{(\w+)\}/g, (_, token: string) =>
    token in vars ? String(vars[token]) : `{${token}}`
  );
}

interface I18nContextValue {
  locale: Locale;
  dir: Direction;
  setLocale: (locale: Locale) => void;
  toggleLocale: () => void;
  t: (key: string, vars?: TranslationVars) => string;
}

const I18nContext = createContext<I18nContextValue | null>(null);

interface I18nProviderProps {
  initialLocale?: Locale;
  onLocaleChange?: (locale: Locale) => void;
  children: ReactNode;
}

function applyDocumentLocale(locale: Locale) {
  const dir: Direction = locale === 'ar' ? 'rtl' : 'ltr';
  document.documentElement.lang = locale;
  document.documentElement.dir = dir;
}

export function I18nProvider({
  initialLocale = 'en',
  onLocaleChange,
  children,
}: I18nProviderProps) {
  const [locale, setLocaleState] = useState<Locale>(initialLocale);
  const userToggledRef = useRef(false);
  const dir: Direction = locale === 'ar' ? 'rtl' : 'ltr';

  useEffect(() => {
    applyDocumentLocale(locale);
  }, [locale]);

  // Apply async persisted locale only if the user hasn't already switched manually.
  useEffect(() => {
    if (!userToggledRef.current) {
      applyDocumentLocale(initialLocale);
      setLocaleState(initialLocale);
    }
  }, [initialLocale]);

  const setLocale = useCallback(
    (next: Locale) => {
      userToggledRef.current = true;
      applyDocumentLocale(next);
      setLocaleState(next);
      onLocaleChange?.(next);
    },
    [onLocaleChange]
  );

  const toggleLocale = useCallback(() => {
    setLocale(locale === 'en' ? 'ar' : 'en');
  }, [locale, setLocale]);

  const t = useCallback(
    (key: string, vars?: TranslationVars) => translate(locale, key, vars),
    [locale]
  );

  const value = useMemo<I18nContextValue>(
    () => ({ locale, dir, setLocale, toggleLocale, t }),
    [locale, dir, setLocale, toggleLocale, t]
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext);
  if (!ctx) {
    throw new Error('useI18n must be used inside I18nProvider');
  }
  return ctx;
}
