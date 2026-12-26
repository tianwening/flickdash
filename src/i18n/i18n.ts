import { useSyncExternalStore } from "react";

import {
  BASE_LOCALE,
  LOCALE_FALLBACKS,
  SUPPORTED_LOCALES,
  loadLocaleMessages,
  type MessageDictionary,
  type MessageKey,
  type SupportedLocale,
} from "../locales/index.ts";

export type LocalePreference = "system" | SupportedLocale;
export type MessageVars = Record<string, string | number>;
export interface LoadLocaleOptions {
  load?: (code: SupportedLocale) => Promise<Readonly<MessageDictionary>>;
  force?: boolean;
}

/**
 * Languages that are written from right to left. Adding one of them to the
 * registry is enough: the document direction follows automatically.
 */
const RIGHT_TO_LEFT_LOCALES = new Set(["ar", "fa", "he", "ur"]);

let currentPreference: LocalePreference = "system";
let currentLocale: SupportedLocale = resolveLocale("system");
let activeLoadId = 0;
const loadedMessages = new Map<SupportedLocale, Readonly<MessageDictionary>>();
const pendingLoads = new Map<SupportedLocale, Promise<Readonly<MessageDictionary>>>();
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

/** True when the value is `"system"` or a registered locale code. */
export function isLocalePreference(value: unknown): value is LocalePreference {
  return value === "system" || (typeof value === "string" && isSupportedLocale(value));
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

/** True when the dictionary for `locale` is already cached in memory. */
export function isLocaleLoaded(locale: SupportedLocale): boolean {
  return loadedMessages.has(locale);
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

function commitLocale(preference: LocalePreference, locale: SupportedLocale): SupportedLocale {
  currentPreference = preference;
  currentLocale = locale;
  applyDocumentLocale(currentLocale);
  for (const listener of listeners) {
    listener();
  }
  return currentLocale;
}

/**
 * Loads a locale's dictionary chunk on demand and caches it in memory.
 * Concurrent requests for the same locale share a single in-flight promise.
 */
export async function ensureLocaleLoaded(
  locale: SupportedLocale,
  options?: LoadLocaleOptions,
): Promise<Readonly<MessageDictionary>> {
  if (!options?.force) {
    const cached = loadedMessages.get(locale);
    if (cached) return cached;
    const pending = pendingLoads.get(locale);
    if (pending) return pending;
  }

  const fetcher = options?.load ?? loadLocaleMessages;
  const request = Promise.resolve()
    .then(() => fetcher(locale))
    .then((dict) => {
      loadedMessages.set(locale, dict);
      return dict;
    })
    .finally(() => {
      if (pendingLoads.get(locale) === request) {
        pendingLoads.delete(locale);
      }
    });

  if (!options?.force) {
    pendingLoads.set(locale, request);
  }
  return request;
}

async function loadTargetOrFallback(
  target: SupportedLocale,
  options?: LoadLocaleOptions,
): Promise<SupportedLocale> {
  const chain = getFallbackChain(target);
  let lastError: unknown;
  for (const code of chain) {
    try {
      await ensureLocaleLoaded(code, options);
      return code;
    } catch (error) {
      lastError = error;
    }
  }
  throw lastError ?? new Error(`Failed to load locale: ${target}`);
}

/**
 * Loads the dictionary for `preference` BEFORE switching the active locale.
 *
 * While loading, the UI stays on the current locale so no raw keys or
 * intermediate fallback text can flicker. If a newer switch begins before
 * this load resolves, the stale load still caches its dictionary but does
 * not overwrite the newer selection.
 */
export async function loadLocale(
  preference: LocalePreference,
  systemLocale?: string,
  options?: LoadLocaleOptions,
): Promise<SupportedLocale> {
  const requestId = ++activeLoadId;
  const target = resolveLocale(preference, systemLocale);

  if (!options?.force && loadedMessages.has(target)) {
    return commitLocale(preference, target);
  }

  const loadedCode = await loadTargetOrFallback(target, options);
  if (requestId !== activeLoadId) {
    return currentLocale;
  }
  return commitLocale(preference, loadedCode);
}

/**
 * Switches immediately when the target dictionary is already cached;
 * otherwise triggers an asynchronous `loadLocale` without mutating the
 * active locale prematurely, avoiding raw-key flicker.
 */
export function setLocale(
  preference: LocalePreference,
  systemLocale?: string,
): SupportedLocale {
  const target = resolveLocale(preference, systemLocale);
  if (loadedMessages.has(target)) {
    activeLoadId += 1;
    return commitLocale(preference, target);
  }
  void loadLocale(preference, systemLocale).catch((error: unknown) => {
    if (isDev()) {
      console.warn(`[i18n] Failed to load locale: ${target}`, error);
    }
  });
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
    const dict = loadedMessages.get(code);
    if (dict && Object.prototype.hasOwnProperty.call(dict, key)) {
      return interpolate(dict[key], vars);
    }
  }
  if (isDev()) {
    console.warn(`[i18n] Missing message key: ${key} (locale=${locale})`);
  }
  return key;
}

/** True when the text is a known message key of the dictionary. */
export function isMessageKey(value: string): value is MessageKey {
  const active = loadedMessages.get(currentLocale);
  if (active && Object.prototype.hasOwnProperty.call(active, value)) {
    return true;
  }
  for (const dict of loadedMessages.values()) {
    if (Object.prototype.hasOwnProperty.call(dict, value)) {
      return true;
    }
  }
  return false;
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
  return `${currentLocale}:${currentPreference}:${loadedMessages.has(currentLocale) ? "1" : "0"}`;
}

export function useI18n() {
  useSyncExternalStore(subscribeLocale, getLocaleSnapshot, getLocaleSnapshot);
  return {
    locale: currentLocale,
    preference: currentPreference,
    setLocale,
    loadLocale,
    t,
    translateText,
    errorMessage,
    applyDocumentLocale,
  };
}
