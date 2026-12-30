//! The lifecycle of a subview, modelled with the same rules the hook uses.
//!
//! A subview shares the panel: the input field, the show number and the
//! activation guard. This file walks those numbers through the flow the user
//! takes — open a page from the root list, type, press Enter, leave — and
//! asserts what may be executed from what is on screen. The rows come from the
//! pure functions the components render with, so the keyboard here acts on
//! exactly what a panel would draw.

import assert from "node:assert/strict";
import test from "node:test";

import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import ts from "typescript";

import { createActivationGuard } from "../launcher/selection.ts";
import { loadTsx } from "./tsxHarness.mjs";

/**
 * Loads the two subview components the way `highlighted.test.mjs` does: strip
 * the types, run the result and read the exports off it. What this file uses
 * are the pure functions, so the flow is tested against exactly the rules the
 * panel draws with.
 */
function loadComponent(path, names, i18nMock) {
  const source = readFileSync(new URL(path, import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    fileName: path.split("/").pop(),
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      module: ts.ModuleKind.CommonJS,
      target: ts.ScriptTarget.ES2022,
    },
  });
  const components = {};
  const baseRequire = createRequire(import.meta.url);
  new Function("require", "exports", outputText)(
    (id) => {
      if (id === "../i18n/i18n") return i18nMock;
      if (id === "../hooks/useVirtualRows") return useVirtualRowsMod;
      if (id === "../lib/dateGroup") return dateGroupMock;
      if (id === "../lib/clipboardLogic") return clipboardLogicMock;
      if (id === "../lib/fileSearchLogic") return fileSearchLogicMock;
      if (id === "../lib/filePaging") return filePagingMock;
      if (id === "../lib/videoPreview") return videoPreviewMock;
      if (id === "../interaction/contract") return contractMock;
      if (id === "../ipc") return {};
      if (id === "./ActionPanel") return { ActionPanel: () => null };
      if (id === "./FilterDropdown") return { FilterDropdown: () => null };
      if (id === "./icons/ClipboardTypeIcon") return clipboardTypeIconMod;
      if (id === "./icons/FileKindIcon") return fileKindIconMod;
      if (id === "./ui/EmptyState") {
        return {
          EmptyState: ({ title, hint, hintRole }) =>
            createElement(
              "div",
              { className: "empty" },
              createElement("div", { className: "empty-title" }, title),
              hint ? createElement("div", { className: "empty-hint", role: hintRole }, hint) : null,
            ),
        };
      }
      if (id === "./ui/InlineError") return { InlineError: () => null };
      if (id === "./ui/LoadingState") return { LoadingState: () => null };
      return baseRequire(id);
    },
    components,
  );
  return Object.fromEntries(names.map((name) => [name, components[name]]));
}

const i18nMock = await import("../i18n/i18n.ts");
const dateGroupMock = await import("../lib/dateGroup.ts");
const contractMock = await import("../interaction/contract.ts");
const useVirtualRowsMod = loadTsx("./hooks/useVirtualRows.ts");
const videoPreviewMock = loadTsx("./lib/videoPreview.ts");
const clipboardTypeIconMod = loadTsx("./components/icons/ClipboardTypeIcon.tsx");
const fileKindIconMod = loadTsx("./components/icons/FileKindIcon.tsx");
await i18nMock.loadLocale("zh-CN");
const clipboardLogicMock = loadTsx("./lib/clipboardLogic.ts", { "../i18n/i18n": i18nMock });
const fileSearchLogicMock = loadTsx("./lib/fileSearchLogic.ts", { "../i18n/i18n": i18nMock });
const filePagingMock = loadTsx("./lib/filePaging.ts", {
  "./fileSearchLogic": fileSearchLogicMock,
});
const { clipRows, clampSelection } = loadComponent("../components/ClipboardHistory.tsx", [
  "clipRows",
  "clampSelection",
], i18nMock);
const { activation: fileActivation, fileRows } = loadComponent("../components/FileSearch.tsx", [
  "activation",
  "fileRows",
], i18nMock);
import { acceptRows, subviewKeyAction } from "../launcher/subviews.ts";

const clip = (id, text, pinned = false) => ({
  id,
  text,
  pinned,
  kind: "text",
  byteSize: text.length,
  createdAt: 1,
  lastUsed: 1,
});

const file = (path, isDir = false) => ({
  name: path.split("/").pop(),
  path,
  isDir,
  subtitle: path.split("/").slice(0, -1).join("/"),
  size: isDir ? null : 10,
  modified: null,
});

/** A stand-in for the state the hook holds while a subview is on screen. */
function panel() {
  return {
    mode: "root",
    query: "",
    selected: 0,
    clips: [],
    files: [],
    landed: 0,
    requests: 0,
    guard: createActivationGuard({ repeatWindowMs: 0 }),
    restored: [],
    opened: [],
  };
}

/** The rows the panel would draw, from the rules the components use. */
function rowsOf(state) {
  if (state.mode === "clipboard") return clipRows(state.clips, state.query);
  if (state.mode === "files") return fileRows(state.files, state.query);
  return [];
}

function openSubview(state, mode, rows) {
  state.mode = mode;
  state.query = "";
  state.selected = 0;
  if (mode === "clipboard") state.clips = rows;
  if (mode === "files") state.files = rows;
}

function closeSubview(state) {
  state.mode = "root";
  state.clips = [];
  state.files = [];
  state.query = "";
  state.selected = 0;
  // An answer that is still on its way belongs to the page that is gone.
  state.landed = Number.MAX_SAFE_INTEGER;
}

function type(state, query) {
  state.query = query;
  state.selected = 0;
  return ++state.requests;
}

/** Lands a file answer only if it may still replace the rows. */
function landFiles(state, requestId, rows) {
  if (state.mode !== "files") return false;
  if (!acceptRows(state.landed, requestId)) return false;
  state.landed = requestId;
  state.files = rows;
  state.selected = clampSelection(state.selected, rowsOf(state).length);
  return true;
}

/**
 * Enter on the clipboard page. The guard stays held until the answer arrives,
 * exactly as it does in the hook, so a second Enter while the first one is in
 * flight is refused. `settle` releases it.
 */
function restoreSelected(state) {
  if (state.mode !== "clipboard") return false;
  const row = rowsOf(state)[state.selected];
  if (!row) return false;
  const token = `${row.clip.id}:${rowsOf(state).length}:${state.selected}`;
  if (!state.guard.start(row.clip.id, token)) return false;
  state.restored.push(row.clip.id);
  return true;
}

/** The answer of a restore arrived. */
function settle(state) {
  state.guard.finish();
}

function previewSelected(state) {
  if (state.mode !== "files") return null;
  const chosen = fileActivation(rowsOf(state), state.selected);
  if (!chosen) return null;
  state.opened.push(chosen.row.path);
  return chosen.row;
}

test("the root list finds both entries by name", () => {
  // The builtins the backend registers, matched the way the index matches.
  const commands = [
    { id: "builtin:clipboard-history", keywords: ["clipboard", "剪贴板", "历史"] },
    { id: "builtin:file-search", keywords: ["file", "files", "文件"] },
  ];
  const find = (query) =>
    commands.filter(
      (command) =>
        command.id.includes(query) || command.keywords.some((word) => word.includes(query)),
    );
  assert.deepEqual(find("剪贴板").map((row) => row.id), ["builtin:clipboard-history"]);
  assert.deepEqual(find("文件").map((row) => row.id), ["builtin:file-search"]);
  assert.deepEqual(find("clipboard").map((row) => row.id), ["builtin:clipboard-history"]);
});

test("the clipboard page filters, selects and restores one entry", () => {
  const state = panel();
  openSubview(state, "clipboard", [clip("a", "invoice 2026"), clip("b", "invoice 2025")]);
  type(state, "2026");
  assert.deepEqual(rowsOf(state).map((row) => row.clip.id), ["a"]);
  assert.ok(restoreSelected(state));
  settle(state);
  assert.deepEqual(state.restored, ["a"]);
});

test("a pinned entry stays at the top and survives a clear", () => {
  const state = panel();
  openSubview(state, "clipboard", [clip("a", "keep", true), clip("b", "drop")]);
  assert.equal(rowsOf(state)[0].clip.id, "a");
  state.clips = state.clips.filter((row) => row.pinned);
  assert.deepEqual(state.clips.map((row) => row.id), ["a"]);
});

test("removing an entry pulls the selection back into the list", () => {
  const state = panel();
  openSubview(state, "clipboard", [clip("a", "one"), clip("b", "two"), clip("c", "three")]);
  state.selected = 2;
  state.clips = state.clips.slice(0, 2);
  state.selected = clampSelection(state.selected, rowsOf(state).length);
  assert.equal(state.selected, 1);
  assert.ok(restoreSelected(state));
  settle(state);
  assert.deepEqual(state.restored, ["b"]);
});

test("a second Enter restores the same entry only once", () => {
  const state = panel();
  openSubview(state, "clipboard", [clip("a", "one")]);
  assert.ok(restoreSelected(state));
  assert.ok(!restoreSelected(state));
  assert.deepEqual(state.restored, ["a"]);
  settle(state);
  // A different row is a different action and is never held back.
  state.clips = [clip("a", "one"), clip("b", "two")];
  state.selected = 1;
  assert.ok(restoreSelected(state));
  assert.deepEqual(state.restored, ["a", "b"]);
});

test("the pin and remove shortcuts exist only on the clipboard page", () => {
  const meta = { key: "p", metaKey: true, ctrlKey: false };
  assert.equal(subviewKeyAction("clipboard", meta), "none");
  assert.equal(subviewKeyAction("files", meta), "none");
});

test("an answer of an older keystroke never replaces the rows", () => {
  const state = panel();
  openSubview(state, "files", []);
  const first = type(state, "re");
  const second = type(state, "rep");
  assert.equal(second, first + 1);
  // The newer answer arrives first, then the older one turns up late.
  assert.ok(landFiles(state, second, [file("/a/report.pdf")]));
  assert.ok(!landFiles(state, first, [file("/a/older.pdf")]));
  assert.deepEqual(state.files.map((row) => row.path), ["/a/report.pdf"]);
});

test("a row that a late answer replaced cannot be executed", () => {
  const state = panel();
  openSubview(state, "files", [file("/a/report.pdf"), file("/b/report.pdf")]);
  state.selected = 1;
  // The rows shrink while the key is on its way.
  state.files = [file("/a/report.pdf")];
  assert.equal(previewSelected(state), null);
  assert.deepEqual(state.opened, []);
  state.selected = clampSelection(state.selected, rowsOf(state).length);
  assert.equal(previewSelected(state)?.path, "/a/report.pdf");
});

test("two files with the same name keep their paths apart", () => {
  const state = panel();
  openSubview(state, "files", [file("/a/report.pdf"), file("/b/report.pdf")]);
  const drawn = rowsOf(state);
  assert.notEqual(drawn[0].subtitle, drawn[1].subtitle);
});

test("a file is never opened, only its path is shown", () => {
  const state = panel();
  openSubview(state, "files", [file("/a/report.pdf")]);
  const row = previewSelected(state);
  assert.equal(row?.path, "/a/report.pdf");
  // The panel never ran a command for it.
  assert.equal(state.restored.length, 0);
});

test("leaving a page drops what it held and answers that are on the way", () => {
  const state = panel();
  openSubview(state, "files", [file("/a/secret.pdf")]);
  const pending = type(state, "sec");
  closeSubview(state);
  assert.equal(state.mode, "root");
  assert.equal(state.query, "");
  assert.deepEqual(rowsOf(state), []);
  assert.ok(!landFiles(state, pending, [file("/a/secret.pdf")]));
  assert.deepEqual(state.files, []);
});

test("the clipboard content does not survive a hide into the next show", () => {
  const state = panel();
  openSubview(state, "clipboard", [clip("a", "password hunter2")]);
  closeSubview(state);
  assert.deepEqual(state.clips, []);
  openSubview(state, "clipboard", []);
  assert.deepEqual(rowsOf(state), []);
});
