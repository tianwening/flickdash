import assert from "node:assert/strict";
import test from "node:test";

import {
  applyDocumentLocale,
  errorMessage,
  getFallbackChain,
  getLocale,
  isMessageKey,
  resolveLocale,
  setLocale,
  t,
  translateText,
} from "../i18n/i18n.ts";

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

test("t interpolates placeholders and switches locale", () => {
  setLocale("zh-CN");
  assert.equal(getLocale(), "zh-CN");
  assert.equal(
    t("settings.search.placeholder", { shortcut: "⌘F" }),
    "搜索设置… (⌘F)",
  );

  setLocale("en-US");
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

  // Restore default for subsequent tests.
  setLocale("zh-CN");
});

test("t degrades to key string when key is missing", () => {
  assert.equal(t("nonexistent.sample.key"), "nonexistent.sample.key");
});

test("a backend error code is mapped to the dictionary", () => {
  setLocale("zh-CN");
  assert.equal(errorMessage("error.alias.spaces"), "别名不能包含空格");
  // A code may carry a technical detail for the log; the detail is not
  // shown as a sentence.
  assert.equal(errorMessage("error.alias.taken: 设置"), "别名已被占用");

  setLocale("en-US");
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

test("text that is a message key is translated, anything else is kept", () => {
  setLocale("zh-CN");
  assert.equal(isMessageKey("builtin.settings.title"), true);
  assert.equal(isMessageKey("微信"), false);
  assert.equal(translateText("builtin.settings.title"), "设置");
  assert.equal(translateText("微信"), "微信");

  setLocale("en-US");
  assert.equal(translateText("builtin.settings.title"), "Settings");
  assert.equal(translateText("微信"), "微信");

  setLocale("zh-CN");
});

test("the registry is the single source of truth for the languages", async () => {
  const { SUPPORTED_LOCALES, MESSAGES_BY_LOCALE, BASE_LOCALE } = await import(
    "../locales/index.ts"
  );

  assert.ok(SUPPORTED_LOCALES.length >= 2);
  for (const entry of SUPPORTED_LOCALES) {
    // Every registered language is a language the app can actually show.
    assert.equal(MESSAGES_BY_LOCALE[entry.code], entry.messages);
    assert.ok(Object.keys(entry.messages).length > 0, `${entry.code} has messages`);
    assert.equal(resolveLocale(entry.code), entry.code);
    // The base language is always the last resort of a chain.
    assert.ok(getFallbackChain(entry.code).includes(BASE_LOCALE));
    // A language prefix is registered, so `ja` resolves to `ja-JP` without
    // another line of configuration.
    assert.ok(getFallbackChain(entry.code.split("-")[0]).includes(entry.code));
  }
});

test("every locale has the same keys as the base locale", async () => {
  const { SUPPORTED_LOCALES, BASE_LOCALE } = await import("../locales/index.ts");
  const base = SUPPORTED_LOCALES.find((entry) => entry.code === BASE_LOCALE);
  const baseKeys = Object.keys(base.messages).sort();
  for (const entry of SUPPORTED_LOCALES) {
    assert.deepEqual(Object.keys(entry.messages).sort(), baseKeys, entry.code);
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
