import assert from "node:assert/strict";
import test from "node:test";

import { loadTsx } from "./tsxHarness.mjs";

const contract = await import("../interaction/contract.ts");
const emojiLogic = await import("../lib/emojiLogic.ts");
const {
  ROOT_PROVIDER_REGISTRY,
  buildActionsForContext,
  findMatchingPackage,
  formatPackageUpgradeCommand,
} = loadTsx("./actions/registry.ts", {
  "../interaction/contract": contract,
  "../lib/emojiLogic": emojiLogic,
});
const { matchesActionHotkey } = loadTsx("./components/ActionPanel.tsx", {
  "../i18n/i18n": await import("../i18n/i18n.ts"),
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
    ...overrides,
  };
  return { deps, calls };
}

const samplePackages = [
  {
    provider: "brew",
    id: "downie",
    name: "Downie",
    installedVersion: "4.8.1",
    availableVersion: "4.9.0",
    kind: "cask",
    state: "upgradable",
    duplicate: false,
  },
  {
    provider: "brew",
    id: "ripgrep",
    name: "ripgrep",
    installedVersion: "14.1.0",
    availableVersion: "14.1.1",
    kind: "formula",
    state: "upgradable",
    duplicate: false,
  },
];

test("findMatchingPackage matches app title, bundle id tail, and cask substring", () => {
  assert.equal(findMatchingPackage("Downie 4", "com.charliemonroe.Downie-4", samplePackages)?.id, "downie");
  assert.equal(findMatchingPackage("Other", "org.example.ripgrep", samplePackages)?.id, "ripgrep");
  assert.equal(findMatchingPackage("Safari", "com.apple.Safari", samplePackages), null);
});

test("formatPackageUpgradeCommand formats brew, winget, scoop, and choco commands", () => {
  assert.equal(formatPackageUpgradeCommand(samplePackages[0]), "brew upgrade --cask downie");
  assert.equal(formatPackageUpgradeCommand(samplePackages[1]), "brew upgrade ripgrep");
  assert.equal(
    formatPackageUpgradeCommand({ ...samplePackages[1], state: "broken" }),
    "brew reinstall ripgrep",
  );
  assert.equal(
    formatPackageUpgradeCommand({ ...samplePackages[1], provider: "winget", id: "BurntSushi.ripgrep" }),
    "winget upgrade --id BurntSushi.ripgrep --accept-package-agreements --accept-source-agreements",
  );
  assert.equal(
    formatPackageUpgradeCommand({ ...samplePackages[1], provider: "scoop" }),
    "scoop update ripgrep",
  );
  assert.equal(
    formatPackageUpgradeCommand({ ...samplePackages[1], provider: "choco" }),
    "choco upgrade -y ripgrep",
  );
});

test("root app context includes reveal, copy, package upgrade overlay, uninstall, and settings in order", () => {
  const { deps } = makeDeps();
  const actions = buildActionsForContext(
    {
      type: "root",
      result: { id: "app:com.charliemonroe.Downie-4", kind: "app", title: "Downie 4", subtitle: null, positions: [] },
      details: {
        id: "app:com.charliemonroe.Downie-4",
        kind: "app",
        title: "Downie 4",
        path: "/Applications/Downie 4.app",
        bundleId: "com.charliemonroe.Downie-4",
        target: null,
        action: null,
        extension: null,
        command: null,
        uninstallId: "com.charliemonroe.Downie-4",
        isRunning: true,
      },
      packageRows: samplePackages,
    },
    deps,
  );
  const ids = actions.map((item) => item.id);
  assert.deepEqual(ids, [
    "open",
    "app-reveal",
    "app-copy-path",
    "app-copy-name",
    "app-copy-bundle-id",
    "app-configure-alias",
    "app-hide",
    "app-restart",
    "app-package-upgrade",
    "app-open-in-packages",
    "settings",
    "app-uninstall",
    "app-quit",
    "app-force-quit",
  ]);
});

test("ROOT_PROVIDER_REGISTRY isolates providers per kind at registration time", () => {
  assert.ok(ROOT_PROVIDER_REGISTRY.app.length >= 2);
  assert.equal(ROOT_PROVIDER_REGISTRY.link.length, 2);
  assert.equal(ROOT_PROVIDER_REGISTRY.snippet.length, 1);
  assert.equal(ROOT_PROVIDER_REGISTRY.calculator.length, 1);
  assert.notEqual(ROOT_PROVIDER_REGISTRY.app, ROOT_PROVIDER_REGISTRY.link);

  const { deps } = makeDeps();
  const stoppedAppIds = buildActionsForContext(
    {
      type: "root",
      result: { id: "app:com.apple.Safari", kind: "app", title: "Safari", subtitle: null, positions: [] },
      details: {
        id: "app:com.apple.Safari",
        kind: "app",
        title: "Safari",
        path: "/Applications/Safari.app",
        bundleId: "com.apple.Safari",
        target: null,
        action: null,
        extension: null,
        command: null,
        uninstallId: null,
        isRunning: false,
      },
      packageRows: [],
    },
    deps,
  ).map((item) => item.id);
  assert.equal(stoppedAppIds.includes("app-hide"), false);
  assert.equal(stoppedAppIds.includes("app-quit"), false);
  assert.equal(stoppedAppIds.includes("app-force-quit"), false);
  assert.equal(stoppedAppIds.includes("app-restart"), false);
});

test("root link context includes edit, copy name/link, delete, and settings", () => {
  const { deps } = makeDeps();
  const actions = buildActionsForContext(
    {
      type: "root",
      result: { id: "link:baidu", kind: "link", title: "Baidu", subtitle: "https://baidu.com", positions: [] },
      details: null,
      packageRows: [],
    },
    deps,
  );
  assert.deepEqual(
    actions.map((item) => item.id),
    [
      "open",
      "link-edit",
      "link-copy-url",
      "link-copy-name",
      "link-duplicate",
      "link-open-settings",
      "settings",
      "link-delete",
    ],
  );
});

test("temporary URLs open, copy, and prefill the same full address", () => {
  const { withFallbackResults } = loadTsx("./lib/fallbackCommands.ts");
  const url = "https://example.test/path?q=One%20Two#share";
  const [result] = withFallbackResults([], url);
  const { deps, calls } = makeDeps({ toggleFavorite: () => assert.fail("temporary favorite") });
  deps.saveQuicklink = (target) => calls.push(["saveQuicklink", target]);
  const actions = buildActionsForContext({ type: "root", result, details: null, packageRows: [] }, deps);

  assert.deepEqual(actions.map((item) => item.id), [
    "direct-url-open", "direct-url-copy", "direct-url-save", "settings",
  ]);
  for (const action of actions.slice(0, 3)) action.onSelect();
  assert.deepEqual(calls, [
    ["runResult", result],
    ["copyText", url, "action.linkCopied"],
    ["saveQuicklink", url],
  ]);
});

test("root calculator, snippet, builtin, and packages contexts return tailored actions", () => {
  const { deps } = makeDeps();
  const calcIds = buildActionsForContext(
    {
      type: "root",
      result: { id: "calculator:1+1", kind: "calculator", title: "= 2", subtitle: "1+1", positions: [] },
      details: null,
      packageRows: [],
    },
    deps,
  ).map((item) => item.id);
  assert.deepEqual(calcIds, [
    "open",
    "calc-copy-expression",
    "calc-copy-equation",
    "settings",
  ]);

  const snippetIds = buildActionsForContext(
    {
      type: "root",
      result: { id: "snippet:s1", kind: "snippet", title: "Docs", subtitle: "::docs", positions: [] },
      details: null,
      packageRows: [],
    },
    deps,
  ).map((item) => item.id);
  assert.deepEqual(snippetIds, ["open", "snippet-copy", "snippet-manage", "settings"]);

  const builtinIds = buildActionsForContext(
    {
      type: "root",
      result: { id: "builtin:packages", kind: "builtin", title: "Packages", subtitle: null, positions: [] },
      details: null,
      packageRows: [],
    },
    deps,
  ).map((item) => item.id);
  assert.deepEqual(builtinIds, ["open", "command-copy-id", "command-configure-alias", "settings"]);

  const packageIds = buildActionsForContext({ type: "packages", pkg: samplePackages[0] }, deps).map(
    (item) => item.id,
  );
  assert.deepEqual(packageIds, [
    "package-upgrade",
    "package-copy-command",
    "package-copy-id",
    "package-upgrade-all",
    "package-diagnostics",
    "settings",
  ]);
});

test("matchesActionHotkey enforces modifiers and ignores IME composition", () => {
  const copyPath = { key: "c", mod: true, shift: true };
  assert.equal(matchesActionHotkey({ key: "C", metaKey: true, shiftKey: true }, copyPath), true);
  assert.equal(matchesActionHotkey({ key: "c", ctrlKey: true, shiftKey: true }, copyPath), true);
  assert.equal(matchesActionHotkey({ key: "c", metaKey: true }, copyPath), false);
  assert.equal(matchesActionHotkey({ key: "c", metaKey: true, shiftKey: true, isComposing: true }, copyPath), false);
  assert.equal(matchesActionHotkey({ key: "c" }, { key: "c" }), false);
});

test("root link actions support in-place edit and duplicate", () => {
  const { deps, calls } = makeDeps();
  const actions = buildActionsForContext(
    {
      type: "root",
      result: {
        id: "link:bili",
        kind: "link",
        title: "B站",
        subtitle: "https://search.bilibili.com/all?keyword={argument}",
        positions: [],
      },
      details: {
        target: "https://search.bilibili.com/all?keyword={argument}",
        path: null,
      },
      packageRows: [],
    },
    deps,
  );
  const edit = actions.find((item) => item.id === "link-edit");
  const duplicate = actions.find((item) => item.id === "link-duplicate");
  assert.ok(edit);
  assert.ok(duplicate);
  assert.deepEqual(edit.hotkey, { key: "e", mod: true });
  assert.deepEqual(duplicate.hotkey, { key: "d", mod: true });
  edit.onSelect();
  duplicate.onSelect();
  assert.deepEqual(calls, [
    ["editLink", "bili", "B站", "https://search.bilibili.com/all?keyword={argument}"],
    ["duplicateLink", "B站", "https://search.bilibili.com/all?keyword={argument}"],
  ]);
});

test("root favorite actions toggle and reorder based on position", () => {
  const { deps, calls } = makeDeps({
    toggleFavorite: (...args) => calls.push(["toggleFavorite", ...args]),
    reorderFavorites: (...args) => calls.push(["reorderFavorites", ...args]),
  });

  const nonFavoriteActions = buildActionsForContext(
    {
      type: "root",
      result: { id: "builtin:packages", kind: "builtin", title: "Packages", subtitle: null, positions: [], favorite: false },
      details: null,
      packageRows: [],
      favoriteIds: ["builtin:notes", "builtin:packages"],
    },
    deps,
  );
  const addFav = nonFavoriteActions.find((item) => item.id === "favorite-toggle");
  assert.ok(addFav);
  assert.equal(addFav.title, "action.favoriteAdd");
  assert.equal(nonFavoriteActions.some((item) => item.id === "favorite-move-up"), false);
  assert.equal(nonFavoriteActions.some((item) => item.id === "favorite-move-down"), false);
  addFav.onSelect();

  const middleActions = buildActionsForContext(
    {
      type: "root",
      result: { id: "builtin:b", kind: "builtin", title: "B", subtitle: null, positions: [], favorite: true },
      details: null,
      packageRows: [],
      favoriteIds: ["builtin:a", "builtin:b", "builtin:c"],
    },
    deps,
  );
  const removeFav = middleActions.find((item) => item.id === "favorite-toggle");
  const moveUp = middleActions.find((item) => item.id === "favorite-move-up");
  const moveTop = middleActions.find((item) => item.id === "favorite-move-top");
  const moveDown = middleActions.find((item) => item.id === "favorite-move-down");
  assert.ok(removeFav);
  assert.equal(removeFav.title, "action.favoriteRemove");
  assert.ok(moveUp);
  assert.ok(moveTop);
  assert.ok(moveDown);
  moveUp.onSelect();
  moveTop.onSelect();
  moveDown.onSelect();

  const firstActions = buildActionsForContext(
    {
      type: "root",
      result: { id: "builtin:a", kind: "builtin", title: "A", subtitle: null, positions: [], favorite: true },
      details: null,
      packageRows: [],
      favoriteIds: ["builtin:a", "builtin:b"],
    },
    deps,
  );
  assert.equal(firstActions.some((item) => item.id === "favorite-move-up"), false);
  assert.equal(firstActions.some((item) => item.id === "favorite-move-top"), false);
  assert.equal(firstActions.some((item) => item.id === "favorite-move-down"), true);

  const lastActions = buildActionsForContext(
    {
      type: "root",
      result: { id: "builtin:b", kind: "builtin", title: "B", subtitle: null, positions: [], favorite: true },
      details: null,
      packageRows: [],
      favoriteIds: ["builtin:a", "builtin:b"],
    },
    deps,
  );
  assert.equal(lastActions.some((item) => item.id === "favorite-move-up"), true);
  assert.equal(lastActions.some((item) => item.id === "favorite-move-top"), true);
  assert.equal(lastActions.some((item) => item.id === "favorite-move-down"), false);

  assert.deepEqual(calls, [
    ["toggleFavorite", "builtin:packages", false],
    ["reorderFavorites", ["builtin:b", "builtin:a", "builtin:c"]],
    ["reorderFavorites", ["builtin:b", "builtin:a", "builtin:c"]],
    ["reorderFavorites", ["builtin:a", "builtin:c", "builtin:b"]],
  ]);
});

test("emoji action context exposes paste, copy, pin, unicode, html entity, and settings", () => {
  const { deps, calls } = makeDeps({
    locale: "zh-CN",
    pasteEmoji: (entry) => calls.push(["pasteEmoji", entry.char]),
    copyEmoji: (entry) => calls.push(["copyEmoji", entry.char]),
    togglePinEmoji: (entry) => calls.push(["togglePinEmoji", entry.char]),
  });
  const entry = {
    char: "👋",
    name: "Waving Hand",
    zhName: "挥手",
    category: "people",
    keywords: ["wave"],
    searchHaystack: "👋 waving hand 挥手",
    supportsSkinTone: true,
    isSymbol: false,
  };
  const actions = buildActionsForContext(
    {
      type: "emoji",
      entry,
      renderedChar: "👋🏽",
      isPinned: false,
      primaryAction: "paste",
      previousAppName: "Cursor",
    },
    deps,
  );
  const ids = actions.map((item) => item.id);
  assert.equal(ids[0], "emoji-paste");
  assert.ok(ids.includes("emoji-copy"));
  assert.ok(ids.includes("emoji-pin"));
  assert.ok(ids.includes("emoji-copy-codepoint"));
  assert.ok(ids.includes("emoji-copy-html"));
  assert.ok(ids.includes("emoji-copy-name"));
  assert.ok(ids.includes("emoji-open-settings"));

  actions.find((item) => item.id === "emoji-paste").onSelect();
  actions.find((item) => item.id === "emoji-pin").onSelect();
  actions.find((item) => item.id === "emoji-copy-codepoint").onSelect();
  actions.find((item) => item.id === "emoji-copy-html").onSelect();
  actions.find((item) => item.id === "emoji-open-settings").onSelect();

  assert.deepEqual(calls, [
    ["pasteEmoji", "👋"],
    ["togglePinEmoji", "👋"],
    ["copyText", "U+1F44B U+1F3FD", "emoji.codePointCopied"],
    ["copyText", "&#x1F44B;&#x1F3FD;", "emoji.htmlEntityCopied"],
    ["openSettings", "emoji"],
  ]);
});

test("home file actions use the full path even for duplicate names and keep both continuations distinct", () => {
  const { deps, calls } = makeDeps();
  deps.continueFiles = () => calls.push(["all"]);
  deps.openFileSearch = path => calls.push(["search", path]);
  deps.previewFile = file => calls.push(["preview", file.path]);
  const path = "/fixture/B/same.txt";
  const result = { id: "file:" + path, title: "same.txt", kind: "file", positions: [] };
  const actions = buildActionsForContext({ type: "root", result }, deps);
  assert.equal(actions[0].id, "file-open");
  for (const id of ["file-open", "file-quick-look", "file-reveal", "file-copy-path", "file-all", "file-search"]) {
    actions.find(action => action.id === id).onSelect();
  }
  assert.deepEqual(calls, [
    ["runResult", result], ["preview", path], ["revealPath", path],
    ["copyText", path, "files.action.pathCopied"], ["all"], ["search", path],
  ]);
  assert(!buildActionsForContext({ type: "root", result }, { ...deps, continueFiles: undefined })
    .some(action => action.id === "file-all"));
});
