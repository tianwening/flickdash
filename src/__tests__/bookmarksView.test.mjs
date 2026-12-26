import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import ts from "typescript";
import {
  detectHotkeyConflict,
  normalizeShortcut,
  shortcutFromKeyEvent,
} from "../settings/commandHotkeys.ts";

function loadTsx(relativePath, localMocks = {}) {
  const url = new URL(relativePath, import.meta.url);
  const source = readFileSync(url, "utf8");
  const { outputText } = ts.transpileModule(source, {
    fileName: relativePath,
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
      esModuleInterop: true,
    },
  });
  const baseRequire = createRequire(url);
  const req = (id) => {
    if (Object.prototype.hasOwnProperty.call(localMocks, id)) return localMocks[id];
    return baseRequire(id);
  };
  const exports = {};
  new Function("require", "exports", outputText)(req, exports);
  return exports;
}

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("en-US");
const { BookmarksView } = loadTsx("../components/BookmarksView.tsx", {
  "../i18n/i18n": i18nMock,
  "./ui/EmptyState": {
    EmptyState: ({ title, hint, hintRole }) =>
      createElement(
        "div",
        { className: "empty" },
        createElement("div", { className: "empty-title" }, title),
        hint ? createElement("div", { className: "empty-hint", role: hintRole }, hint) : null,
      ),
  },
  "./ui/LoadingState": {
    LoadingState: ({ label }) => createElement("div", { role: "status" }, label),
  },
});

test("BookmarksView renders loading, error, empty, and active row states", () => {
  const loadingHtml = renderToStaticMarkup(
    createElement(BookmarksView, {
      items: [],
      selectedIndex: 0,
      loading: true,
      onSelect: noop,
      onOpen: noop,
    }),
  );
  assert.match(loadingHtml, /Opening folded pages…/);

  const errorHtml = renderToStaticMarkup(
    createElement(BookmarksView, {
      items: [],
      selectedIndex: 0,
      error: "read failed",
      onSelect: noop,
      onOpen: noop,
    }),
  );
  assert.match(errorHtml, /read failed/);

  const emptyHtml = renderToStaticMarkup(
    createElement(BookmarksView, {
      items: [],
      selectedIndex: 0,
      onSelect: noop,
      onOpen: noop,
    }),
  );
  assert.match(emptyHtml, /No matching bookmarks/);

  const listHtml = renderToStaticMarkup(
    createElement(BookmarksView, {
      items: [
        {
          bookmark: {
            id: "b1",
            browser: "chrome",
            profile: "Default",
            title: "Rust Docs",
            url: "https://doc.rust-lang.org",
            folder_path: "Dev",
            date_added: null,
          },
          score: 100,
          domain: "doc.rust-lang.org",
        },
      ],
      selectedIndex: 0,
      onSelect: noop,
      onOpen: noop,
    }),
  );
  assert.match(listHtml, /Rust Docs/);
  assert.match(listHtml, /doc\.rust-lang\.org/);
  assert.match(listHtml, /aria-selected="true"/);
});

test("command hotkey recording and conflict detection regressions", () => {
  assert.equal(
    shortcutFromKeyEvent({ key: "k", metaKey: true, shiftKey: true }),
    "cmd+shift+k",
  );
  assert.equal(shortcutFromKeyEvent({ key: "Meta", metaKey: true }), null);
  assert.equal(normalizeShortcut("CMD+ALT+1"), "cmd+alt+1");
  const existing = [
    { command_id: "app:notes", shortcut: "cmd+shift+n", enabled: true, updated_at: 1 },
  ];
  assert.match(
    detectHotkeyConflict("app:mail", "cmd+shift+n", "alt+space", existing) ?? "",
    /Conflicts with app:notes/,
  );
  assert.equal(
    detectHotkeyConflict("app:notes", "cmd+shift+n", "alt+space", existing),
    null,
  );
});
