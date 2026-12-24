import test from "node:test";
import assert from "node:assert/strict";
import { filterBookmarksLocal, isSafeBookmarkUrl } from "../lib/bookmarks.ts";

test("isSafeBookmarkUrl allows only http and https", () => {
  assert.equal(isSafeBookmarkUrl("https://example.com"), true);
  assert.equal(isSafeBookmarkUrl("http://docs.rs"), true);
  assert.equal(isSafeBookmarkUrl("javascript:alert(1)"), false);
  assert.equal(isSafeBookmarkUrl("file:///etc/passwd"), false);
});

test("filterBookmarksLocal matches title and domain", () => {
  const items = [
    {
      bookmark: {
        id: "1",
        browser: "chrome",
        profile: "Default",
        title: "Rust Language",
        url: "https://www.rust-lang.org",
        folder_path: "Bar",
        date_added: null,
      },
      score: 10,
      domain: "www.rust-lang.org",
    },
    {
      bookmark: {
        id: "2",
        browser: "firefox",
        profile: "default",
        title: "MDN Docs",
        url: "https://developer.mozilla.org",
        folder_path: "Ref",
        date_added: null,
      },
      score: 8,
      domain: "developer.mozilla.org",
    },
  ];
  assert.equal(filterBookmarksLocal(items, "rust").length, 1);
  assert.equal(filterBookmarksLocal(items, "mozilla.org")[0].bookmark.id, "2");
  assert.equal(filterBookmarksLocal(items, "").length, 2);
});
