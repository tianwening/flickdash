import assert from "node:assert/strict";
import test from "node:test";

import { loadTsx } from "./tsxHarness.mjs";

const {
  buildFallbackResults,
  fallbackSubviewForId,
  isFallbackResult,
  OPEN_URL_FALLBACK_ID,
  parseDirectUrl,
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

test("detects full URLs, bare domains, and localhost addresses", () => {
  assert.equal(parseDirectUrl("https://github.com/openai"), "https://github.com/openai");
  assert.equal(parseDirectUrl("http://example.com"), "http://example.com");
  assert.equal(parseDirectUrl("github.com"), "https://github.com");
  assert.equal(parseDirectUrl("www.baidu.com/s?wd=test"), "https://www.baidu.com/s?wd=test");
  assert.equal(parseDirectUrl("localhost:3000"), "http://localhost:3000");
  assert.equal(parseDirectUrl("127.0.0.1:8080/api"), "http://127.0.0.1:8080/api");
  assert.equal(parseDirectUrl("safari"), null);
  assert.equal(parseDirectUrl("./foo.txt"), null);
  assert.equal(parseDirectUrl("hello world.com"), null);
});

test("prepends open-url fallback result when query is a URL", () => {
  const items = withFallbackResults([], "github.com");
  assert.equal(items[0].id, OPEN_URL_FALLBACK_ID);
  assert.equal(items[0].subtitle, "https://github.com");

  const existing = [
    { id: "app:safari", kind: "app", title: "Safari", subtitle: null, positions: [] },
  ];
  const merged = withFallbackResults(existing, "https://github.com");
  assert.equal(merged[0].id, OPEN_URL_FALLBACK_ID);
  assert.equal(merged[1].id, "app:safari");
});
