import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { loadTsx } from "./tsxHarness.mjs";

const { FilterGlyph, FILTER_GLYPH_NAMES } = loadTsx("./components/icons/FilterGlyphs.tsx");
const { FileKindIcon } = loadTsx("./components/icons/FileKindIcon.tsx");
const { ClipboardTypeIcon } = loadTsx("./components/icons/ClipboardTypeIcon.tsx");

const zh = JSON.parse(readFileSync(new URL("../locales/zh-CN.json", import.meta.url), "utf8"));
const en = JSON.parse(readFileSync(new URL("../locales/en-US.json", import.meta.url), "utf8"));

test("every distinct filter glyph renders at 15px on the shared 16-unit grid", () => {
  assert.ok(FILTER_GLYPH_NAMES.length >= 40);
  const seen = new Set();
  for (const name of FILTER_GLYPH_NAMES) {
    const svg = renderToStaticMarkup(createElement(FilterGlyph, { name }));
    assert.match(svg, /^<svg /, name);
    assert.match(svg, /^<svg [^>]*width="15" height="15"/, name);
    assert.ok(svg.includes('viewBox="0 0 16 16"'), name);
    assert.ok(!seen.has(svg), `${name} must not repeat another filter glyph`);
    seen.add(svg);
  }
});

test("file previews retain the same drawing at 24px while row icons use 15px", () => {
  for (const kind of ["document", "image", "video", "audio", "archive"]) {
    const row = renderToStaticMarkup(createElement(FileKindIcon, { kind }));
    const preview = renderToStaticMarkup(createElement(FileKindIcon, { kind, size: 24 }));
    assert.match(row, /width="15" height="15"/);
    assert.equal(preview, row.replace('width="15" height="15"', 'width="24" height="24"'));
  }
});

test("file and clipboard filters reuse the shared glyph source", () => {
  const fileKinds = ["all", "dir", "code", "text", "document", "image", "video", "audio", "archive", "file"];
  const fileGlyphs = new Set();
  for (const kind of fileKinds) {
    const svg = renderToStaticMarkup(createElement(FileKindIcon, { kind }));
    assert.match(svg, /^<svg /, kind);
    assert.ok(!fileGlyphs.has(svg), kind);
    fileGlyphs.add(svg);
  }
  const clipTypes = ["all", "text", "link", "email", "code", "color", "file", "image"];
  const clipGlyphs = new Set();
  for (const type of clipTypes) {
    const svg = renderToStaticMarkup(createElement(ClipboardTypeIcon, { type }));
    assert.match(svg, /^<svg /, type);
    assert.ok(!clipGlyphs.has(svg), type);
    clipGlyphs.add(svg);
  }
  for (const type of ["all", "text", "code", "file", "image"]) {
    assert.equal(
      renderToStaticMarkup(createElement(ClipboardTypeIcon, { type })),
      renderToStaticMarkup(createElement(FileKindIcon, { kind: type })),
      `${type} must reuse the same glyph across views`,
    );
  }
});

test("every filter option requires a glyph in the shared component", () => {
  const source = readFileSync(new URL("../components/FilterDropdown.tsx", import.meta.url), "utf8");
  assert.match(source, /iconNode: ReactNode;/);
  assert.doesNotMatch(source, /iconNode\?:/);
  const app = readFileSync(new URL("../App.tsx", import.meta.url), "utf8");
  assert.ok(app.includes("<FilterGlyph"));
  const settings = readFileSync(new URL("../components/SettingsView.tsx", import.meta.url), "utf8");
  assert.ok(settings.includes("<FilterGlyph"));
});

test("every filter menu's all option reads just 全部 / All", () => {
  const keys = Object.keys(zh).filter(
    (key) =>
      key === "emoji.category.all" ||
      /(?:^|\.)filter\.all$/.test(key) ||
      /filterAll$|allCategories$|allPlatforms$/.test(key),
  );
  for (const key of [
    "clipboard.filter.all",
    "emoji.category.all",
    "files.filter.all",
    "packages.filter.all",
    "settings.filter.all",
    "store.allCategories",
    "store.allPlatforms",
    "appleShortcuts.filterAll",
    "window.filter.all",
    "notes.filter.all",
    "bookmarks.filter.all",
    "desktop.windows.filterAll",
  ]) {
    assert.ok(keys.includes(key), key);
  }
  for (const key of keys) {
    assert.equal(zh[key], "全部", `${key} zh-CN`);
    assert.equal(en[key], "All", `${key} en-US`);
  }
});
