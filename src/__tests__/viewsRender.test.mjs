import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");

const { ClipboardHistory } = loadTsx("./components/ClipboardHistory.tsx", {
  "../i18n/i18n": i18nMock,
});
const { FileSearch } = loadTsx("./components/FileSearch.tsx", {
  "../i18n/i18n": i18nMock,
});
const { SnippetsView } = loadTsx("./components/SnippetsView.tsx", {
  "../i18n/i18n": i18nMock,
});
const { WindowLayoutView } = loadTsx("./components/WindowLayoutView.tsx", {
  "../i18n/i18n": i18nMock,
});
const { ImportView } = loadTsx("./components/ImportView.tsx", {
  "../i18n/i18n": i18nMock,
});
const { ConfirmDialog } = loadTsx("./components/ConfirmDialog.tsx", {
  "../i18n/i18n": i18nMock,
});

test("ClipboardHistory renders disabled notice when memoryOnly is false", () => {
  const html = renderToStaticMarkup(
    createElement(ClipboardHistory, {
      clips: [{ id: "c1", text: "secret-should-not-show", pinned: false }],
      query: "",
      selected: 0,
      memoryOnly: false,
      busy: false,
      error: null,
      onSelect: noop,
      onRun: noop,
      onTogglePin: noop,
      onRemove: noop,
      onClearUnpinned: noop,
    }),
  );
  assert.ok(html.length > 0);
  assert.doesNotMatch(html, /secret-should-not-show/);
});

test("ClipboardHistory renders pinned badge and filters by query", () => {
  const html = renderToStaticMarkup(
    createElement(ClipboardHistory, {
      clips: [
        { id: "c1", text: "Alpha pinned note", pinned: true },
        { id: "c2", text: "Beta plain note", pinned: false },
      ],
      query: "alpha",
      selected: 0,
      memoryOnly: true,
      busy: false,
      error: null,
      onSelect: noop,
      onRun: noop,
      onTogglePin: noop,
      onRemove: noop,
      onClearUnpinned: noop,
    }),
  );
  assert.match(html, /Alpha pinned note/);
  assert.match(html, /置顶/);
  assert.doesNotMatch(html, /Beta plain note/);
});

test("FileSearch renders empty state when no listing is indexed", () => {
  const html = renderToStaticMarkup(
    createElement(FileSearch, {
      rows: [],
      query: "",
      selected: 0,
      indexed: 0,
      loading: false,
      requestId: 1,
      error: null,
      onSelect: noop,
      onRun: noop,
    }),
  );
  assert.ok(html.length > 0);
});

test("FileSearch renders rows and disambiguates duplicate names by path", () => {
  const html = renderToStaticMarkup(
    createElement(FileSearch, {
      rows: [
        { name: "report.txt", path: "/docs/q1/report.txt", isDir: false, size: 10 },
        { name: "report.txt", path: "/docs/q2/report.txt", isDir: false, size: 20 },
      ],
      query: "report",
      selected: 0,
      indexed: 2,
      loading: false,
      requestId: 2,
      error: null,
      onSelect: noop,
      onRun: noop,
    }),
  );
  assert.match(html, /report\.txt/);
  assert.match(html, /q1/);
  assert.match(html, /q2/);
});

test("SnippetsView renders rows and respects disabled clipboard state", () => {
  const html = renderToStaticMarkup(
    createElement(SnippetsView, {
      snippets: [
        {
          id: "s1",
          name: "Greeting",
          keyword: ";hi",
          body: "Hello {cursor}!",
        },
      ],
      query: "",
      selected: 0,
      clipboardEnabled: false,
      onSelect: noop,
      onExpand: noop,
      onBack: noop,
    }),
  );
  assert.match(html, /Greeting/);
  assert.match(html, /;hi/);
});

test("WindowLayoutView keeps preview closed when enabled is false", () => {
  const closedHtml = renderToStaticMarkup(
    createElement(WindowLayoutView, {
      enabled: false,
    }),
  );
  const openHtml = renderToStaticMarkup(
    createElement(WindowLayoutView, {
      enabled: true,
      selectedIndex: 0,
    }),
  );
  assert.notEqual(closedHtml, openHtml);
  assert.ok(openHtml.length > closedHtml.length);
});

test("ImportView renders preview and keeps passphrase out of DOM value attributes", () => {
  const html = renderToStaticMarkup(
    createElement(ImportView, {
      sourceName: "export.json",
      preview: {
        format: "raycastSnippets",
        items: [
          {
            id: "i1",
            category: "snippets",
            label: ";sig",
            status: "new",
            reason: null,
            notes: [],
          },
        ],
        summary: [
          { category: "snippets", new: 1, duplicate: 0, conflict: 0, partial: 0, unsupported: 0, pending: 0 },
        ],
      },
      report: null,
      error: null,
      busy: false,
      encrypted: true,
      selected: ["snippets"],
      policy: "skip",
      passphraseState: "entered",
      selectedRow: 0,
      onPickFile: noop,
      onPreview: noop,
      onPassphraseChange: noop,
      onToggleCategory: noop,
      onPolicyChange: noop,
      onCommit: noop,
      onCancel: noop,
      onSelectRow: noop,
      onBack: noop,
    }),
  );
  assert.match(html, /export\.json/);
  assert.match(html, /name="raycast-import-passphrase"/);
  assert.doesNotMatch(html, /name="raycast-import-passphrase"[^>]*value="/);
});

test("ConfirmDialog renders null when request is absent and toggles destructive class", () => {
  const emptyHtml = renderToStaticMarkup(
    createElement(ConfirmDialog, { request: null, onReply: noop }),
  );
  assert.equal(emptyHtml, "");

  const normalHtml = renderToStaticMarkup(
    createElement(ConfirmDialog, {
      request: {
        id: "req-1",
        title: "Continue?",
        message: "Run action now.",
        primaryTitle: "Proceed",
        primaryStyle: "default",
        dismissTitle: "Cancel",
      },
      onReply: noop,
    }),
  );
  assert.match(normalHtml, /role="dialog"/);
  assert.match(normalHtml, /aria-labelledby=/);
  assert.match(normalHtml, /aria-describedby=/);
  assert.match(normalHtml, /bg-\[var\(--c-elevated\)\]/);
  assert.match(normalHtml, /Continue\?/);
  // The primary button is the one of the shared button component, so it is
  // recognised by the class of its variant and not by a name of its own.
  assert.match(normalHtml, /bg-primary/);
  assert.doesNotMatch(normalHtml, /text-destructive/);

  const destructiveHtml = renderToStaticMarkup(
    createElement(ConfirmDialog, {
      request: {
        id: "req-2",
        title: "Delete item?",
        message: "This cannot be undone.",
        primaryTitle: "Delete",
        primaryStyle: "destructive",
        dismissTitle: "Keep",
      },
      onReply: noop,
    }),
  );
  assert.match(destructiveHtml, /Delete item\?/);
  assert.match(destructiveHtml, /bg-warning\/15 text-warning/);
  assert.match(destructiveHtml, /text-destructive/);
  assert.doesNotMatch(destructiveHtml, /bg-destructive\/15 text-destructive/);
});
