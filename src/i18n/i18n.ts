import { useSyncExternalStore } from "react";

import {
  BASE_LOCALE,
  LOCALE_FALLBACKS,
  MESSAGES_BY_LOCALE,
  SUPPORTED_LOCALES,
  type MessageKey,
  type SupportedLocale,
} from "../locales/index.ts";

export type LocalePreference = "system" | SupportedLocale;
export type MessageVars = Record<string, string | number>;

/**
 * Languages that are written from right to left. Adding one of them to the
 * registry is enough: the document direction follows automatically.
 */
const RIGHT_TO_LEFT_LOCALES = new Set(["ar", "fa", "he", "ur"]);

let currentPreference: LocalePreference = "system";
let currentLocale: SupportedLocale = resolveLocale("system");
const listeners = new Set<() => void>();

// The document starts in the language of the system, before any setting has
// been read.
applyDocumentLocale(currentLocale);

function detectSystemLocale(): string {
  if (typeof navigator !== "undefined") {
    if (typeof navigator.language === "string" && navigator.language.trim()) {
      return navigator.language;
    }
    if (Array.isArray(navigator.languages) && navigator.languages.length > 0) {
      return navigator.languages[0];
    }
  }
  return BASE_LOCALE;
}

function isSupportedLocale(value: string): value is SupportedLocale {
  return SUPPORTED_LOCALES.some((entry) => entry.code === value);
}

/** A locale code the registry knows about. */
function registeredLocale(code: string): SupportedLocale | undefined {
  return SUPPORTED_LOCALES.find((entry) => entry.code === code)?.code as
    | SupportedLocale
    | undefined;
}

function normalizeTag(tag: string): string {
  const parts = tag.trim().replaceAll("_", "-").split("-").filter(Boolean);
  if (parts.length === 0) return "";
  const language = parts[0].toLowerCase();
  if (parts.length === 1) return language;
  const region = parts[1].length === 2 ? parts[1].toUpperCase() : parts[1];
  return `${language}-${region}`;
}

export function getFallbackChain(localeTag: string): SupportedLocale[] {
  const normalized = normalizeTag(localeTag);
  const chain: SupportedLocale[] = [];
  const push = (code: SupportedLocale) => {
    if (!chain.includes(code)) chain.push(code);
  };

  if (isSupportedLocale(normalized)) {
    push(normalized);
    const meta = SUPPORTED_LOCALES.find((entry) => entry.code === normalized);
    for (const fallback of meta?.fallback ?? []) {
      const code = registeredLocale(fallback);
      if (code) push(code);
    }
  } else if (LOCALE_FALLBACKS[normalized]) {
    for (const fallback of LOCALE_FALLBACKS[normalized]) {
      const code = registeredLocale(fallback);
      if (code) push(code);
    }
  } else {
    const language = normalized.split("-")[0];
    if (LOCALE_FALLBACKS[language]) {
      for (const fallback of LOCALE_FALLBACKS[language]) {
        const code = registeredLocale(fallback);
        if (code) push(code);
      }
    }
  }

  push(BASE_LOCALE);
  // The base language is never a dead end: its own fallback chain follows,
  // so a language that is not registered still ends in a translated string.
  const base = SUPPORTED_LOCALES.find((entry) => entry.code === BASE_LOCALE);
  for (const fallback of base?.fallback ?? []) {
    const code = registeredLocale(fallback);
    if (code) push(code);
  }
  return chain;
}

export function resolveLocale(
  preference: LocalePreference | string = "system",
  systemLocale: string = detectSystemLocale(),
): SupportedLocale {
  if (preference !== "system") {
    const chain = getFallbackChain(preference);
    return chain[0] ?? BASE_LOCALE;
  }
  const chain = getFallbackChain(systemLocale);
  return chain[0] ?? BASE_LOCALE;
}

export function getLocalePreference(): LocalePreference {
  return currentPreference;
}

export function getLocale(): SupportedLocale {
  return currentLocale;
}

/**
 * Keeps the document in sync with the language in effect.
 *
 * `lang` matters for screen readers, for the browser's own hyphenation and
 * for font fallback; `dir` matters as soon as a right-to-left language is
 * added.
 */
export function applyDocumentLocale(locale: SupportedLocale = currentLocale): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.lang = locale;
  root.dir = RIGHT_TO_LEFT_LOCALES.has(root.lang.split("-")[0]) ? "rtl" : "ltr";
}

export function setLocale(
  preference: LocalePreference,
  systemLocale?: string,
): SupportedLocale {
  currentPreference = preference;
  currentLocale = resolveLocale(preference, systemLocale);
  applyDocumentLocale(currentLocale);
  for (const listener of listeners) {
    listener();
  }
  return currentLocale;
}

export function subscribeLocale(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function interpolate(template: string, vars?: MessageVars): string {
  if (!vars) return template;
  return template.replace(/\{([a-zA-Z0-9_]+)\}/g, (match, name: string) => {
    if (Object.prototype.hasOwnProperty.call(vars, name)) {
      return String(vars[name]);
    }
    return match;
  });
}

function isDev(): boolean {
  return Boolean((import.meta as { env?: { DEV?: boolean } }).env?.DEV);
}

export function t(
  key: MessageKey,
  vars?: MessageVars,
  locale: string = currentLocale,
): string {
  const chain = getFallbackChain(locale);
  for (const code of chain) {
    const dict = MESSAGES_BY_LOCALE[code];
    if (dict && Object.prototype.hasOwnProperty.call(dict, key)) {
      return interpolate(dict[key], vars);
    }
  }
  if (isDev()) {
    console.warn(`[i18n] Missing message key: ${key} (locale=${locale})`);
  }
  return key;
}

const KNOWN_KEYS = new Set<string>(Object.keys(MESSAGES_BY_LOCALE[BASE_LOCALE]));

/** True when the text is a known message key of the dictionary. */
export function isMessageKey(value: string): value is MessageKey {
  return KNOWN_KEYS.has(value);
}

/**
 * Renders text that may be a message key.
 *
 * The backend hands out stable keys for the strings it owns (built-in
 * command titles, window layout names). Anything else is user or plugin
 * content and is returned unchanged.
 */
export function translateText(value: string, locale: string = currentLocale): string {
  if (!isMessageKey(value)) return value;
  return t(value, undefined, locale);
}

/**
 * Renders a failure that came from the backend.
 *
 * The backend returns a stable error code, optionally followed by `: ` and a
 * technical detail for the log. Known codes are mapped to the dictionary.
 * Unknown values are logged to the console for debugging and never surfaced
 * raw to the user.
 */
export function errorMessage(raw: unknown, locale: string = currentLocale): string {
  if (typeof raw !== "string") {
    console.error("[error]", raw);
    return t("error.unknown", undefined, locale);
  }
  const base = raw.split(":")[0]?.trim() ?? raw;
  if (!isMessageKey(base)) {
    console.error("[error]", raw);
    return t("error.unknown", undefined, locale);
  }
  return t(base, undefined, locale);
}

function getLocaleSnapshot(): string {
  return `${currentLocale}:${currentPreference}`;
}

export function useI18n() {
  useSyncExternalStore(subscribeLocale, getLocaleSnapshot, getLocaleSnapshot);
  return {
    locale: currentLocale,
    preference: currentPreference,
    setLocale,
    t,
    translateText,
    errorMessage,
    applyDocumentLocale,
  };
}
