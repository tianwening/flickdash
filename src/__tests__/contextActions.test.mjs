import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { SUBVIEWS } from "../launcher/subviews.ts";
import { ACTION_SECTION_ORDER } from "../interaction/contract.ts";
import { loadTsx } from "./tsxHarness.mjs";

const i18n = await import("../i18n/i18n.ts");
await i18n.loadLocale("zh-CN");
const mocks = { "../i18n/i18n": i18n };
const { buildActionsForContext, canPreviewFile, ROOT_PROVIDER_REGISTRY } = loadTsx(
  "./actions/registry.ts",
  mocks,
);
const { defaultActionIndex, filterActions, hotkeyAction, resolveHighlight } = loadTsx(
  "./components/ActionPanel.tsx",
  mocks,
);
const { clipboardActionPlan } = loadTsx("./components/ClipboardHistory.tsx", mocks);
const { storeActionPlan, storeUninstallTarget } = loadTsx(
  "./components/ExtensionStoreView.tsx",
  mocks,
);

function check(actions, primary) {
  const ids = new Set();
  const bindings = new Set(["mod+k", "mod+p"]);
  const labels = new Set();
  let rank = -1;
  for (const action of actions) {
    const { id, section, hotkey, shortcut } = action;
    assert.ok(id.trim() && !ids.has(id), `duplicate or empty action ID: ${id}`);
    ids.add(id);
    assert.ok(Object.hasOwn(ACTION_SECTION_ORDER, section), `${id}: unknown section ${section}`);
    assert.ok(ACTION_SECTION_ORDER[section] >= rank, `${id}: out of order`);
    rank = ACTION_SECTION_ORDER[section];
    if (action.destructive) assert.equal(rank, ACTION_SECTION_ORDER.destructive, id);
    if (hotkey) {
      const binding = [...["mod", "shift", "alt"].filter(k => hotkey[k]), hotkey.key.toLowerCase()].join("+");
      assert.ok(!bindings.has(binding), `${id}: conflicting hotkey ${binding}`);
      bindings.add(binding);
    }
    if (shortcut?.length) {
      const label = shortcut.join("+").replace("↵", "↩").toLowerCase();
      assert.ok(!labels.has(label), `${id}: conflicting shortcut ${label}`);
      labels.add(label);
    }
  }
  assert.deepEqual(actions.filter(a => a.section === "primary").map(a => a.id), primary ? [primary] : []);
  if (primary) assert.equal(actions[0].id, primary);
  const selected = actions[defaultActionIndex(actions)];
  if (selected) {
    assert.ok(!selected.disabled && !selected.destructive);
    assert.ok(ACTION_SECTION_ORDER[selected.section] < ACTION_SECTION_ORDER.danger);
  }
}

const file = { name: "demo.txt", path: "/demo.txt" };
const desktop = (mode, kind) => ({ type: "desktop-search", mode, entry: { kind, id: "demo", title: file.name, path: file.path } });
const processRow = { name: "demo", pids: [11] };
const views = {
  files: ["file-open", { type: "files", file, index: 0 }],
  "file-contents": ["file-open", desktop("file-contents", "file")],
  screenshots: ["file-open", desktop("screenshots", "file")],
  "search-windows": ["desktop-switch-window", desktop("search-windows", "window")],
  workspaces: ["desktop-preview-workspace", desktop("workspaces", "workspace")],
  snippets: ["snippet-expand", { type: "snippets", snippet: { keyword: "demo" }, index: 0 }],
  notes: ["note.open", { type: "notes", note: { id: "demo", title: "demo" } }],
  "window-layout": ["layout-preview", { type: "window-layout", preset: { id: "left" }, enabled: true }],
  bookmarks: ["bookmark-open", { type: "bookmarks", bookmark: { bookmark: { url: "https://example.com" } } }],
  browser: ["browser-tab-activate", { type: "browser", tab: { hostId: "demo", id: 1 } }],
  emoji: ["emoji-copy", { type: "emoji", entry: { name: "star" }, renderedChar: "⭐", primaryAction: "copy" }],
  "apple-shortcuts": ["apple-shortcut-run", { type: "apple-shortcuts", shortcut: { name: "demo" } }],
  powertoys: ["powertoys-refresh", { type: "powertoys" }],
  processes: ["process-terminate", { type: "processes", process: processRow }],
  monitor: ["monitor-process-detail", { type: "monitor", process: processRow }],
  uninstall: [null, { type: "uninstall", entry: { id: "demo", name: "demo" } }],
  packages: ["package-upgrade", { type: "packages", pkg: { provider: "brew", id: "demo" } }],
};
const roots = {
  app: "app-copy-name", link: "link-edit", snippet: "snippet-copy", file: "file-open",
  builtin: "command-copy-id", plugin: "command-copy-id", calculator: "calc-copy-expression",
};

test("every subview and home kind has a scenario and a documented action policy", () => {
  assert.deepEqual([...SUBVIEWS].sort(), [...Object.keys(views), "clipboard", "store"].sort());
  assert.deepEqual(Object.keys(ROOT_PROVIDER_REGISTRY).sort(), Object.keys(roots).sort());
  const doc = readFileSync(new URL("../../docs/design/CONTEXT_ACTIONS.md", import.meta.url), "utf8");
  const documented = [...doc.matchAll(/^\| `((?:root|view)\/[\w-]+)` \| .+ \| .+ \|$/gm)].map(m => m[1]);
  assert.deepEqual(documented.sort(), [
    ...SUBVIEWS.map(id => "view/" + id), ...Object.keys(roots).map(id => "root/" + id),
  ].sort());
});

const noop = () => {};
for (const platform of ["macos", "windows"]) {
  const deps = {
    platform, t: key => key, translateText: key => key, providerLabel: key => key,
    desktopSearch: { open: noop, run: noop }, activateBrowserTab: noop, closeBrowserTab: noop,
    previewFile: noop, toggleFavorite: noop, reorderFavorites: noop, continueFiles: noop, openFileSearch: noop,
    openProcesses: noop,
  };
  for (const [name, [primary, context]] of Object.entries(views)) {
    test(`${platform} / ${name}`, () => check(buildActionsForContext(context, deps), primary));
  }
  for (const [kind, expected] of Object.entries(roots)) {
    test(`${platform} / root / ${kind}`, () => {
      const result = { kind, id: kind + ":/demo.txt", title: "demo", subtitle: "https://example.com" };
      const context = { type: "root", result, packageRows: [], favoriteIds: ["a","b",result.id,"c"] };
      for (const details of [null, { path: "/demo", isRunning: true, uninstallId: "demo" }]) {
        const calls = [];
        const actions = buildActionsForContext({ ...context, details }, { ...deps, runResult: r => calls.push(r.id) });
        check(actions, kind === "file" ? "file-open" : "open");
        assert.ok(actions.some(a => a.id === expected));
        if (kind === "app") assert.equal(actions.some(a => a.id === "app-quit"), Boolean(details));
        actions[0].onSelect();
        assert.deepEqual(calls, [result.id]);
      }
    });
  }
  test(`${platform} / clipboard`, () => {
    const row = (text, contentType, pinned) => ({
      clip: { id: "c1", text, pinned },
      preview: text,
      pinned,
      contentType,
      badge: null,
    });
    const rows = [
      null,
      row("hello", "text", false),
      row("https://example.com/a", "link", true),
      row("#ff8800", "color", false),
      row("", "image", false),
    ];
    for (const active of rows) {
      check(clipboardActionPlan({ platform, active, unpinned: 1, total: 2, running: false, hasClearAll: true }), active ? "restore" : null);
    }
  });
}
test("store / empty, installed, installable and upgradable", () => {
  for (const status of [null, "installed", "not_installed", "update_available"]) {
    const actions = storeActionPlan({
      embedded: true, busy: false, selectedItem: status && { status }, t: key => key,
      primaryActionLabel: key => key, onCopyText: noop, onOpenSettings: noop, registryUrl: "https://example.com",
      handlePrimaryAction: noop, handleRetry: noop, requestUninstall: noop,
    });
    check(actions, status ? (status === "installed" ? "store.manage" : "store.primary") : null);
  }
});
test("danger-only search never auto-selects, even with disabled safe matches", () => {
  assert.equal(defaultActionIndex([{ disabled: true }, { section: "danger" }, { section: "destructive" }, { destructive: true }]), -1);
});
test("reject duplicate IDs, conflicting and reserved hotkeys, and multiple primary actions", () => {
  const first = { id: "a", section: "primary", hotkey: { key: "E", mod: true } };
  const next = { id: "b", section: "item" };
  for (const invalid of [{ id: "a" }, { hotkey: { key: "e", mod: true } }, { hotkey: { key: "p", mod: true } }, { section: "primary" }]) {
    assert.throws(() => check([first, { ...next, ...invalid }], "a"), assert.AssertionError);
  }
});

function baseDeps(platform, extra = {}) {
  return {
    platform,
    t: (key) => key,
    translateText: (key) => key,
    providerLabel: (key) => key,
    copyText: noop,
    revealPath: noop,
    openFile: noop,
    expandSnippet: noop,
    copySnippetByKeyword: noop,
    uninstallById: noop,
    controlApp: noop,
    editLink: noop,
    duplicateLink: noop,
    deleteLink: noop,
    killProcess: noop,
    openBookmark: noop,
    upgradePackage: noop,
    upgradeAllPackages: noop,
    diagnosePackages: noop,
    openPackagesView: noop,
    openSettings: noop,
    toggleFavorite: noop,
    reorderFavorites: noop,
    confirm: noop,
    ...extra,
  };
}

test("system monitor looks at metrics and never ends a process", () => {
  for (const platform of ["macos", "windows"]) {
    const killed = [];
    const opened = [];
    const deps = baseDeps(platform, {
      killProcess: () => killed.push("kill"),
      openProcesses: (pid) => opened.push(pid),
    });
    const actions = buildActionsForContext({ type: "monitor", process: processRow }, deps);
    check(actions, "monitor-process-detail");
    assert.ok(actions.every((action) => !action.destructive));
    assert.ok(!actions.some((action) => action.id.includes("kill") || action.id.includes("terminate")));
    // Enter, the panel's first item and the footer all run the primary.
    actions[0].onSelect();
    for (const action of actions) action.onSelect();
    assert.equal(killed.length, 0);
    assert.ok(opened.length > 0);
    assert.equal(opened[0], 11);
  }
  // Without the process manager there is no safe primary: it is disabled
  // rather than falling back to ending the process.
  const bare = buildActionsForContext({ type: "monitor", process: processRow }, baseDeps("macos"));
  assert.equal(bare.find((action) => action.id === "monitor-process-detail").disabled, true);
  assert.equal(defaultActionIndex(bare) === -1 || !bare[defaultActionIndex(bare)].destructive, true);
});

test("the process manager only asks before ending and re-checks the identity", async () => {
  const killed = [];
  const asked = [];
  const deps = baseDeps("macos", {
    killProcess: (_entry, force) => killed.push(force),
    confirm: (options) => asked.push(options),
  });
  const actions = buildActionsForContext({ type: "processes", process: processRow }, deps);
  check(actions, "process-terminate");
  const primary = actions.find((action) => action.id === "process-terminate");
  assert.deepEqual(primary.shortcut, ["↩"]);
  assert.ok(!primary.disabled);
  primary.onSelect();
  assert.equal(asked.length, 1);
  assert.equal(asked[0].destructive, true);
  // Nothing is ended before the confirmation is answered.
  assert.equal(killed.length, 0);
  asked[0].onConfirm();
  assert.deepEqual(killed, [false]);
  const force = actions.find((action) => action.id === "process-force-kill");
  assert.equal(force.section, "destructive");
  assert.equal(force.destructive, true);
  assert.equal(force.shortcut, undefined);
  force.onSelect();
  assert.equal(asked.length, 2);
  assert.equal(killed.length, 1);
  asked[1].onConfirm();
  assert.deepEqual(killed, [false, true]);
  // Cancelling a confirmation ends nothing.
  for (const action of actions) action.onSelect();
  assert.deepEqual(killed, [false, true]);

  const { sameProcessIdentity, findLiveProcessGroup } = await import("../lib/processSort.ts");
  const target = { pids: [11, 12], startTimes: [100, 200] };
  assert.equal(sameProcessIdentity(target, { pids: [11, 12], startTimes: [100, 200] }), true);
  // The same pid started later is another process.
  assert.equal(sameProcessIdentity(target, { pids: [11, 12], startTimes: [100, 999] }), false);
  assert.equal(sameProcessIdentity(target, { pids: [11], startTimes: [100] }), false);
  const groups = [{ id: "app:demo", pids: [11, 12], startTimes: [100, 201] }];
  assert.equal(findLiveProcessGroup(groups, target), null);
  groups[0].startTimes = [100, 200];
  assert.equal(findLiveProcessGroup(groups, target), groups[0]);
});

test("store / an installed extension is managed by default and removed only on purpose", () => {
  const installed = {
    status: "installed",
    extension: { id: "ext.a", name: "Ext A", archiveUrl: "https://example.com/a.zip" },
  };
  const asked = [];
  const actions = storeActionPlan({
    embedded: true,
    busy: false,
    selectedItem: installed,
    t: (key) => key,
    primaryActionLabel: (key) => key,
    onCopyText: noop,
    onOpenSettings: noop,
    registryUrl: "https://example.com",
    handlePrimaryAction: noop,
    handleRetry: noop,
    requestUninstall: (entry) => asked.push(entry.extension.id),
  });
  check(actions, "store.manage");
  assert.equal(actions[0].id, "store.manage");
  const uninstall = actions.find((action) => action.id === "store.uninstall");
  assert.equal(uninstall.section, "destructive");
  assert.equal(uninstall.destructive, true);
  assert.equal(uninstall.shortcut, undefined);
  assert.ok(
    actions
      .filter((action) => action.id !== "store.uninstall")
      .every((action) => ACTION_SECTION_ORDER[action.section] < ACTION_SECTION_ORDER.destructive),
  );
  uninstall.onSelect();
  assert.deepEqual(asked, ["ext.a"]);
  assert.equal(defaultActionIndex(actions), 0);

  const busy = storeActionPlan({
    embedded: true,
    busy: true,
    selectedItem: installed,
    t: (key) => key,
    primaryActionLabel: (key) => key,
    onCopyText: noop,
    onOpenSettings: noop,
    registryUrl: "https://example.com",
    handlePrimaryAction: noop,
    handleRetry: noop,
    requestUninstall: noop,
  });
  assert.equal(busy.find((action) => action.id === "store.uninstall").disabled, true);
  assert.equal(busy.find((action) => action.id === "store.manage").disabled, true);

  // The confirmation is answered later: the row has to still be installed.
  assert.equal(storeUninstallTarget([installed], "ext.a"), installed);
  assert.equal(storeUninstallTarget([{ ...installed, status: "not_installed" }], "ext.a"), null);
  assert.equal(storeUninstallTarget([installed], "ext.other"), null);
  assert.equal(storeUninstallTarget([], "ext.a"), null);
});

test("action search only matches what is on screen, and hotkeys follow it", () => {
  const actions = [
    { id: "copy-path", title: "Copy path", section: "copy", hotkey: { key: "c", mod: true, shift: true }, keywords: ["path"], onSelect: noop },
    { id: "open", title: "Open", section: "primary", hotkey: { key: "o", mod: true }, onSelect: noop },
    { id: "disabled", title: "Disabled copy", section: "copy", disabled: true, hotkey: { key: "d", mod: true }, onSelect: noop },
  ];
  const key = (value, extra = {}) => ({ key: value, metaKey: true, ...extra });
  assert.equal(hotkeyAction(actions, key("o"))?.id, "open");
  const filtered = filterActions(actions, "path");
  assert.deepEqual(filtered.map((action) => action.id), ["copy-path"]);
  // The hotkey of an action the search hid does nothing.
  assert.equal(hotkeyAction(filtered, key("o")), undefined);
  assert.equal(hotkeyAction(actions, key("d")), undefined);
  assert.equal(hotkeyAction(actions, key("o", { isComposing: true })), undefined);
  assert.equal(hotkeyAction(actions, key("o", { repeat: true })), undefined);
  assert.equal(hotkeyAction(actions, key("o", { shiftKey: true })), undefined);
  // No result at all: nothing is highlighted and no hotkey fires.
  const none = filterActions(actions, "zzz");
  assert.equal(none.length, 0);
  assert.equal(defaultActionIndex(none), -1);
  assert.equal(hotkeyAction(none, key("o")), undefined);
});

test("late details keep the highlighted action by id and drop it when it vanishes", () => {
  const result = { kind: "app", id: "app:demo", title: "Demo", subtitle: null };
  const deps = baseDeps("macos");
  const context = { type: "root", result, packageRows: [], favoriteIds: [result.id] };
  const before = buildActionsForContext({ ...context, details: null }, deps);
  const after = buildActionsForContext(
    { ...context, details: { path: "/Applications/Demo.app", isRunning: true, bundleId: "com.demo", uninstallId: "demo" } },
    deps,
  );
  assert.ok(after.length > before.length);
  assert.ok(after.some((action) => action.id === "app-quit"));
  assert.ok(!before.some((action) => action.id === "app-quit"));
  const chosen = "app-copy-name";
  const index = after.findIndex((action) => action.id === chosen);
  assert.ok(index >= 0);
  assert.equal(resolveHighlight(after, chosen), index);
  assert.equal(resolveHighlight(after.filter((action) => action.id !== chosen), chosen), -1);
  assert.equal(after[defaultActionIndex(after)].id, before[defaultActionIndex(before)].id);
});

test("a video offers open, quick look, reveal, copy path and copy name in that order", () => {
  const calls = [];
  const deps = baseDeps("macos", {
    openFile: (file, index) => calls.push(["open", file.path, index]),
    previewFile: (file) => calls.push(["preview", file.path]),
    revealPath: (path) => calls.push(["reveal", path]),
    copyText: (text) => calls.push(["copy", text]),
  });
  const video = { name: "demo.mp4", path: "/media/demo.mp4", isDir: false };
  const actions = buildActionsForContext({ type: "files", file: video, index: 2, query: "demo" }, deps);
  check(actions, "file-open");
  assert.deepEqual(actions.slice(0, 5).map((action) => action.id), [
    "file-open",
    "file-quick-look",
    "file-reveal",
    "file-copy-path",
    "file-copy-name",
  ]);
  for (const action of actions.slice(0, 5)) action.onSelect();
  assert.deepEqual(calls, [
    ["open", "/media/demo.mp4", 2],
    ["preview", "/media/demo.mp4"],
    ["reveal", "/media/demo.mp4"],
    ["copy", "/media/demo.mp4"],
    ["copy", "demo.mp4"],
  ]);
  const quick = actions.find((action) => action.id === "file-quick-look");
  assert.deepEqual(quick.hotkey, { key: "y", mod: true });
});

test("directories and files without a previewer hide quick look and its key", () => {
  const deps = baseDeps("macos", { previewFile: noop });
  for (const file of [
    { name: "folder", path: "/tmp/folder", isDir: true },
    { name: "archive.zip", path: "/tmp/archive.zip", isDir: false },
  ]) {
    const actions = buildActionsForContext({ type: "files", file, index: 0 }, deps);
    check(actions, "file-open");
    assert.equal(canPreviewFile(file), false);
    assert.equal(actions.some((action) => action.id === "file-quick-look"), false);
    assert.equal(actions.some((action) => action.hotkey?.key === "y"), false);
    // The rest of the file actions stay: a folder still opens, reveals and copies.
    assert.ok(actions.some((action) => action.id === "file-reveal"));
    assert.ok(actions.some((action) => action.id === "file-copy-path"));
    assert.ok(actions.some((action) => action.id === "file-copy-name"));
  }
  assert.equal(canPreviewFile({ name: "note.md", path: "/tmp/note.md", isDir: false }), true);
  assert.equal(canPreviewFile({ name: "pic.png", path: "/tmp/pic.png", isDir: false }), true);
});

test("the file page jumps to a content search only with a keyword and carries it over", () => {
  const opened = [];
  const queries = [];
  const settings = [];
  const deps = baseDeps("macos", {
    desktopSearch: { open: (mode) => opened.push(mode), run: noop, save: noop, accessibility: noop },
    setQuery: (value) => queries.push(value),
    openSettings: (section) => settings.push(section),
  });
  const file = { name: "demo.txt", path: "/tmp/demo.txt", isDir: false };
  const withQuery = buildActionsForContext(
    { type: "files", file, index: 0, query: "  A & B  " },
    deps,
  );
  const search = withQuery.find((action) => action.id === "files-search-contents");
  assert.equal(search.title, "files.action.searchContents");
  assert.equal(ACTION_SECTION_ORDER[search.section], ACTION_SECTION_ORDER.page);
  search.onSelect();
  assert.deepEqual(opened, ["file-contents"]);
  assert.deepEqual(queries, ["A & B"]);
  const settingsAction = withQuery.find((action) => action.id === "files-open-settings");
  settingsAction.onSelect();
  assert.deepEqual(settings, ["files"]);

  const withoutQuery = buildActionsForContext({ type: "files", file, index: 0, query: "   " }, deps);
  assert.equal(withoutQuery.some((action) => action.id === "files-search-contents"), false);
  check(withoutQuery, "file-open");
});

test("applications only promise to switch when they are confirmed running", () => {
  const result = { kind: "app", id: "app:demo", title: "Demo", subtitle: null, favorite: true };
  const build = (platform, details) =>
    buildActionsForContext(
      { type: "root", result, details, packageRows: [], favoriteIds: ["fav:first", result.id, "fav:last"] },
      baseDeps(platform),
    );

  const unknown = build("macos", null);
  check(unknown, "open");
  assert.equal(unknown[0].title, "footer.open");
  assert.equal(unknown.some((action) => action.id === "app-quit"), false);
  assert.equal(unknown.some((action) => action.id === "app-restart"), false);

  const stopped = build("macos", {
    path: "/Applications/Demo.app",
    bundleId: "com.demo",
    isRunning: false,
    uninstallId: null,
  });
  assert.equal(stopped[0].title, "footer.open");
  assert.equal(stopped.some((action) => action.id === "app-quit"), false);
  assert.ok(stopped.some((action) => action.id === "app-reveal"));
  assert.ok(stopped.some((action) => action.id === "app-copy-bundle-id"));
  assert.equal(stopped.some((action) => action.id === "app-uninstall"), false);

  assert.equal(build("macos", { id: "app:old", path: "/old", uninstallId: "old" })
    .some(action => action.id === "app-uninstall"), false);
  const running = build("macos", {
    id: result.id,
    path: "/Applications/Demo.app",
    bundleId: "com.demo",
    isRunning: true,
    uninstallId: "com.demo",
  });
  check(running, "open");
  assert.equal(running[0].title, "action.switchToApp");
  const ids = running.map((action) => action.id);
  // The dedicated actions of the object come first; favourite reordering
  // stays behind the lifecycle actions of the same group.
  assert.deepEqual(ids.slice(0, 3), ["open", "app-reveal", "app-copy-path"]);
  assert.ok(ids.indexOf("app-restart") < ids.indexOf("favorite-toggle"));
  assert.ok(ids.indexOf("favorite-toggle") < ids.indexOf("favorite-move-up"));
  assert.ok(running.some((action) => action.id === "app-hide"));
  assert.ok(running.some((action) => action.id === "app-quit" && action.destructive));
  assert.ok(running.some((action) => action.id === "app-force-quit" && action.destructive));
  assert.ok(running.some((action) => action.id === "app-uninstall" && action.destructive));

  const windows = build("windows", {
    path: "C:\\Apps\\Demo.exe",
    bundleId: null,
    isRunning: true,
    uninstallId: null,
  });
  assert.equal(windows.some((action) => action.id === "app-hide"), false);
  assert.equal(windows.some((action) => action.id === "app-reveal"), true);
  assert.equal(windows.some((action) => action.id === "app-copy-bundle-id"), false);

  const bare = build("macos", { path: null, bundleId: null, isRunning: false, uninstallId: null });
  assert.equal(bare.some((action) => action.id === "app-reveal"), false);
  assert.equal(bare.some((action) => action.id === "app-copy-path"), false);
});

test("quick links keep template, actual URL and temporary address apart", async () => {
  const { applyQuickLinkPlaceholder } = await import("../lib/quicklink.ts");
  const template = "https://example.com/search?q={Query}";
  const expected = "https://example.com/search?q=A%20%26%20B";
  assert.equal(applyQuickLinkPlaceholder(template, "A & B"), expected);

  const templateResult = { kind: "link", id: "link:search", title: "Search", subtitle: template };
  const root = (result, quickLink) => ({
    type: "root",
    result,
    details: null,
    packageRows: [],
    favoriteIds: [],
    quickLink,
  });
  const fixedResult = {
    kind: "link",
    id: "link:docs",
    title: "Docs",
    subtitle: "https://example.com/docs",
  };

  // Fixed link: edit and copy URL first, delete last.
  const fixed = buildActionsForContext(root(fixedResult, undefined), baseDeps("macos"));
  check(fixed, "open");
  assert.equal(fixed[0].title, "footer.open");
  assert.ok(fixed.findIndex((action) => action.id === "link-edit") < fixed.findIndex((action) => action.id === "link-copy-url"));
  assert.ok(fixed.findIndex((action) => action.id === "link-copy-url") < fixed.findIndex((action) => action.id === "link-copy-name"));
  assert.equal(fixed.at(-1).id === "link-delete" || fixed.findIndex((action) => action.id === "link-delete") > fixed.findIndex((action) => action.id === "link-copy-name"), true);
  assert.equal(fixed.find((action) => action.id === "link-delete").section, "destructive");

  // Template before filling: fill the argument, edit the template, copy it.
  const before = buildActionsForContext(root(templateResult, { active: false, value: "" }), baseDeps("macos"));
  check(before, "open");
  assert.equal(before[0].title, "home.filter.fillArgument");
  assert.equal(before.find((action) => action.id === "link-edit").title, "action.editLinkTemplate");
  assert.equal(before.some((action) => action.id === "link-copy-url"), false);
  const templateCopy = before.find((action) => action.id === "link-copy-template");
  const copied = [];
  const copyDeps = baseDeps("macos", { copyText: (text) => copied.push(text) });
  buildActionsForContext(root(templateResult, undefined), copyDeps)
    .find((action) => action.id === "link-copy-template")
    .onSelect();
  assert.deepEqual(copied, [template]);
  assert.equal(templateCopy.title, "action.copyLinkTemplate");

  // Input open, still blank: nothing opens or copies yet, no delete.
  const blank = buildActionsForContext(root(templateResult, { active: true, value: "   " }), baseDeps("macos"));
  assert.equal(blank[0].disabled, true);
  const blankCopy = blank.find((action) => action.id === "link-copy-url");
  assert.equal(blankCopy.disabled, true);
  assert.equal(blank.some((action) => action.id === "link-delete"), false);

  // Input open with a value: opening and copying use the very same URL.
  for (const value of ["A & B", "  A & B  "]) {
    const openCalls = [];
    const copiedUrls = [];
    const deps = baseDeps("macos", {
      openQuickLink: () => openCalls.push("open"),
      copyText: (text) => copiedUrls.push(text),
    });
    const filled = buildActionsForContext(root(templateResult, { active: true, value }), deps);
    assert.equal(filled[0].disabled, false);
    filled[0].onSelect();
    const copy = filled.find((action) => action.id === "link-copy-url");
    assert.ok(!copy.disabled);
    copy.onSelect();
    assert.deepEqual(openCalls, ["open"]);
    assert.deepEqual(copiedUrls, [expected]);
    // The template copy keeps the placeholder untouched.
    filled.find((action) => action.id === "link-copy-template").onSelect();
    assert.deepEqual(copiedUrls, [expected, template]);
  }
});

test("a temporary URL only offers open, copy and save", () => {
  const calls = [];
  const result = {
    kind: "builtin",
    id: "fallback:open-url",
    title: "fallback.openUrl.title",
    subtitle: "https://example.com/path?x=1",
  };
  const deps = baseDeps("macos", {
    runResult: (r) => calls.push(["run", r.id]),
    copyText: (text) => calls.push(["copy", text]),
    saveQuicklink: (url) => calls.push(["save", url]),
  });
  const actions = buildActionsForContext(
    { type: "root", result, details: null, packageRows: [], favoriteIds: [] },
    deps,
  );
  check(actions, "direct-url-open");
  const ids = actions.map((action) => action.id);
  assert.deepEqual(ids.slice(0, 3), ["direct-url-open", "direct-url-copy", "direct-url-save"]);
  for (const action of actions.slice(0, 3)) action.onSelect();
  assert.deepEqual(calls, [
    ["run", "fallback:open-url"],
    ["copy", "https://example.com/path?x=1"],
    ["save", "https://example.com/path?x=1"],
  ]);
  // Nothing here edits or deletes a saved link.
  assert.equal(actions.some((action) => action.id.includes("delete") || action.id.includes("edit")), false);
});

test("same names with different paths and ids always act on the selected object", () => {
  const calls = [];
  const deps = baseDeps("macos", {
    openFile: (file, index) => calls.push(["openFile", file.path, index]),
    previewFile: (file) => calls.push(["preview", file.path]),
    revealPath: (path) => calls.push(["reveal", path]),
    copyText: (text) => calls.push(["copy", text]),
    openBookmark: (url) => calls.push(["bookmark", url]),
    runResult: (result) => calls.push(["run", result.id]),
  });

  // Two files with the same name in different folders.
  const first = { name: "report.pdf", path: "/work/q1/report.pdf", isDir: false };
  const second = { name: "report.pdf", path: "/work/q2/report.pdf", isDir: false };
  const firstActions = buildActionsForContext({ type: "files", file: first, index: 3 }, deps);
  const secondActions = buildActionsForContext({ type: "files", file: second, index: 7 }, deps);
  firstActions.find((action) => action.id === "file-open").onSelect();
  secondActions.find((action) => action.id === "file-open").onSelect();
  secondActions.find((action) => action.id === "file-copy-path").onSelect();
  firstActions.find((action) => action.id === "file-copy-name").onSelect();
  assert.deepEqual(calls, [
    ["openFile", "/work/q1/report.pdf", 3],
    ["openFile", "/work/q2/report.pdf", 7],
    ["copy", "/work/q2/report.pdf"],
    ["copy", "report.pdf"],
  ]);

  calls.length = 0;
  // Two same-named links with different ids.
  const linkA = { kind: "link", id: "link:a", title: "Search", subtitle: "https://a.example.com/" };
  const linkB = { kind: "link", id: "link:b", title: "Search", subtitle: "https://b.example.com/" };
  const linkDeps = baseDeps("macos", {
    editLink: (id, title, target) => calls.push(["edit", id, target]),
    deleteLink: (id) => calls.push(["delete", id]),
    copyText: (text) => calls.push(["copy", text]),
  });
  const actionsA = buildActionsForContext({ type: "root", result: linkA, details: null, packageRows: [], favoriteIds: [] }, linkDeps);
  const actionsB = buildActionsForContext({ type: "root", result: linkB, details: null, packageRows: [], favoriteIds: [] }, linkDeps);
  actionsA.find((action) => action.id === "link-edit").onSelect();
  actionsB.find((action) => action.id === "link-copy-url").onSelect();
  assert.deepEqual(calls, [
    ["edit", "a", "https://a.example.com/"],
    ["copy", "https://b.example.com/"],
  ]);

  calls.length = 0;
  // Two same-named apps with different ids.
  const appA = { kind: "app", id: "app:/A/Demo.app", title: "Demo", subtitle: null };
  const appB = { kind: "app", id: "app:/B/Demo.app", title: "Demo", subtitle: null };
  const appDeps = baseDeps("macos", {
    controlApp: (id, _name, action) => calls.push(["control", id, action]),
    revealPath: (path) => calls.push(["reveal", path]),
  });
  const detailsA = { path: "/A/Demo.app", bundleId: "com.a", isRunning: true, uninstallId: null };
  const detailsB = { path: "/B/Demo.app", bundleId: "com.b", isRunning: true, uninstallId: null };
  const appActionsA = buildActionsForContext({ type: "root", result: appA, details: detailsA, packageRows: [], favoriteIds: [] }, appDeps);
  const appActionsB = buildActionsForContext({ type: "root", result: appB, details: detailsB, packageRows: [], favoriteIds: [] }, appDeps);
  appActionsA.find((action) => action.id === "app-reveal").onSelect();
  appActionsB.find((action) => action.id === "app-quit").onSelect();
  assert.deepEqual(calls, [
    ["reveal", "/A/Demo.app"],
    ["control", "app:/B/Demo.app", "quit"],
  ]);
});

test("clipboard actions follow the content type and real colour conversions", async () => {
  const { formatColorHex, formatColorRgb } = loadTsx("./lib/clipboardLogic.ts", mocks);
  assert.equal(formatColorHex("#ff8800"), "#ff8800");
  assert.equal(formatColorHex("#f80"), "#ff8800");
  assert.equal(formatColorHex("rgb(255, 136, 0)"), "#ff8800");
  assert.equal(formatColorHex("hsl(30, 100%, 50%)"), "#ff8000");
  assert.equal(formatColorHex("rgba(0, 0, 0, 0.5)"), "#00000080");
  assert.equal(formatColorRgb("#ff8800"), "rgb(255, 136, 0)");
  assert.equal(formatColorRgb("rgba(255, 136, 0, 0.5)"), "rgba(255, 136, 0, 0.5)");
  assert.equal(formatColorHex("not a colour"), null);

  const row = (text, contentType, pinned = false) => ({
    clip: { id: "c1", text, pinned },
    preview: text,
    pinned,
    contentType,
    badge: null,
  });
  const plan = (active, running = false) =>
    clipboardActionPlan({ platform: "macos", active, unpinned: 1, total: 2, running, hasClearAll: true });

  const link = plan(row("https://example.com/path", "link"));
  check(link, "restore");
  assert.ok(link.some((action) => action.id === "open-link"));
  assert.ok(link.some((action) => action.id === "copy-text"));

  const unsafeLink = plan(row("javascript:alert(1)", "text"));
  assert.equal(unsafeLink.some((action) => action.id === "open-link"), false);
  assert.ok(unsafeLink.some((action) => action.id === "copy-text"));

  const color = plan(row("#ff8800", "color"));
  check(color, "restore");
  assert.ok(color.some((action) => action.id === "copy-hex"));
  assert.ok(color.some((action) => action.id === "copy-rgb"));
  assert.equal(color.some((action) => action.id === "copy-text"), false);

  const image = plan(row("", "image"));
  check(image, "restore");
  assert.equal(image.some((action) => action.id === "copy-text"), false);
  assert.equal(image.some((action) => action.id === "copy-hex"), false);
  assert.ok(image.some((action) => action.id === "toggle-pin"));
  assert.ok(image.some((action) => action.id === "remove"));
  assert.ok(image.some((action) => action.id === "remove" && action.destructive));

  // While the list is busy the content actions are disabled.
  const busy = plan(row("hello", "text"), true);
  assert.ok(busy.every((action) => action.disabled));
});

test("bookmarks can be copied by title and saved as a quick link without touching the source", () => {
  const calls = [];
  const deps = baseDeps("macos", {
    openBookmark: (url) => calls.push(["open", url]),
    copyText: (text) => calls.push(["copy", text]),
    saveQuicklink: (url) => calls.push(["save", url]),
  });
  const context = {
    type: "bookmarks",
    bookmark: {
      bookmark: { id: "b1", title: "Example Docs", url: "https://example.com/docs", browser: "Safari" },
    },
  };
  const actions = buildActionsForContext(context, deps);
  check(actions, "bookmark-open");
  assert.deepEqual(actions.map((action) => action.id).slice(0, 4), [
    "bookmark-open",
    "bookmark-copy-url",
    "bookmark-copy-title",
    "bookmark-save-quicklink",
  ]);
  for (const action of actions.slice(0, 4)) action.onSelect();
  assert.deepEqual(calls, [
    ["open", "https://example.com/docs"],
    ["copy", "https://example.com/docs"],
    ["copy", "Example Docs"],
    ["save", "https://example.com/docs"],
  ]);
  const withoutSave = buildActionsForContext(context, baseDeps("macos"));
  assert.equal(withoutSave.some((action) => action.id === "bookmark-save-quicklink"), false);
});

test("browser tabs are addressed by session and tab id and close only after confirming", () => {
  const calls = [];
  const tab = { hostId: "session-a", id: 7, title: "Docs — Example", url: "https://example.com/docs", browser: "Safari" };
  const deps = baseDeps("macos", {
    activateBrowserTab: (t) => calls.push(["activate", t.hostId, t.id]),
    closeBrowserTab: (t) => calls.push(["close", t.hostId, t.id]),
    copyText: (text) => calls.push(["copy", text]),
    confirm: (options) => calls.push(["confirm", options]),
  });
  const actions = buildActionsForContext({ type: "browser", tab }, deps);
  check(actions, "browser-tab-activate");
  assert.deepEqual(actions.map((action) => action.id), [
    "browser-tab-activate",
    "browser-tab-copy-url",
    "browser-tab-copy-title",
    "settings",
    "browser-tab-close",
  ]);
  actions.find((action) => action.id === "browser-tab-activate").onSelect();
  actions.find((action) => action.id === "browser-tab-copy-title").onSelect();
  const close = actions.find((action) => action.id === "browser-tab-close");
  assert.equal(close.destructive, true);
  close.onSelect();
  const confirm = calls.find((entry) => entry[0] === "confirm")?.[1];
  assert.ok(confirm);
  assert.equal(confirm.destructive, true);
  // Cancelling closes nothing; confirming closes exactly the chosen tab once.
  assert.equal(calls.some((entry) => entry[0] === "close"), false);
  confirm.onConfirm();
  assert.deepEqual(calls.filter((entry) => entry[0] === "close"), [["close", "session-a", 7]]);
  assert.deepEqual(calls.filter((entry) => entry[0] === "activate"), [["activate", "session-a", 7]]);
});

test("home and snippet page share copy and edit, and the page adds expand and new", () => {
  const calls = [];
  const deps = baseDeps("macos", {
    copySnippetByKeyword: (keyword) => calls.push(["copyByKeyword", keyword]),
    copyText: (text) => calls.push(["copy", text]),
    openSettings: (section) => calls.push(["settings", section]),
    expandSnippet: (index) => calls.push(["expand", index]),
  });
  const rootActions = buildActionsForContext(
    {
      type: "root",
      result: { kind: "snippet", id: "snippet:s1", title: "Docs", subtitle: "::docs" },
      details: null,
      packageRows: [],
      favoriteIds: [],
    },
    deps,
  );
  const pageActions = buildActionsForContext(
    { type: "snippets", snippet: { keyword: "::docs", body: "hello" }, index: 2 },
    deps,
  );
  for (const id of ["snippet-copy", "snippet-manage"]) {
    assert.ok(rootActions.some((action) => action.id === id));
    assert.ok(pageActions.some((action) => action.id === id));
  }
  check(pageActions, "snippet-expand");
  rootActions.find((action) => action.id === "snippet-copy").onSelect();
  pageActions.find((action) => action.id === "snippet-copy").onSelect();
  pageActions.find((action) => action.id === "snippet-expand").onSelect();
  pageActions.find((action) => action.id === "snippet-create").onSelect();
  assert.deepEqual(calls, [
    ["copyByKeyword", "::docs"],
    ["copy", "hello"],
    ["expand", 2],
    ["settings", "commands"],
  ]);
});

test("the calculator copies its result once and keeps expression and equation distinct", () => {
  const calls = [];
  const deps = baseDeps("macos", { copyText: (text) => calls.push(text) });
  const actions = buildActionsForContext(
    {
      type: "root",
      result: { kind: "calculator", id: "calculator:1+1", title: "= 2", subtitle: "1+1" },
      details: null,
      packageRows: [],
      favoriteIds: [],
    },
    deps,
  );
  check(actions, "open");
  assert.equal(actions.filter((action) => action.title === "action.copyResult").length, 0);
  assert.equal(actions.some((action) => action.id === "calc-copy-result"), false);
  actions.find((action) => action.id === "calc-copy-expression").onSelect();
  actions.find((action) => action.id === "calc-copy-equation").onSelect();
  assert.deepEqual(calls, ["1+1", "1+1 = 2"]);
});

test("layout presets only simulate; a real change is its own explicit action", () => {
  const calls = [];
  const deps = baseDeps("macos", {
    previewLayout: (id) => calls.push(["preview", id]),
    applyLayoutReal: (id) => calls.push(["apply", id]),
  });
  const actions = buildActionsForContext(
    { type: "window-layout", preset: { id: "left" }, enabled: true },
    deps,
  );
  check(actions, "layout-preview");
  actions[0].onSelect();
  assert.deepEqual(calls, [["preview", "left"]]);
  actions.find((action) => action.id === "layout-apply-real").onSelect();
  assert.deepEqual(calls, [["preview", "left"], ["apply", "left"]]);

  const disabled = buildActionsForContext(
    { type: "window-layout", preset: { id: "left" }, enabled: false },
    deps,
  );
  assert.equal(disabled[0].disabled, true);
  disabled[0].onSelect();
  disabled.find((action) => action.id === "layout-apply-real").onSelect();
  assert.equal(calls.length, 2);
});
