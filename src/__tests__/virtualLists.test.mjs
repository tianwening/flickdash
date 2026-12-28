import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { EMOJI_CATALOG } from "../lib/emojis.ts";
import { buildEmojiSections, flattenEmojiSections } from "../lib/emojiLogic.ts";
import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("en-US");

const { FileSearch } = loadTsx("./components/FileSearch.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": {
    filePreviewImage: async () => null,
    filePreviewText: async () => null,
    filePreviewDocument: async () => null,
    fileVideoPoster: async () => null,
    fileMediaUrl: (filePath) => `flickdash-media://local${filePath}`,
  },
});
const { BookmarksView } = loadTsx("./components/BookmarksView.tsx", {
  "../i18n/i18n": i18nMock,
});
const { BrowserTabsView } = loadTsx("./components/BrowserTabsView.tsx", {
  "../i18n/i18n": i18nMock,
});
const { EmojiPickerView } = loadTsx("./components/EmojiPickerView.tsx", {
  "../i18n/i18n": i18nMock,
});

function countMatches(html, pattern) {
  return (html.match(pattern) ?? []).length;
}

test("FileSearch virtualizes long result lists and retains offscreen selection", () => {
  const rows = Array.from({ length: 120 }, (_, i) => ({
    path: `/fixture/docs/report-${String(i).padStart(3, "0")}.pdf`,
    name: `report-${String(i).padStart(3, "0")}.pdf`,
    subtitle: `/fixture/docs`,
    isDir: false,
    size: 1024 + i,
    modified: 1700000000 + i,
  }));
  const html = renderToStaticMarkup(
    createElement(FileSearch, {
      rows,
      query: "report",
      selected: 119,
      indexed: rows.length,
      loading: false,
      requestId: 1,
      error: null,
      onSelect: noop,
      onRun: noop,
    }),
  );
  const mounted = countMatches(html, /role="option"/g);
  assert.ok(mounted > 0 && mounted < 80, `expected virtualized slice, got ${mounted}`);
  assert.match(html, /aria-setsize="120"/);
  assert.match(html, /data-index="119"/);
  assert.match(html, /aria-selected="true"/);
  assert.match(html, /report-119\.pdf/);
});

test("FileSearch keeps the complete ten thousand row listing addressable without mounting it", () => {
  const rows = Array.from({ length: 10000 }, (_, i) => ({
    path: `/fixture/docs/report-${String(i).padStart(5, "0")}.pdf`,
    name: `report-${String(i).padStart(5, "0")}.pdf`,
    subtitle: "/fixture/docs",
    isDir: false,
    size: 1024 + i,
    modified: 1700000000 + i,
  }));
  const html = renderToStaticMarkup(
    createElement(FileSearch, {
      rows,
      query: "",
      selected: 9999,
      indexed: rows.length,
      loading: false,
      requestId: 1,
      error: null,
      onSelect: noop,
      onRun: noop,
    }),
  );
  const mounted = countMatches(html, /role="option"/g);
  assert.ok(mounted > 0 && mounted < 80, `expected a bounded virtual slice, got ${mounted}`);
  assert.match(html, /aria-setsize="10000"/);
  assert.match(html, /aria-posinset="10000"/);
  assert.match(html, /data-index="9999"/);
  assert.match(html, /report-09999\.pdf/);
  assert.doesNotMatch(html, /report-05100\.pdf/);
});

test("BookmarksView virtualizes long bookmark lists and retains offscreen selection", () => {
  const items = Array.from({ length: 150 }, (_, i) => ({
    bookmark: {
      id: `bm-${i}`,
      browser: "chrome",
      profile: "Default",
      title: `Bookmark Entry ${i}`,
      url: `https://example.com/${i}`,
      folder_path: "Work",
      date_added: null,
    },
    score: 1000 - i,
    domain: "example.com",
  }));
  const html = renderToStaticMarkup(
    createElement(BookmarksView, {
      items,
      selectedIndex: 149,
      onSelect: noop,
      onOpen: noop,
    }),
  );
  const mounted = countMatches(html, /role="option"/g);
  assert.ok(mounted > 0 && mounted < 80, `expected virtualized slice, got ${mounted}`);
  assert.match(html, /aria-setsize="150"/);
  assert.match(html, /Bookmark Entry 149/);
  assert.match(html, /data-index="149"/);
});

test("BrowserTabsView virtualizes long tab lists and retains offscreen selection", () => {
  const items = Array.from({ length: 150 }, (_, i) => ({
    hostId: "chrome-1",
    id: i,
    browser: "chrome",
    title: `Open Tab ${i}`,
    url: `https://tabs.example.com/${i}`,
    domain: "tabs.example.com",
    active: i === 149,
    windowId: 1,
    score: 1000 - i,
  }));
  const html = renderToStaticMarkup(
    createElement(BrowserTabsView, {
      items,
      selectedIndex: 149,
      onSelect: noop,
      onActivate: noop,
    }),
  );
  const mounted = countMatches(html, /role="option"/g);
  assert.ok(mounted > 0 && mounted < 80, `expected virtualized slice, got ${mounted}`);
  assert.match(html, /aria-setsize="150"/);
  assert.match(html, /Open Tab 149/);
  assert.match(html, /data-index="149"/);
  assert.match(html, /Active/);
});

test("EmojiPickerView virtualizes the full catalog via TanStack Virtual and retains offscreen selection", () => {
  const sections = buildEmojiSections(EMOJI_CATALOG, "", "all", [], []);
  const flat = flattenEmojiSections(sections);
  const lastIndex = flat.length - 1;
  const html = renderToStaticMarkup(
    createElement(EmojiPickerView, {
      sections,
      selectedIndex: lastIndex,
      skinTone: "default",
      onSelect: noop,
      onActivate: noop,
    }),
  );
  const mounted = countMatches(html, /role="option"/g);
  assert.ok(mounted > 0 && mounted < 360, `expected virtualized slice, got ${mounted}`);
  assert.match(html, new RegExp(`data-index="${lastIndex}"`));
  assert.match(html, /aria-selected="true"/);
});

test("EmojiPickerView keeps a bounded WKWebView fast-scroll overscan buffer", () => {
  let captured = null;
  const virtualRowsMock = {
    useVirtualRows(options) {
      captured = options;
      return {
        visible: options.rows.slice(0, 4).map((row, index) => ({
          ...row,
          index,
          start: row.estimate * index,
          end: row.estimate * (index + 1),
        })),
        height: 2000,
        start: options.start ?? 0,
      };
    },
  };
  const { EmojiPickerView: BufferedPicker } = loadTsx("./components/EmojiPickerView.tsx", {
    "../i18n/i18n": i18nMock,
    "../hooks/useVirtualRows": virtualRowsMock,
  });
  const sections = buildEmojiSections(EMOJI_CATALOG, "", "all", [], []);
  const html = renderToStaticMarkup(
    createElement(BufferedPicker, {
      sections,
      selectedIndex: 0,
      skinTone: "default",
      onSelect: noop,
      onActivate: noop,
    }),
  );
  assert.ok(captured, "expected the Emoji grid to use the shared virtual list");
  const row = captured.rows.find((item) => item.kind === "row");
  assert.ok(row);
  const overscanPx = captured.overscan * row.estimate;
  assert.ok(
    overscanPx >= 1344,
    `expected at least 1344px of scroll buffer, got ${overscanPx}px`,
  );
  assert.ok(captured.overscan <= 24, `overscan must stay bounded, got ${captured.overscan}`);
  assert.match(html, /role="listbox"/);
});

test("shared virtual rows keep the short-row lists buffered for WKWebView fast scroll", () => {
  let captured = null;
  const virtual = {
    defaultRangeExtractor: () => [],
    useVirtualizer(options) {
      captured = options;
      return {
        getVirtualItems: () => [],
        getTotalSize: () => 0,
        scrollToOffset: () => {},
        scrollToIndex: () => {},
        measure: () => {},
        elementsCache: new Map(),
        measureElement: () => {},
      };
    },
  };
  const { useVirtualRows } = loadTsx("./hooks/useVirtualRows.ts", {
    "@tanstack/react-virtual": virtual,
  });
  function Probe() {
    useVirtualRows({
      rows: [{ key: "row", estimate: 38 }],
      viewport: { current: null },
      retain: [],
      active: -1,
      navigation: 0,
      resetKey: "",
      locale: "en-US",
    });
    return null;
  }
  renderToStaticMarkup(createElement(Probe));
  assert.ok(captured, "expected the shared hook to configure TanStack Virtual");
  const overscanPx = captured.overscan * 38;
  assert.ok(
    overscanPx >= 1344,
    `expected at least 1344px of shared scroll buffer for 38px rows, got ${overscanPx}px`,
  );
  assert.ok(captured.overscan <= 48, `shared overscan must stay bounded, got ${captured.overscan}`);
});
