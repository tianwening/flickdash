import { settingsGet, settingsSet, traySetTitles } from "../ipc";
import {
  getLocale,
  setLocale,
  subscribeLocale,
  t,
  type LocalePreference,
} from "./i18n";
import type { MessageKey } from "../locales";
import { LOCALE_SETTING } from "../settings/settings";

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
 * The panel starts in the system language and switches as soon as the
 * setting has been read, so a restart keeps the language the user picked.
 */
export async function initLocale(): Promise<void> {
  try {
    const stored = await settingsGet(LOCALE_SETTING);
    if (stored === "system" || stored) {
      setLocale(stored as LocalePreference);
    }
  } catch {
    // The setting is missing or the backend is not ready: keep the system
    // language.
  }
  await pushTrayTitles();
}

/** Stores the language preference and applies it right away. */
export async function changeLocale(preference: LocalePreference): Promise<void> {
  setLocale(preference);
  await settingsSet(LOCALE_SETTING, preference);
}

/** Pushes the tray titles again whenever the language changes. */
export function watchLocale(): void {
  subscribeLocale(() => {
    void pushTrayTitles();
  });
}

/** The language the panel is drawn in right now. */
export function currentLocale(): string {
  return getLocale();
}
