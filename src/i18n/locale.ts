import { onEvent, settingsGet, settingsSet, traySetTitles } from "../ipc";
import {
  getLocale,
  getLocalePreference,
  isLocalePreference,
  loadLocale,
  subscribeLocale,
  t,
  type LocalePreference,
} from "./i18n";
import type { MessageKey } from "../locales";
import { LOCALE_SETTING } from "../settings/settings";

const INIT_SETTINGS_TIMEOUT_MS = 600;
let watchingLocale = false;

/**
 * The tray menu lives in the operating system, so it cannot read the
 * dictionary itself. The panel pushes the translated titles instead, keyed by
 * the command id the tray uses. A new language therefore needs dictionary
 * entries only, not a change in the Rust code.
 */
const TRAY_TITLES: Readonly<Record<string, MessageKey>> = {
  "tray.show-hide": "tray.showHide",
  "tray.rescan": "tray.rescan",
  "tray.settings": "tray.settings",
  "tray.quit": "tray.quit",
};

/** Sends the tray titles of the language in effect to the backend. */
export async function pushTrayTitles(): Promise<void> {
  const titles = Object.fromEntries(
    Object.entries(TRAY_TITLES).map(([id, key]) => [id, t(key)]),
  );
  try {
    await traySetTitles(titles);
  } catch {
    // The tray is optional and may not be compiled in. A missing tray is
    // never a reason to fail a language switch.
  }
}

/**
 * Reads the stored language preference and applies it.
 *
 * The backend lookup is bounded by a short timeout so a slow backend never
 * blocks first paint, while the target dictionary chunk is always awaited
 * before returning so the first frame renders directly in the right language.
 */
export async function initLocale(): Promise<void> {
  let preference: LocalePreference = "system";
  try {
    const stored = await Promise.race([
      settingsGet(LOCALE_SETTING),
      new Promise<null>((resolve) => setTimeout(() => resolve(null), INIT_SETTINGS_TIMEOUT_MS)),
    ]);
    if (isLocalePreference(stored)) {
      preference = stored;
    }
  } catch {
    // The setting is missing or the backend is not ready: keep the system
    // language.
  }
  try {
    await loadLocale(preference);
  } catch (error) {
    console.warn("[i18n] Failed to load initial locale", error);
  }
  await pushTrayTitles();
}

/**
 * Loads the target dictionary first, switches atomically with zero flicker,
 * and persists the preference to the backend.
 */
export async function changeLocale(preference: LocalePreference): Promise<void> {
  await loadLocale(preference);
  if (getLocalePreference() !== preference) {
    return;
  }
  await settingsSet(LOCALE_SETTING, preference);
}

/**
 * Keeps tray titles and sibling windows synchronized whenever the language
 * changes. Each window loads the new dictionary chunk before committing so
 * cross-window updates never flicker.
 */
export function watchLocale(): () => void {
  if (watchingLocale) return () => undefined;
  watchingLocale = true;

  const unsubLocal = subscribeLocale(() => {
    void pushTrayTitles();
  });

  let unsubEvent: (() => void) | null = null;
  let disposed = false;
  void Promise.resolve(
    onEvent<{ key: string; value: string }>("settings://changed", (payload) => {
      if (payload.key !== LOCALE_SETTING) return;
      if (!isLocalePreference(payload.value)) return;
      if (payload.value === getLocalePreference()) return;
      void loadLocale(payload.value).catch((error: unknown) => {
        console.warn("[i18n] Failed to sync locale change", error);
      });
    }),
  )
    .then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        unsubEvent = unlisten;
      }
    })
    .catch(() => {
      // Running outside Tauri runtime (browser preview / tests).
    });

  return () => {
    disposed = true;
    watchingLocale = false;
    unsubLocal();
    unsubEvent?.();
  };
}

/** The language the panel is drawn in right now. */
export function currentLocale(): string {
  return getLocale();
}
