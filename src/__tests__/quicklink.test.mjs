import assert from "node:assert/strict";
import test from "node:test";

import {
  applyQuickLinkPlaceholder,
  getQuickLinkPlaceholderLabel,
  hasQuickLinkPlaceholder,
  isParameterizedQuickLink,
} from "../lib/quicklink.ts";

test("detects {Query} and {argument} case-insensitively", () => {
  assert.equal(hasQuickLinkPlaceholder("https://search.bilibili.com/all?keyword={Query}"), true);
  assert.equal(hasQuickLinkPlaceholder("https://www.baidu.com/s?wd={query}"), true);
  assert.equal(hasQuickLinkPlaceholder("https://www.zhihu.com/search?q={argument}"), true);
  assert.equal(hasQuickLinkPlaceholder("https://www.youtube.com/results?search_query={Argument}"), true);
  assert.equal(
    hasQuickLinkPlaceholder('https://www.baidu.com/s?wd={argument name="搜索词"}'),
    true,
  );
  assert.equal(hasQuickLinkPlaceholder("https://example.com/docs"), false);
});

test("extracts placeholder label preserving original casing", () => {
  assert.equal(getQuickLinkPlaceholderLabel("https://search.bilibili.com/all?keyword={Query}"), "Query");
  assert.equal(getQuickLinkPlaceholderLabel("https://www.baidu.com/s?wd={argument}"), "argument");
  assert.equal(
    getQuickLinkPlaceholderLabel('https://www.baidu.com/s?wd={argument name="搜索词"}'),
    "搜索词",
  );
  assert.equal(getQuickLinkPlaceholderLabel("https://example.com/docs"), null);
});

test("only marks link results with placeholders as parameterized", () => {
  assert.equal(
    isParameterizedQuickLink({
      id: "link:1",
      kind: "link",
      title: "B站",
      subtitle: "https://search.bilibili.com/all?keyword={argument}",
      positions: [],
    }),
    true,
  );
  assert.equal(
    isParameterizedQuickLink({
      id: "link:2",
      kind: "link",
      title: "Docs",
      subtitle: "https://example.com/docs",
      positions: [],
    }),
    false,
  );
  assert.equal(
    isParameterizedQuickLink({
      id: "app:1",
      kind: "app",
      title: "Safari",
      subtitle: "https://example.com?q={Query}",
      positions: [],
    }),
    false,
  );
});

test("replaces placeholders with encodeURIComponent and trims whitespace", () => {
  assert.equal(
    applyQuickLinkPlaceholder("https://search.bilibili.com/all?keyword={argument}", "  Rust 异步  "),
    "https://search.bilibili.com/all?keyword=Rust%20%E5%BC%82%E6%AD%A5",
  );
  assert.equal(
    applyQuickLinkPlaceholder("https://example.com?a={Query}&b={ARGUMENT}", "a&b=c"),
    "https://example.com?a=a%26b%3Dc&b=a%26b%3Dc",
  );
  assert.equal(
    applyQuickLinkPlaceholder(
      'https://example.com/{argument name="path" percent-encoded="false"}?q={argument name="Query"}',
      "a/b",
    ),
    "https://example.com/a/b?q=a%2Fb",
  );
});
