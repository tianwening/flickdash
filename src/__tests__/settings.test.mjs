import assert from "node:assert/strict";
import test from "node:test";

import { loadLocale } from "../i18n/i18n.ts";
await loadLocale("zh-CN");

import {
  defaultHotkey,
  formatShortcut,
  hotkeyDraftState,
  isKnownKey,
  parseEmojiList,
  parseEmojiPrimaryAction,
  parseEmojiSkinTone,
  resolveMaterial,
  resolveTheme,
  sensitivityLabel,
  validateAlias,
  validateHotkey,
  validateLink,
  validateLinkTarget,
} from "../settings/settings.ts";
import {
  DARK_THEME_PRESETS,
  LIGHT_THEME_PRESETS,
  parseDarkThemePreset,
  parseLightThemePreset,
} from "../settings/themes.ts";
import { themePreviewColors } from "../settings/themePreview.ts";

test("alias input needs both fields", () => {
  assert.equal(validateAlias("", "Xcode").ok, false);
  assert.equal(validateAlias("ide", "").ok, false);
  assert.equal(validateAlias("ide", "Xcode").ok, true);
});

test("alias rejects whitespace and overlong names", () => {
  assert.equal(validateAlias("my ide", "Xcode").ok, false);
  assert.equal(validateAlias("  ", "Xcode").ok, false);
  assert.equal(validateAlias("x".repeat(41), "Xcode").ok, false);
});

test("link input needs both fields", () => {
  assert.equal(validateLink("", "https://example.com").ok, false);
  assert.equal(validateLink("Docs", " ").ok, false);
  assert.equal(validateLink("Docs", "https://example.com").ok, true);
});

test("link targets are restricted to web links", () => {
  assert.equal(validateLinkTarget("https://example.com").ok, true);
  assert.equal(validateLinkTarget("http://localhost:8080/x").ok, true);
  assert.equal(validateLinkTarget("example.com").ok, false);
  assert.equal(validateLinkTarget("file:///etc/passwd").ok, false);
  assert.equal(validateLinkTarget("javascript:alert(1)").ok, false);
  assert.equal(validateLinkTarget("https://").ok, false);
  assert.equal(validateLinkTarget("https://exa mple.com").ok, false);
});

test("launcher defaults avoid the Windows input-language shortcut", () => {
  assert.equal(defaultHotkey("macos"), "cmd+space");
  assert.equal(defaultHotkey("windows"), "ctrl+space");
});

test("hotkey input needs a modifier and a key", () => {
  assert.equal(validateHotkey("").ok, false);
  assert.equal(validateHotkey("space").ok, false);
  assert.equal(validateHotkey("alt+").ok, false);
  assert.equal(validateHotkey("alt+space").ok, true);
  assert.equal(validateHotkey("cmd+shift+k").ok, true);
});

test("hotkey accepts exactly one main key", () => {
  assert.equal(validateHotkey("alt+space+space").ok, false);
  assert.equal(validateHotkey("alt+space+k").ok, false);
});

test("hotkey key names match the Rust parser", () => {
  assert.equal(validateHotkey("ctrl+alt+9").ok, true);
  assert.equal(validateHotkey("ctrl+alt+f12").ok, true);
  assert.equal(validateHotkey("ctrl+alt+digit7").ok, true);
  assert.equal(validateHotkey("ctrl+alt+space").ok, true);
  assert.equal(validateHotkey("ctrl+alt+nope").ok, false);
  assert.equal(validateHotkey("ctrl+alt+F13").ok, false);
  assert.equal(isKnownKey("esc"), true);
  assert.equal(isKnownKey("媒体"), false);
});

test("a draft is kept, not dropped, when the field loses focus", () => {
  const dirty = hotkeyDraftState("cmd+space", "ctrl+alt+space");
  assert.equal(dirty.dirty, true);
  assert.equal(dirty.valid, true);
  assert.match(dirty.hint, /未应用/);

  const same = hotkeyDraftState("  Ctrl+Alt+Space ", "ctrl+alt+space");
  assert.equal(same.dirty, false);
  assert.equal(same.hint, "");

  const invalid = hotkeyDraftState("ctrl+", "ctrl+alt+space");
  assert.equal(invalid.dirty, true);
  assert.equal(invalid.valid, false);
  assert.notEqual(invalid.hint, "");
});

test("link targets follow the rules of the backend", () => {
  // Credentials, invalid ports and broken hosts are refused.
  assert.equal(validateLinkTarget("https://user@example.com").ok, false);
  assert.equal(validateLinkTarget("https://example.com:0").ok, false);
  assert.equal(validateLinkTarget("https://example.com:70000").ok, false);
  assert.equal(validateLinkTarget("https://example.com:").ok, false);
  assert.equal(validateLinkTarget("https://exa..mple.com").ok, false);
  // Valid hosts, ports and IPv6 literals are accepted.
  assert.equal(validateLinkTarget("https://example.com").ok, true);
  assert.equal(validateLinkTarget("http://localhost:8080/x").ok, true);
  assert.equal(validateLinkTarget("http://[::1]:8080/x").ok, true);
});

test("the material falls back to solid when the system cannot show glass", () => {
  assert.equal(resolveMaterial("glass", "glass"), "glass");
  assert.equal(resolveMaterial("glass", "solid"), "solid");
  assert.equal(resolveMaterial("solid", "solid"), "solid");
});

test("theme follows the system when set to auto", () => {
  assert.equal(resolveTheme("auto", true), "dark");
  assert.equal(resolveTheme("auto", false), "light");
  assert.equal(resolveTheme("dark", false), "dark");
  assert.equal(resolveTheme("light", true), "light");
});

test("shortcuts render per platform", () => {
  assert.equal(formatShortcut("ctrl+alt+space", "macos"), "⌃⌥Space");
  assert.equal(formatShortcut("ctrl+alt+space", "windows"), "Ctrl + Alt + Space");
  assert.equal(formatShortcut("cmd+shift+k", "macos"), "⌘⇧K");
  assert.equal(formatShortcut("ctrl+alt+9", "macos"), "⌃⌥9");
});

test("sensitivity labels are localized", () => {
  assert.equal(sensitivityLabel("low"), "低");
  assert.equal(sensitivityLabel("medium"), "中");
  assert.equal(sensitivityLabel("high"), "高");
});

test("emoji setting parsers accept valid values and fall back safely", () => {
  assert.equal(parseEmojiSkinTone("medium-dark"), "medium-dark");
  assert.equal(parseEmojiSkinTone("invalid"), "default");
  assert.equal(parseEmojiSkinTone(null), "default");

  assert.equal(parseEmojiPrimaryAction("copy"), "copy");
  assert.equal(parseEmojiPrimaryAction("paste"), "paste");
  assert.equal(parseEmojiPrimaryAction("bogus"), "paste");

  assert.deepEqual(parseEmojiList('["🚀","🚀","","⌘",123]', 10), ["🚀", "⌘"]);
  assert.deepEqual(parseEmojiList("not-json", 10), []);
});

test("theme presets expose 7 distinct palettes per mode and map legacy ids", () => {
  assert.equal(LIGHT_THEME_PRESETS.length, 7);
  assert.equal(DARK_THEME_PRESETS.length, 7);

  assert.equal(parseLightThemePreset("teal"), "teal");
  assert.equal(parseLightThemePreset("mist"), "slate");
  assert.equal(parseLightThemePreset("peach"), "sand");
  assert.equal(parseLightThemePreset("unknown"), "default");

  assert.equal(parseDarkThemePreset("obsidian"), "obsidian");
  assert.equal(parseDarkThemePreset("nord"), "ocean");
  assert.equal(parseDarkThemePreset("graphite"), "obsidian");
  assert.equal(parseDarkThemePreset("unknown"), "default");
});

test("theme previews resolve the real palette colours for each preset", () => {
  assert.deepEqual(themePreviewColors("light", "sand"), {
    bg: "#f7f2e9",
    elevated: "#fdfbf6",
    border: "#c9beae",
    text: "#211d17",
    accent: "#9c4a12",
  });
  assert.deepEqual(themePreviewColors("dark", "forest"), {
    bg: "#111a15",
    elevated: "#18241d",
    border: "#36463d",
    text: "#edf5f0",
    accent: "#5ec98f",
  });
  assert.notDeepEqual(themePreviewColors("light", "sand"), themePreviewColors("light", "slate"));
  assert.notDeepEqual(themePreviewColors("dark", "forest"), themePreviewColors("dark", "ocean"));
});

test("theme previews fall back to the CSS defaults for default presets", () => {
  assert.deepEqual(themePreviewColors("light", "default"), {
    bg: "#f6f6f7",
    elevated: "#ffffff",
    border: "#c0c3c9",
    text: "#17181c",
    accent: "#0055cc",
  });
  assert.deepEqual(themePreviewColors("dark", "default"), {
    bg: "#15161a",
    elevated: "#1c1e23",
    border: "#3e4249",
    text: "#fafbfc",
    accent: "#4aa3ff",
  });
});
