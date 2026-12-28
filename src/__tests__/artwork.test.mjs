import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement as h } from "react";
import { renderToStaticMarkup as render } from "react-dom/server";
import { loadTsx } from "./tsxHarness.mjs";

const { Artwork, builtinArt } = loadTsx("./components/icons/Artwork.tsx");
const { WindowLayoutGlyph } = loadTsx("./components/icons/WindowLayoutGlyph.tsx");
const { layoutPresets } = loadTsx("./lib/windowLayout.ts");

test("each registered built-in resolves to its own artwork by command ID and title key", () => {
  const state = readFileSync(new URL("../../src-tauri/src/state.rs", import.meta.url), "utf8");
  const pairs = [...state.matchAll(/Command::builtin\(\s*"([^"]+)",\s*"([^"]+)",/g)];
  assert.ok(pairs.length >= 30);
  const pictures = new Set();
  for (const [, id, title] of pairs) {
    const name = builtinArt(`builtin:${id}`);
    assert.notEqual(name, "generic", id);
    assert.equal(name, builtinArt(title), id);
    const svg = render(h(Artwork, { name, size: 24 }));
    assert.ok(!pictures.has(svg), id);
    pictures.add(svg);
  }
  assert.equal(builtinArt("fallback:notes"), "notes");
  assert.equal(builtinArt("builtin:create-quicklink"), "quicklinks");
  assert.equal(builtinArt("builtin:unknown-note"), "generic");
});

test("each window preset has a distinct matching diagram in results and settings", () => {
  const diagrams = new Set();
  for (const { id } of layoutPresets()) {
    const svg = render(h(WindowLayoutGlyph, { commandId: id }));
    assert.equal(svg, render(h(WindowLayoutGlyph, { commandId: `layout:${id}` })));
    assert.notEqual(svg, render(h(Artwork, { name: "layout", size: 24 })));
    assert.ok(!diagrams.has(svg), id);
    diagrams.add(svg);
  }
  assert.ok(diagrams.size >= 22);
});

test("repeated artwork on a page has independent paint references", () => {
  const svg = render(h("div", null, h(Artwork, { name: "notes" }), h(Artwork, { name: "notes" })));
  const ids = [...svg.matchAll(/ id="([^"]+)"/g)].map((match) => match[1]);
  assert.ok(ids.length > 0);
  assert.equal(new Set(ids).size, ids.length);
  for (const [, ref] of svg.matchAll(/url\(#([^)]+)\)/g)) assert.ok(ids.includes(ref));
});

test("window regions divide the same landscape display without a square tile", () => {
  for (const [key, bounds] of Object.entries({
    "left-half": [0, 0, 18, 24],
    "right-half": [18, 0, 18, 24],
    "bottom-left-quarter": [0, 12, 18, 12],
    "last-two-thirds": [12, 0, 24, 24],
    maximize: [0, 0, 36, 24],
  })) {
    const svg = render(h(WindowLayoutGlyph, { commandId: `window.${key}` }));
    const region = svg.match(/<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)"/);
    assert.deepEqual(region?.slice(1).map(Number), bounds, key);
    assert.doesNotMatch(svg, /linearGradient/);
  }
});

test("the daily note calendar shows the local day of month", () => {
  const before = new Date().getDate();
  const svg = render(h(Artwork, { name: "daily-note" }));
  const day = Number(svg.match(/<text [^>]+>(\d+)<\/text>/)?.[1]);
  assert.ok(day === before || day === new Date().getDate());
});

function renderSearch(crumb) {
  const { SearchBar } = loadTsx("./components/SearchBar.tsx", {
    "../hooks/useFavicon": { useFavicon: () => null },
    "../i18n/i18n": { useI18n: () => ({ t: (key) => key }) },
  });
  return render(h(SearchBar, { value: "demo", inputRef: { current: null }, onChange() {}, crumb }));
}

test("root search uses a single adaptive 28px mark and subviews replace it with Back", () => {
  const home = renderSearch();
  assert.equal(home.match(/<svg width="28" height="28"/g)?.length, 1);
  assert.match(home, /dark:fill-white/);
  assert.match(home, /dark:\[stop-color:/);
  const subview = renderSearch("Back");
  assert.match(subview, /<button [^>]*aria-label="Back"/);
  assert.equal(subview.match(/<svg\b/g)?.length, 1);
  assert.doesNotMatch(subview, /id="brand-/);
});

test("only root search adapts the shared F, regardless of the size of the About icon", () => {
  const { AboutPage } = loadTsx("./components/settings/AboutPage.tsx", {
    "../../i18n/i18n": { useI18n: () => ({ t: (key) => key }) },
  });
  const sidebar = render(h(Artwork, { name: "about", size: 22 }));
  const page = render(h(AboutPage, { platform: "macos", diagnosticsInfo: null }));
  assert.match(sidebar, /<svg width="22" height="22"/);
  assert.match(page, /<svg width="84" height="84"/);
  for (const fixed of [sidebar, page, render(h(Artwork, { name: "about", size: 28 }))]) {
    assert.match(fixed, /id="brand-/);
    assert.doesNotMatch(fixed, /dark:fill-white|dark:\[stop-color:/);
  }
});

test("the plain F retains the original silhouette without bitmap or relief layers", () => {
  const original = readFileSync(new URL("../assets/flickdash-mark.svg", import.meta.url), "utf8");
  function bars(svg) {
    const group = svg.match(/<g [^>]*skewX\(-9\)[^>]*>(.*?)<\/g>/s)?.[1] ?? "";
    return Array.from(group.matchAll(/<rect ([^/>]+)/g), (match) => match[1].trim());
  }
  assert.equal(bars(original).length, 3);
  for (const markup of [renderSearch(), render(h(Artwork, { name: "about", size: 84 }))]) {
    assert.deepEqual(bars(markup), bars(original));
    assert.doesNotMatch(markup, /<img |<filter|drop-shadow/);
  }
});

test("results center 20px internal artwork and preserve 24px application images", () => {
  const { ResultRow } = loadTsx("./components/ResultRow.tsx", {
    "../hooks/useFavicon": { useFavicon: () => null },
    "../i18n/i18n": { t: (s) => s, useI18n: () => ({ t: (s) => s, translateText: (s) => s }) },
  });
  const markup = render(
    h(ResultRow, {
      result: { id: "app:fixture", title: "Fixture", kind: "app", subtitle: null, positions: [] },
      icon: "fixture-app.png",
      selected: false,
      index: 0,
      onRun() {},
      onPointerMove() {},
    }),
  );
  assert.match(markup, /<img [^>]*src="fixture-app.png"/);
  assert.doesNotMatch(markup, /linearGradient/);
  assert.match(markup, /h-\[24px\] w-\[24px\]/);
  const builtin = render(
    h(ResultRow, {
      result: { id: "builtin:clipboard-history", kind: "builtin", title: "Fixture", positions: [] },
      selected: false,
      index: 1,
      onRun() {},
      onPointerMove() {},
    }),
  );
  assert.match(builtin, /<span class="[^"]*size-6[^"]*"><svg width="20" height="20"/);
});
