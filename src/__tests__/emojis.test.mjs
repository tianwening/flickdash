import assert from "node:assert/strict";
import test from "node:test";

import { EMOJI_CATALOG, filterEmojis } from "../lib/emojis.ts";

test("empty query returns the full emoji catalog", () => {
  assert.equal(filterEmojis("").length, EMOJI_CATALOG.length);
  assert.equal(filterEmojis("   ").length, EMOJI_CATALOG.length);
});

test("matches Chinese and English keywords and emoji names", () => {
  assert.ok(filterEmojis("火箭").some((entry) => entry.char === "🚀"));
  assert.ok(filterEmojis("rocket").some((entry) => entry.char === "🚀"));
  assert.ok(filterEmojis("垃圾桶").some((entry) => entry.char === "🗑️"));
  assert.ok(filterEmojis("coffee").some((entry) => entry.char === "☕"));
});

test("returns empty list when nothing matches", () => {
  assert.deepEqual(filterEmojis("zzzz_no_such_emoji_12345"), []);
});
