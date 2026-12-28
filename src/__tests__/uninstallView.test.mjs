import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("en-US");
const { UninstallView } = loadTsx("./components/UninstallView.tsx", {
  "../i18n/i18n": i18nMock,
});

const entries = [
  {
    id: "com.example.first",
    name: "First App",
    version: "1.2.3",
    location: "/Applications",
  },
  {
    id: "com.example.second",
    name: "Second App",
    version: "",
    location: "/Applications/Utilities",
  },
];

test("the uninstall page lists the applications with their version and place", () => {
  const html = renderToStaticMarkup(
    createElement(UninstallView, {
      entries,
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onRequestUninstall: noop,
    }),
  );
  assert.match(html, /First App/);
  assert.match(html, /1\.2\.3/);
  assert.match(html, /\/Applications\/Utilities/);
  assert.match(html, /aria-selected="true"/);
});

test("the uninstall page says when there is nothing to uninstall", () => {
  const html = renderToStaticMarkup(
    createElement(UninstallView, {
      entries: [],
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onRequestUninstall: noop,
    }),
  );
  assert.match(html, /No application to uninstall/);
});

test("the uninstall page reports a reading that failed", () => {
  const html = renderToStaticMarkup(
    createElement(UninstallView, {
      entries: [],
      selectedIndex: 0,
      loading: false,
      error: "the applications could not be read",
      onSelect: noop,
      onRequestUninstall: noop,
    }),
  );
  assert.match(html, /the applications could not be read/);
});
