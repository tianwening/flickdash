import assert from "node:assert/strict";
import test from "node:test";

import { loadTsx } from "./tsxHarness.mjs";

const {
  buildFallbackResults,
  fallbackSubviewForId,
  isFallbackResult,
  withFallbackResults,
} = await loadTsx("lib/fallbackCommands.ts");

test("returns no fallback commands for empty query", () => {
  assert.deepEqual(buildFallbackResults(""), []);
  assert.deepEqual(buildFallbackResults("   "), []);
  assert.deepEqual(withFallbackResults([], "   "), []);
});

test("returns fallback commands when non-empty non-math query has no matches", () => {
  const items = withFallbackResults([], "安师大");
  assert.ok(items.length >= 5);
  assert.ok(items.every((item) => isFallbackResult(item)));
  assert.equal(fallbackSubviewForId("fallback:files"), "files");
  assert.equal(fallbackSubviewForId("fallback:snippets"), "snippets");
  assert.equal(fallbackSubviewForId("fallback:bookmarks"), "bookmarks");
  assert.equal(fallbackSubviewForId("fallback:notes"), "notes");
  assert.equal(fallbackSubviewForId("fallback:store"), "store");
});

test("keeps existing search results unchanged", () => {
  const existing = [
    { id: "app:safari", kind: "app", title: "Safari", subtitle: null, positions: [] },
  ];
  assert.equal(withFallbackResults(existing, "saf"), existing);
});

test("does not show fallback commands for incomplete math expressions", () => {
  assert.deepEqual(withFallbackResults([], "1 + "), []);
});
