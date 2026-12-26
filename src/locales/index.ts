import type zhCN from "./zh-CN.json";

export type MessageDictionary = Record<string, string>;
export type LocaleLoader = () => Promise<{ default: Readonly<MessageDictionary> }>;

/**
 * The locale every other locale falls back to. It is also the dictionary
 * the message key type is derived from, so it never changes: adding a
 * language never touches the key union.
 */
export const BASE_LOCALE = "zh-CN" as const;

/**
 * One supported language.
 *
 * `code` is a BCP 47 tag, `displayName` is the name shown in the language
 * picker (written in the language itself), `fallback` lists the locales to
 * try when a key is missing, and `load` dynamically imports the dictionary
 * chunk on demand.
 */
export interface LocaleMeta {
  code: string;
  displayName: string;
  load: LocaleLoader;
  fallback: readonly string[];
}

/**
 * Registry of supported UI languages.
 *
 * To add a language: create `src/locales/<code>.json` and add one entry
 * below with a dynamic `load` function. Nothing else has to change — the
 * fallback chains, the language picker, chunk splitting, and the type
 * checks all derive from this array.
 */
export const SUPPORTED_LOCALES = [
  {
    code: "zh-CN",
    displayName: "简体中文",
    load: () => import("./zh-CN.json", { with: { type: "json" } }),
    fallback: ["en-US"],
  },
  {
    code: "en-US",
    displayName: "English",
    load: () => import("./en-US.json", { with: { type: "json" } }),
    fallback: ["zh-CN"],
  },
] as const satisfies readonly LocaleMeta[];

/** The locale codes the app knows about. */
export type SupportedLocale = (typeof SUPPORTED_LOCALES)[number]["code"];

/**
 * Regional alias fallback chains for system locales that do not have their
 * own dictionary yet. Derived from the registry: every locale contributes
 * its own language prefix (`zh` -> `zh-CN`) and its declared fallbacks, so
 * a new language only needs its own entry above.
 */
export const LOCALE_FALLBACKS: Readonly<Record<string, readonly string[]>> =
  Object.fromEntries(
    SUPPORTED_LOCALES.flatMap((entry) => {
      const language = entry.code.split("-")[0];
      const chain = [entry.code, ...entry.fallback];
      return [
        [entry.code, chain] as const,
        [language, chain] as const,
      ];
    }),
  );

/** Loads the dictionary chunk for a registered locale on demand. */
export async function loadLocaleMessages(
  code: SupportedLocale,
): Promise<Readonly<MessageDictionary>> {
  const entry = SUPPORTED_LOCALES.find((item) => item.code === code);
  if (!entry) {
    throw new Error(`Unsupported locale: ${code}`);
  }
  const mod = await entry.load();
  return mod.default;
}

/**
 * Every key of the dictionary. Deriving it from the base locale means a
 * typo in `t("...")` is a type error, not a runtime surprise.
 */
export type MessageKey = keyof typeof zhCN;
