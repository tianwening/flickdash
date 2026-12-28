import assert from "node:assert/strict";
import test from "node:test";
import { loadTsx } from "./tsxHarness.mjs";

const i18n = await import("../i18n/i18n.ts");
await i18n.loadLocale("zh-CN");

const contract = await import("../interaction/contract.ts");
const subviews = await import("../launcher/subviews.ts");
const keyboard = await import("../launcher/keyboard.ts");
const emojiLogic = await import("../lib/emojiLogic.ts");
const clipboardLogic = loadTsx("./lib/clipboardLogic.ts", {
  "../i18n/i18n": i18n,
});
const notesLib = await import("../lib/notes.ts");
const bookmarksLib = await import("../lib/bookmarks.ts");
const windowLayoutLib = loadTsx("./lib/windowLayout.ts", {
  "../i18n/i18n": i18n,
});
const { buildActionsForContext } = loadTsx("./actions/registry.ts", {
  "../interaction/contract": contract,
  "../lib/emojiLogic": emojiLogic,
});

function makeDeps(overrides = {}) {
  const calls = [];
  const deps = {
    platform: "macos",
    t: i18n.t,
    translateText: i18n.translateText,
    providerLabel: (p) => p,
    runResult: (r) => calls.push(["runResult", r.id]),
    openFile: (file, index) => calls.push(["openFile", file.path, index]),
    previewFile: (file) => calls.push(["previewFile", file.path]),
    revealPath: (path) => calls.push(["revealPath", path]),
    copyText: (text) => calls.push(["copyText", text]),
    expandSnippet: (index) => calls.push(["expandSnippet", index]),
    copySnippetByKeyword: (kw) => calls.push(["copySnippetByKeyword", kw]),
    uninstallById: (id, name) => calls.push(["uninstallById", id, name]),
    controlApp: (id, name, action) => calls.push(["controlApp", id, name, action]),
    editLink: (id) => calls.push(["editLink", id]),
    duplicateLink: (title) => calls.push(["duplicateLink", title]),
    deleteLink: (id) => calls.push(["deleteLink", id]),
    killProcess: (entry, force) => calls.push(["killProcess", entry.pids[0], force]),
    openBookmark: (url) => calls.push(["openBookmark", url]),
    upgradePackage: (pkg) => calls.push(["upgradePackage", pkg.id]),
    upgradeAllPackages: (provider) => calls.push(["upgradeAllPackages", provider]),
    diagnosePackages: (provider) => calls.push(["diagnosePackages", provider]),
    openPackagesView: (q) => calls.push(["openPackagesView", q]),
    previewLayout: (id) => calls.push(["previewLayout", id]),
    applyLayoutReal: (id) => calls.push(["applyLayoutReal", id]),
    openNote: (id) => calls.push(["openNote", id]),
    createNote: () => calls.push(["createNote"]),
    createDailyNote: () => calls.push(["createDailyNote"]),
    togglePinNote: (id, pinned) => calls.push(["togglePinNote", id, pinned]),
    deleteNote: (id, title) => calls.push(["deleteNote", id, title]),
    openSettings: (section) => calls.push(["openSettings", section]),
    confirm: (req) => calls.push(["confirm", req]),
    ...overrides,
  };
  return { deps, calls };
}

test("P0 clipboard: filtering text A and link B by link targets only B and never touches A", () => {
  const clips = [
    { id: "clip-a", text: "plain text note A", kind: "text", createdAt: 1000, lastUsed: 1000, byteSize: 17, pinned: false },
    { id: "clip-b", text: "https://example.com/b", kind: "text", createdAt: 1001, lastUsed: 1001, byteSize: 21, pinned: false },
  ];
  const linkRows = clipboardLogic.clipRows(clips, "", "link");
  assert.equal(linkRows.length, 1);
  assert.equal(linkRows[0].clip.id, "clip-b");

  const emptyRows = clipboardLogic.clipRows(clips, "", "color");
  assert.equal(emptyRows.length, 0);
  assert.equal(emptyRows[0], undefined);
});

test("P0 shortcuts: Mod+Shift+P pin never collides with Mod+P filter; Mod+Enter never triggers plain Enter", () => {
  assert.equal(contract.isFilterShortcut({ key: "p", metaKey: true }), true);
  assert.equal(contract.isFilterShortcut({ key: "p", ctrlKey: true }), true);
  assert.equal(contract.isFilterShortcut({ key: "p", metaKey: true, shiftKey: true }), false);
  assert.equal(contract.isFilterShortcut({ key: "p", metaKey: true, altKey: true }), false);
  assert.equal(contract.isFilterShortcut({ key: "p", metaKey: true, repeat: true }), false);
  assert.equal(contract.isFilterShortcut({ key: "p", metaKey: true, keyCode: 229 }), false);

  assert.equal(contract.isPinShortcut({ key: "p", metaKey: true, shiftKey: true }), true);
  assert.equal(contract.isPinShortcut({ key: "p", metaKey: true }), false);
  assert.equal(subviews.subviewKeyAction("clipboard", { key: "p", metaKey: true, ctrlKey: false, shiftKey: true }), "pin");
  assert.equal(subviews.subviewKeyAction("clipboard", { key: "p", metaKey: true, ctrlKey: false, shiftKey: false }), "none");
  assert.equal(subviews.subviewKeyAction("clipboard", { key: "Backspace", metaKey: true, ctrlKey: false, shiftKey: false }), "remove");
  assert.equal(subviews.subviewKeyAction("clipboard", { key: "Backspace", metaKey: true, ctrlKey: false, shiftKey: false, repeat: true }), "none");

  assert.equal(contract.isActionShortcut({ key: "k", metaKey: true }), true);
  assert.equal(contract.isActionShortcut({ key: "k", metaKey: true, shiftKey: true }), false);
  assert.equal(contract.isActionShortcut({ key: "k", metaKey: true, repeat: true }), false);
  assert.equal(contract.isActionShortcut({ key: "k", metaKey: true, keyCode: 229 }), false);

  assert.equal(keyboard.keyAction({ key: "Enter", keyCode: 13, metaKey: true, nativeEvent: { isComposing: false } }), "none");
  assert.equal(keyboard.keyAction({ key: "Enter", keyCode: 13, repeat: true, nativeEvent: { isComposing: false } }), "none");
  assert.equal(keyboard.keyAction({ key: "Enter", keyCode: 13, nativeEvent: { isComposing: false } }), "run");
  assert.equal(keyboard.keyAction({ key: "Escape", keyCode: 27, repeat: true, nativeEvent: { isComposing: false } }), "none");
});

test("P0 overlays: nextOverlayState enforces single active layer and atomic K <-> P switching", () => {
  let state = "none";
  state = contract.nextOverlayState(state, { type: "toggle-actions", available: true });
  assert.equal(state, "actions");
  state = contract.nextOverlayState(state, { type: "toggle-filter", available: true });
  assert.equal(state, "filter");
  state = contract.nextOverlayState(state, { type: "toggle-actions", available: true });
  assert.equal(state, "actions");
  state = contract.nextOverlayState(state, { type: "toggle-actions", available: true });
  assert.equal(state, "none");
  state = contract.nextOverlayState(state, { type: "toggle-filter", available: false });
  assert.equal(state, "none");
  state = contract.nextOverlayState(state, { type: "toggle-menu", available: true });
  assert.equal(state, "menu");
  state = contract.nextOverlayState(state, { type: "toggle-actions", available: true });
  assert.equal(state, "actions");
  state = contract.nextOverlayState(state, { type: "close" });
  assert.equal(state, "none");
});

test("P0 window layout: actions include preview/real/copy/settings and refuse dispatch when disabled", () => {
  const preset = windowLayoutLib.layoutPresets()[0];
  const { deps, calls } = makeDeps();

  const enabledActions = buildActionsForContext(
    { type: "window-layout", preset, enabled: true },
    deps,
  );
  const preview = enabledActions.find((a) => a.id === "layout-preview");
  const applyReal = enabledActions.find((a) => a.id === "layout-apply-real");
  assert.ok(preview && !preview.disabled && preview.section === "primary");
  assert.ok(applyReal && !applyReal.disabled && applyReal.section === "manage");
  preview.onSelect();
  applyReal.onSelect();
  assert.deepEqual(calls, [
    ["previewLayout", preset.id],
    ["applyLayoutReal", preset.id],
  ]);

  calls.length = 0;
  const disabledActions = buildActionsForContext(
    { type: "window-layout", preset, enabled: false },
    deps,
  );
  const disabledPreview = disabledActions.find((a) => a.id === "layout-preview");
  const disabledReal = disabledActions.find((a) => a.id === "layout-apply-real");
  assert.equal(disabledPreview?.disabled, true);
  assert.equal(disabledReal?.disabled, true);
  disabledPreview.onSelect();
  disabledReal.onSelect();
  assert.equal(calls.length, 0);
});

test("P0 files: primary action is openFile, followed by quick-look, reveal, and copy-path", () => {
  const { deps, calls } = makeDeps({ platform: "windows" });
  const file = { path: "C:\\docs\\report.pdf", name: "report.pdf", isDir: false, size: 1200, modified: 1000 };
  const actions = buildActionsForContext({ type: "files", file, index: 2 }, deps);
  assert.equal(actions[0].id, "file-open");
  assert.equal(actions[1].id, "file-quick-look");
  assert.deepEqual(actions[1].shortcut, ["Ctrl", "Y"]);
  assert.equal(actions[2].id, "file-reveal");
  assert.deepEqual(actions[2].shortcut, ["Ctrl", "↵"]);
  assert.equal(actions[3].id, "file-copy-path");
  assert.deepEqual(actions[3].shortcut, ["Ctrl", "⇧", "C"]);

  actions[0].onSelect();
  actions[1].onSelect();
  actions[2].onSelect();
  actions[3].onSelect();
  assert.deepEqual(calls, [
    ["openFile", file.path, 2],
    ["previewFile", file.path],
    ["revealPath", file.path],
    ["copyText", file.path],
  ]);
});

test("P0 destructive confirmation: uninstall, force-kill, and note delete require confirm and cancel safely", () => {
  const { deps, calls } = makeDeps();
  const uninstallActions = buildActionsForContext(
    { type: "uninstall", entry: { id: "app-1", name: "DemoApp", version: "1.0", location: "/Applications/DemoApp.app", sizeBytes: null } },
    deps,
  );
  const uninstallBtn = uninstallActions.find((a) => a.id === "app-uninstall");
  assert.equal(uninstallBtn.destructive, true);
  uninstallBtn.onSelect();
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], "confirm");
  assert.equal(calls[0][1].destructive, true);

  calls.length = 0;
  const procActions = buildActionsForContext(
    {
      type: "processes",
      process: {
        id: "pid:999",
        name: "demo",
        iconPath: null,
        count: 1,
        cpuValue: 1,
        cpuPercent: "1.0%",
        memoryKb: 1000,
        memory: "1000 KB",
        pids: [999],
      },
    },
    deps,
  );
  const forceKill = procActions.find((a) => a.id === "process-force-kill");
  assert.equal(forceKill.destructive, true);
  forceKill.onSelect();
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], "confirm");
  assert.equal(calls[0][1].destructive, true);

  calls.length = 0;
  const noteActions = buildActionsForContext(
    { type: "notes", note: { id: "n1", title: "Temp", content: "hi", pinned: false, dailyDate: null, createdAt: 1000, updatedAt: 1000 } },
    deps,
  );
  const noteDelete = noteActions.find((a) => a.id === "note.delete");
  assert.equal(noteDelete.destructive, true);
  noteDelete.onSelect();
  assert.equal(calls.length, 1);
  assert.equal(calls[0][0], "confirm");
  assert.equal(calls[0][1].destructive, true);
});

test("P1 view derivation and filters: VIEW_IDS tracks SUBVIEWS and notes/bookmarks/layout filter cleanly", () => {
  assert.ok(contract.VIEW_IDS.includes("root"));
  assert.ok(contract.VIEW_IDS.includes("plugin"));
  assert.ok(contract.VIEW_IDS.includes("settings"));
  for (const id of subviews.SUBVIEWS) {
    assert.ok(contract.VIEW_IDS.includes(id));
  }
  assert.equal(contract.FILTERABLE_VIEWS.has("clipboard"), true);
  assert.equal(contract.FILTERABLE_VIEWS.has("notes"), true);
  assert.equal(contract.FILTERABLE_VIEWS.has("window-layout"), true);
  assert.equal(contract.FILTERABLE_VIEWS.has("bookmarks"), true);
  assert.equal(contract.FILTERABLE_VIEWS.has("snippets"), false);
  assert.equal(contract.FILTERABLE_VIEWS.has("processes"), true);
  assert.equal(contract.FILTERABLE_VIEWS.has("uninstall"), false);

  const now = Date.now();
  const notes = [
    { id: "1", title: "Pinned", content: "a", pinned: true, dailyDate: null, createdAt: now, updatedAt: now },
    { id: "2", title: "Today", content: "b", pinned: false, dailyDate: "2026-12-26", createdAt: now, updatedAt: now },
    { id: "3", title: "Regular", content: "c", pinned: false, dailyDate: null, createdAt: now, updatedAt: now },
  ];
  assert.deepEqual(notesLib.noteRows(notes, "", "pinned").map((n) => n.id), ["1"]);
  assert.deepEqual(notesLib.noteRows(notes, "", "daily").map((n) => n.id), ["2"]);
  assert.deepEqual(notesLib.noteRows(notes, "", "regular").map((n) => n.id), ["1", "3"]);

  const bms = [
    { bookmark: { id: "1", browser: "Safari", profile: "Default", title: "A", url: "https://a.test", folder_path: "", date_added: null }, score: 1, domain: "a.test" },
    { bookmark: { id: "2", browser: "Chrome", profile: "Default", title: "B", url: "https://b.test", folder_path: "", date_added: null }, score: 1, domain: "b.test" },
  ];
  assert.deepEqual(bookmarksLib.bookmarkBrowsers(bms), ["Chrome", "Safari"]);
  assert.deepEqual(bookmarksLib.filterBookmarksByBrowser(bms, "Safari").map((b) => b.bookmark.id), ["1"]);

  const halves = windowLayoutLib.filterLayoutPresets(windowLayoutLib.layoutPresets(), "", "half");
  assert.ok(halves.length > 0 && halves.every((p) => p.group === "half"));
});
