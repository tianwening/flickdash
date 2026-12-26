import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

import {
  applyDocumentLocale,
  errorMessage,
  getFallbackChain,
  getLocale,
  getLocalePreference,
  isLocaleLoaded,
  isLocalePreference,
  isMessageKey,
  loadLocale,
  resolveLocale,
  setLocale,
  subscribeLocale,
  t,
  translateText,
} from "../i18n/i18n.ts";

test("loads locale dictionaries lazily on demand", async () => {
  assert.equal(isLocaleLoaded("zh-CN"), false);
  assert.equal(isLocaleLoaded("en-US"), false);

  await loadLocale("zh-CN");
  assert.equal(isLocaleLoaded("zh-CN"), true);
  assert.equal(isLocaleLoaded("en-US"), false);
  assert.equal(getLocale(), "zh-CN");
});

test("switching locale keeps previous language until new dictionary loads (zero flicker)", async () => {
  await loadLocale("zh-CN");
  let notifications = 0;
  const unsub = subscribeLocale(() => {
    notifications += 1;
  });

  let resolveLoad;
  const deferred = new Promise((resolve) => {
    resolveLoad = resolve;
  });

  try {
    const switching = loadLocale("en-US", undefined, {
      force: true,
      load: () => deferred,
    });

    // While loading, active locale and UI text must stay on zh-CN with 0 renders.
    assert.equal(getLocale(), "zh-CN");
    assert.equal(getLocalePreference(), "zh-CN");
    assert.equal(t("builtin.settings.title"), "设置");
    assert.equal(notifications, 0);

    const { loadLocaleMessages } = await import("../locales/index.ts");
    resolveLoad(await loadLocaleMessages("en-US"));
    await switching;

    // Once loaded, locale and preference commit atomically in one notification.
    assert.equal(getLocale(), "en-US");
    assert.equal(getLocalePreference(), "en-US");
    assert.equal(t("builtin.settings.title"), "Settings");
    assert.equal(notifications, 1);
  } finally {
    unsub();
    await loadLocale("zh-CN");
  }
});

test("stale out-of-order locale load does not overwrite a newer selection", async () => {
  await loadLocale("zh-CN");
  let notifications = 0;
  const unsub = subscribeLocale(() => {
    notifications += 1;
  });

  let resolveSlowEn;
  const slowEn = new Promise((resolve) => {
    resolveSlowEn = resolve;
  });

  try {
    const staleSwitch = loadLocale("en-US", undefined, {
      force: true,
      load: () => slowEn,
    });

    // User quickly switches back to zh-CN before en-US resolves.
    await loadLocale("zh-CN");
    const countAfterSecondSwitch = notifications;

    const { loadLocaleMessages } = await import("../locales/index.ts");
    resolveSlowEn(await loadLocaleMessages("en-US"));
    await staleSwitch;

    assert.equal(getLocale(), "zh-CN");
    assert.equal(getLocalePreference(), "zh-CN");
    assert.equal(t("builtin.settings.title"), "设置");
    assert.equal(notifications, countAfterSecondSwitch);
    assert.equal(isLocaleLoaded("en-US"), true);
  } finally {
    unsub();
  }
});

test("isLocalePreference validates system and registered locales", () => {
  assert.equal(isLocalePreference("system"), true);
  assert.equal(isLocalePreference("zh-CN"), true);
  assert.equal(isLocalePreference("en-US"), true);
  assert.equal(isLocalePreference("fr-FR"), false);
  assert.equal(isLocalePreference(""), false);
  assert.equal(isLocalePreference(null), false);
  assert.equal(isLocalePreference(undefined), false);
});

test("resolveLocale resolves system and explicit preferences", () => {
  assert.equal(resolveLocale("system", "en-US"), "en-US");
  assert.equal(resolveLocale("system", "zh-CN"), "zh-CN");
  assert.equal(resolveLocale("system", "zh-HK"), "zh-CN");
  assert.equal(resolveLocale("system", "fr-FR"), "zh-CN");
  assert.equal(resolveLocale("en-US", "zh-CN"), "en-US");
  assert.equal(resolveLocale("zh-CN", "en-US"), "zh-CN");
});

test("getFallbackChain expands regional tags cleanly", () => {
  assert.deepEqual(getFallbackChain("zh-HK"), ["zh-CN", "en-US"]);
  assert.deepEqual(getFallbackChain("en-GB"), ["en-US", "zh-CN"]);
  assert.deepEqual(getFallbackChain("en-US"), ["en-US", "zh-CN"]);
  assert.deepEqual(getFallbackChain("zh-CN"), ["zh-CN", "en-US"]);
});

test("t interpolates placeholders and switches locale", async () => {
  await loadLocale("zh-CN");
  assert.equal(getLocale(), "zh-CN");
  assert.equal(
    t("settings.search.placeholder", { shortcut: "⌘F" }),
    "搜索设置… (⌘F)",
  );

  await loadLocale("en-US");
  assert.equal(getLocale(), "en-US");
  assert.equal(
    t("settings.search.placeholder", { shortcut: "Ctrl+F" }),
    "Search settings… (Ctrl+F)",
  );

  // Missing interpolation variable stays intact.
  assert.equal(
    t("settings.search.placeholder"),
    "Search settings… ({shortcut})",
  );

  // Already-cached locales can also switch synchronously with setLocale.
  setLocale("zh-CN");
  assert.equal(getLocale(), "zh-CN");
});

test("t degrades to key string when key is missing", () => {
  assert.equal(t("nonexistent.sample.key"), "nonexistent.sample.key");
});

test("a backend error code is mapped to the dictionary", async () => {
  await loadLocale("zh-CN");
  assert.equal(errorMessage("error.alias.spaces"), "别名不能包含空格");
  // A code may carry a technical detail for the log; the detail is not
  // shown as a sentence.
  assert.equal(errorMessage("error.alias.taken: 设置"), "别名已被占用");

  await loadLocale("en-US");
  assert.equal(errorMessage("error.alias.spaces"), "The alias cannot contain spaces");
  assert.equal(errorMessage("error.alias.taken: Settings"), "The alias is already taken");

  // Anything that is not a known code falls back to the generic localized message.
  assert.equal(errorMessage("store is poisoned"), "Something went wrong. Please try again.");
  assert.equal(errorMessage(42), "Something went wrong. Please try again.");

  setLocale("zh-CN");
  assert.equal(errorMessage("store is poisoned"), "操作失败，请稍后重试");
  assert.equal(errorMessage(42), "操作失败，请稍后重试");

  setLocale("zh-CN");
});

test("text that is a message key is translated, anything else is kept", async () => {
  await loadLocale("zh-CN");
  assert.equal(isMessageKey("builtin.settings.title"), true);
  assert.equal(isMessageKey("微信"), false);
  assert.equal(translateText("builtin.settings.title"), "设置");
  assert.equal(translateText("微信"), "微信");

  await loadLocale("en-US");
  assert.equal(translateText("builtin.settings.title"), "Settings");
  assert.equal(translateText("微信"), "微信");

  setLocale("zh-CN");
});

test("the registry is the single source of truth for the languages", async () => {
  const { SUPPORTED_LOCALES, loadLocaleMessages, BASE_LOCALE } = await import(
    "../locales/index.ts"
  );

  assert.ok(SUPPORTED_LOCALES.length >= 2);
  for (const entry of SUPPORTED_LOCALES) {
    // Every registered language is a language the app can actually show.
    const messages = await loadLocaleMessages(entry.code);
    assert.ok(Object.keys(messages).length > 0, `${entry.code} has messages`);
    assert.equal(resolveLocale(entry.code), entry.code);
    // The base language is always the last resort of a chain.
    assert.ok(getFallbackChain(entry.code).includes(BASE_LOCALE));
    // A language prefix is registered, so `ja` resolves to `ja-JP` without
    // another line of configuration.
    assert.ok(getFallbackChain(entry.code.split("-")[0]).includes(entry.code));
  }
});

test("every locale has the same keys as the base locale", async () => {
  const { SUPPORTED_LOCALES, loadLocaleMessages, BASE_LOCALE } = await import("../locales/index.ts");
  const baseMessages = await loadLocaleMessages(BASE_LOCALE);
  const baseKeys = Object.keys(baseMessages).sort();
  for (const entry of SUPPORTED_LOCALES) {
    const messages = await loadLocaleMessages(entry.code);
    assert.deepEqual(Object.keys(messages).sort(), baseKeys, entry.code);
  }
});

test("a language that is not registered falls back to the base locale", () => {
  assert.equal(resolveLocale("system", "ja-JP"), "zh-CN");
  assert.equal(resolveLocale("system", "ko-KR"), "zh-CN");
  assert.deepEqual(getFallbackChain("ja-JP"), ["zh-CN", "en-US"]);
});

test("the document follows the language in effect", () => {
  const root = { lang: "", dir: "" };
  globalThis.document = { documentElement: root };
  try {
    applyDocumentLocale("zh-CN");
    assert.equal(root.lang, "zh-CN");
    assert.equal(root.dir, "ltr");
    applyDocumentLocale("en-US");
    assert.equal(root.lang, "en-US");
    assert.equal(root.dir, "ltr");
  } finally {
    delete globalThis.document;
  }
});

test("vite dev plugin strips JSON import attributes from locale loaders", async () => {
  const { default: viteConfig } = await import("../../vite.config.ts");
  const plugin = viteConfig.plugins.find(
    (entry) =>
      entry && typeof entry === "object" && entry.name === "strip-dev-json-import-attributes",
  );
  assert.ok(plugin, "strip-dev-json-import-attributes plugin is registered");
  assert.equal(plugin.apply, "serve");

  const source = readFileSync(new URL("../locales/index.ts", import.meta.url), "utf8");
  const result = plugin.transform(source, "/repo/src/locales/index.ts");
  assert.ok(result && typeof result.code === "string");
  assert.doesNotMatch(result.code, /with\s*:\s*\{\s*type\s*:\s*['"]json['"]/);
  assert.match(result.code, /import\(["']\.\/zh-CN\.json["']\)/);
  assert.match(result.code, /import\(["']\.\/en-US\.json["']\)/);
});
