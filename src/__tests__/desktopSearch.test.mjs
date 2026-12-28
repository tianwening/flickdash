import assert from "node:assert/strict";
import test from "node:test";

import { loadTsx } from "./tsxHarness.mjs";

const contract = await import("../interaction/contract.ts");
const emojiLogic = await import("../lib/emojiLogic.ts");
const desktopSearch = await import("../launcher/desktopSearch.ts");
const { SUBVIEWS } = await import("../launcher/subviews.ts");
const { buildActionsForContext } = loadTsx("./actions/registry.ts", {
  "../interaction/contract": contract,
  "../lib/emojiLogic": emojiLogic,
});

function makeDeps(overrides = {}) {
  const calls = [];
  const record = (name) => (...args) => calls.push([name, ...args]);
  const deps = {
    platform: "macos",
    t: (key, params) => (params ? `${key}:${JSON.stringify(params)}` : key),
    translateText: (value) => value,
    providerLabel: (provider) => provider.toUpperCase(),
    runResult: record("runResult"),
    openFile: record("openFile"),
    revealPath: record("revealPath"),
    copyText: record("copyText"),
    expandSnippet: record("expandSnippet"),
    copySnippetByKeyword: record("copySnippetByKeyword"),
    uninstallById: record("uninstallById"),
    controlApp: record("controlApp"),
    editLink: record("editLink"),
    duplicateLink: record("duplicateLink"),
    deleteLink: record("deleteLink"),
    killProcess: record("killProcess"),
    openBookmark: record("openBookmark"),
    upgradePackage: record("upgradePackage"),
    upgradeAllPackages: record("upgradeAllPackages"),
    diagnosePackages: record("diagnosePackages"),
    openPackagesView: record("openPackagesView"),
    openSettings: record("openSettings"),
    confirm: record("confirm"),
    desktopSearch: {
      open: record("open"),
      run: record("run"),
      save: record("save"),
      accessibility: record("accessibility"),
    },
    ...overrides,
  };
  return { deps, calls };
}

const windowEntry = {
  kind: "window",
  id: "win-1",
  title: "Design doc",
  appName: "Preview",
  minimized: false,
  screenId: null,
  screenIndex: null,
  screenPrimary: false,
};
const workspaceEntry = {
  kind: "workspace",
  id: "ws-1",
  title: "Work",
  windowCount: 3,
};
const fileEntry = {
  kind: "file",
  id: "/docs/report.pdf",
  path: "/docs/report.pdf",
  title: "report.pdf",
};

test("every desktop search page is a subview with its own title and placeholder", () => {
  for (const mode of ["search-windows", "workspaces", "file-contents", "screenshots"]) {
    assert.equal(desktopSearch.isDesktopSearchMode(mode), true);
    assert.ok(SUBVIEWS.includes(mode), `${mode} must be a subview`);
    assert.ok(desktopSearch.DESKTOP_SEARCH_VIEWS[mode].title);
    assert.ok(desktopSearch.DESKTOP_SEARCH_VIEWS[mode].placeholder);
  }
  assert.equal(desktopSearch.isDesktopSearchMode("clipboard"), false);
  assert.equal(desktopSearch.isDesktopSearchMode("root"), false);
});

test("backend rows keep their identity and the selection follows the cursor", () => {
  const windows = desktopSearch.windowEntries([
    { id: "win-1", title: "Design doc", appName: "Preview", minimized: true },
  ]);
  assert.deepEqual(windows, [{ ...windowEntry, minimized: true }]);

  const workspaces = desktopSearch.workspaceEntries(
    [{ id: "ws-1", name: "Work", windowCount: 3 }, { id: "ws-2", name: "Home", windowCount: 1 }],
    "wo",
  );
  assert.deepEqual(workspaces, [workspaceEntry]);

  const files = desktopSearch.fileEntries([{ path: "/docs/report.pdf", name: "report.pdf" }]);
  assert.deepEqual(files, [fileEntry]);

  const shots = desktopSearch.screenshotEntries([
    { path: "/shots/a.png", name: "a.png", matchText: "invoice 42" },
  ]);
  assert.equal(shots[0].matchText, "invoice 42");
  assert.equal(shots[0].id, "/shots/a.png");

  assert.equal(desktopSearch.selectedDesktopIndex(windows, "win-1"), 0);
  assert.equal(desktopSearch.selectedDesktopIndex(windows, null), 0);
  assert.equal(desktopSearch.selectedDesktopIndex([], null), -1);
  assert.equal(desktopSearch.selectedDesktopIndex(windows, "gone"), -1);
});

test("a window row switches to that window and the panel also offers the workspace pages", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    { type: "desktop-search", mode: "search-windows", entry: windowEntry },
    deps,
  );
  const primary = actions.find((action) => action.section === "primary");
  assert.equal(primary.id, "desktop-switch-window");
  primary.onSelect();
  assert.deepEqual(calls, [["run", "win-1"]]);
  assert.ok(actions.some((action) => action.id === "desktop-save-workspace"));
  assert.ok(actions.some((action) => action.id === "desktop-open-workspaces"));
});

test("the window row can be minimized without leaving the page", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    { type: "desktop-search", mode: "search-windows", entry: windowEntry },
    deps,
  );
  const minimize = actions.find((action) => action.id === "desktop-minimize-window");
  assert.ok(minimize);
  assert.equal(minimize.destructive, undefined);
  minimize.onSelect();
  assert.deepEqual(calls, [["run", "win-1", "minimize"]]);
});

test("a window row offers only the other real displays for moving", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    {
      type: "desktop-search",
      mode: "search-windows",
      entry: { ...windowEntry, screenId: 1 },
      screens: [
        { id: 1, index: 1, name: "Built-in", isPrimary: true },
        { id: 2, index: 2, name: "Studio Display", isPrimary: false },
      ],
    },
    deps,
  );
  assert.ok(!actions.some((action) => action.id === "desktop-move-window-1"));
  const move = actions.find((action) => action.id === "desktop-move-window-2");
  assert.ok(move);
  assert.equal(move.title, 'desktop.windows.moveTo:{"screen":"Studio Display"}');
  move.onSelect();
  assert.deepEqual(calls, [["run", "win-1", "move", 2]]);
});

test("the window scopes come from the rows and narrow them again", () => {
  const rows = desktopSearch.windowEntries([
    {
      id: "win-1",
      title: "Design doc",
      appName: "Preview",
      minimized: false,
      screenId: 1,
      screenIndex: 1,
      screenPrimary: true,
    },
    {
      id: "win-2",
      title: "Invoice 42",
      appName: "Preview",
      minimized: false,
      screenId: 2,
      screenIndex: 2,
      screenPrimary: false,
    },
    {
      id: "win-3",
      title: "Terminal",
      appName: "Terminal",
      minimized: false,
      screenId: 2,
      screenIndex: 2,
      screenPrimary: false,
    },
  ]);
  const scopes = desktopSearch.windowScopeOptions(rows);
  assert.deepEqual(
    scopes.map((scope) => scope.value),
    ["all", "app:Preview", "app:Terminal", "screen:1", "screen:2"],
  );
  assert.equal(scopes.find((scope) => scope.kind === "screen" && scope.screenIndex === 1).screenPrimary, true);

  const byApp = rows.filter((row) => desktopSearch.windowRowMatchesScope(row, "app:Preview"));
  assert.deepEqual(byApp.map((row) => row.id), ["win-1", "win-2"]);
  const byScreen = rows.filter((row) => desktopSearch.windowRowMatchesScope(row, "screen:2"));
  assert.deepEqual(byScreen.map((row) => row.id), ["win-2", "win-3"]);
  assert.equal(rows.every((row) => desktopSearch.windowRowMatchesScope(row, "all")), true);
  assert.equal(
    rows.filter((row) => desktopSearch.windowRowMatchesScope(row, "app:Terminal")).length,
    1,
  );
});

test("a workspace only simulates on the primary action and restores through its own action", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    { type: "desktop-search", mode: "workspaces", entry: workspaceEntry },
    deps,
  );
  const primary = actions.find((action) => action.section === "primary");
  assert.equal(primary.id, "desktop-preview-workspace");
  primary.onSelect();
  assert.deepEqual(calls, [["run", "ws-1"]]);

  const restore = actions.find((action) => action.id === "desktop-restore-workspace");
  restore.onSelect();
  assert.deepEqual(calls[1], ["run", "ws-1", "restore"]);

  const remove = actions.find((action) => action.id === "desktop-delete-workspace");
  assert.equal(remove.destructive, true);
  remove.onSelect();
  assert.equal(calls[2][0], "confirm");
});

test("file rows keep the four file entrances and never touch the filesystem directly", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    { type: "desktop-search", mode: "file-contents", entry: fileEntry },
    deps,
  );
  const primary = actions.find((action) => action.section === "primary");
  assert.equal(primary.id, "file-open");
  primary.onSelect();
  assert.deepEqual(calls, [["run", "/docs/report.pdf"]]);
  assert.ok(actions.some((action) => action.id === "file-copy-path"));
  assert.ok(actions.some((action) => action.id === "desktop-authorized-folders"));
});
