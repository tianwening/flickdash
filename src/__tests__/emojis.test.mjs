import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { EMOJI_CATALOG, filterEmojis } from "../lib/emojis.ts";
import {
  applySkinTone,
  buildEmojiSections,
  displayEmojiName,
  displayEmojiSecondary,
  flattenEmojiSections,
  formatCodePoints,
  formatHtmlEntity,
  moveEmojiGridSelection,
  recordRecentEmoji,
  togglePinnedEmoji,
} from "../lib/emojiLogic.ts";
import { loadTsx } from "./tsxHarness.mjs";

const i18nMock = await import("../i18n/i18n.ts");
const emojiLogicMod = await import("../lib/emojiLogic.ts");
await i18nMock.loadLocale("zh-CN");

const { EmojiPickerView } = loadTsx("./components/EmojiPickerView.tsx", {
  "../i18n/i18n": i18nMock,
  "../lib/emojiLogic": emojiLogicMod,
});
const { Footer } = loadTsx("./components/Footer.tsx", {
  "../i18n/i18n": i18nMock,
});

test("empty query returns the full Unicode CLDR emoji and symbol catalog", () => {
  assert.ok(EMOJI_CATALOG.length > 2000, `expected >2000 entries, got ${EMOJI_CATALOG.length}`);
  assert.equal(filterEmojis("").length, EMOJI_CATALOG.length);
  assert.equal(filterEmojis("   ").length, EMOJI_CATALOG.length);
  assert.ok(EMOJI_CATALOG.some((entry) => entry.isSymbol && entry.char === "⌘"));
  assert.ok(EMOJI_CATALOG.some((entry) => entry.supportsSkinTone && entry.char === "👋"));
});

test("matches Chinese and English keywords and emoji names", () => {
  assert.ok(filterEmojis("火箭").some((entry) => entry.char === "🚀"));
  assert.ok(filterEmojis("rocket").some((entry) => entry.char === "🚀"));
  assert.ok(filterEmojis("垃圾桶").some((entry) => entry.char === "🗑️"));
  assert.ok(filterEmojis("coffee").some((entry) => entry.char === "☕"));
  assert.ok(filterEmojis("command").some((entry) => entry.char === "⌘"));
  assert.ok(filterEmojis("u+2318").some((entry) => entry.char === "⌘"));
});

test("returns empty list when nothing matches", () => {
  assert.deepEqual(filterEmojis("zzzz_no_such_emoji_12345"), []);
});

test("applySkinTone modifies eligible emojis and preserves non-modifiable symbols", () => {
  assert.equal(applySkinTone("👋", "default", true), "👋");
  assert.equal(applySkinTone("👋", "light", true), "👋🏻");
  assert.equal(applySkinTone("👋", "dark", true), "👋🏿");
  assert.equal(applySkinTone("✌️", "medium", true), "✌🏽");
  assert.equal(applySkinTone("🚀", "dark", false), "🚀");
  assert.equal(applySkinTone("⌘", "light", false), "⌘");
});

test("formatCodePoints and formatHtmlEntity render canonical notations", () => {
  assert.equal(formatCodePoints("🚀"), "U+1F680");
  assert.equal(formatCodePoints("⌘"), "U+2318");
  assert.equal(formatHtmlEntity("🚀"), "&#x1F680;");
  assert.equal(formatHtmlEntity("⌘"), "&#x2318;");
});

test("localized name and secondary metadata reflect emoji vs symbol", () => {
  const cmd = EMOJI_CATALOG.find((entry) => entry.char === "⌘");
  const rocket = EMOJI_CATALOG.find((entry) => entry.char === "🚀");
  assert.ok(cmd && rocket);
  assert.equal(displayEmojiName(cmd, "zh-CN"), "Command 键");
  assert.equal(displayEmojiName(cmd, "en-US"), "Command Key");
  assert.match(displayEmojiSecondary(cmd, "zh-CN"), /U\+2318/);
  assert.equal(displayEmojiSecondary(cmd, "en-US"), "U+2318");
  assert.equal(displayEmojiName(rocket, "zh-CN"), "火箭");
  assert.match(displayEmojiSecondary(rocket, "zh-CN"), /Rocket/);
});

test("pinned and recent lists update deterministically and group into sections", () => {
  const pinned = togglePinnedEmoji([], "🚀");
  assert.deepEqual(pinned, ["🚀"]);
  assert.deepEqual(togglePinnedEmoji(pinned, "🚀"), []);

  const recent = recordRecentEmoji(["☕", "🚀"], "🚀");
  assert.deepEqual(recent, ["🚀", "☕"]);

  const sections = buildEmojiSections(EMOJI_CATALOG, "", "all", ["🚀"], ["🚀", "☕"]);
  assert.equal(sections[0].id, "pinned");
  assert.deepEqual(sections[0].entries.map((entry) => entry.char), ["🚀"]);
  assert.equal(sections[1].id, "frequent");
  // Pinned items are not duplicated inside the frequent section.
  assert.deepEqual(sections[1].entries.map((entry) => entry.char), ["☕"]);

  const technicalOnly = buildEmojiSections(EMOJI_CATALOG, "", "technical", [], []);
  assert.equal(technicalOnly.length, 1);
  assert.equal(technicalOnly[0].id, "technical");
  assert.ok(flattenEmojiSections(technicalOnly).some((entry) => entry.char === "⌘"));
});

test("moveEmojiGridSelection navigates 2D rows across section boundaries", () => {
  const sample = EMOJI_CATALOG.slice(0, 14);
  const sections = [
    { id: "pinned", entries: sample.slice(0, 3) },
    { id: "smileys", entries: sample.slice(3, 14) }, // 11 items -> row of 8 + row of 3
  ];
  // Down from col 2 of pinned (index 2) lands on col 2 of smileys first row (index 5).
  assert.equal(moveEmojiGridSelection(sections, 2, "down", 8), 5);
  // Down from col 5 of smileys first row (index 8) clamps to last item of shorter row (index 13).
  assert.equal(moveEmojiGridSelection(sections, 8, "down", 8), 13);
  // Up from index 5 returns to col 2 of pinned (index 2).
  assert.equal(moveEmojiGridSelection(sections, 5, "up", 8), 2);
  // Left/right wrap across the full flattened range.
  assert.equal(moveEmojiGridSelection(sections, 0, "left", 8), 13);
  assert.equal(moveEmojiGridSelection(sections, 13, "right", 8), 0);
});

test("EmojiPickerView renders grouped sections with skin tone and no internal scroll/footer", () => {
  const sections = buildEmojiSections(EMOJI_CATALOG, "", "all", ["👋"], ["🚀"]);
  const slice = sections.slice(0, 2);
  const html = renderToStaticMarkup(
    createElement(EmojiPickerView, {
      sections: slice,
      selectedIndex: 0,
      skinTone: "medium",
      pinnedChars: ["👋"],
      onSelect: () => {},
      onActivate: () => {},
    }),
  );
  assert.match(html, /role="listbox"/);
  assert.match(html, /已置顶/);
  assert.match(html, /最近常用/);
  assert.match(html, /👋🏽/);
  assert.doesNotMatch(html, /overflow-y-auto/);
  assert.doesNotMatch(html, /border-t/);
  assert.doesNotMatch(html, /Waving Hand/);
});

test("Footer renders subview leftContent at the bottom-left alongside the action pill", () => {
  const html = renderToStaticMarkup(
    createElement(Footer, {
      mode: "emoji",
      settingsHint: "⌘,",
      status: "",
      primaryLabelOverride: "粘贴到 Cursor",
      leftContent: createElement("span", null, "🚀 Rocket"),
    }),
  );
  assert.match(html, /🚀 Rocket/);
  assert.match(html, /粘贴到 Cursor/);
});
