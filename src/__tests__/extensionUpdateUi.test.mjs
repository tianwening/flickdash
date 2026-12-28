import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";
import { permissionLabel } from "../lib/pluginPermissions.ts";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const { t } = i18nMock;

const ipcMock = {
  pluginPreferences: async () => ({}),
  pluginPreferencesManifest: async () => null,
  pluginPermissions: async () => [],
  pluginSetPermission: async () => {},
};

const { ExtensionDetailPage } = loadTsx("./components/settings/ExtensionDetailPage.tsx", {
  "../../i18n/i18n": i18nMock,
  "../../ipc": ipcMock,
  "../i18n/i18n": i18nMock,
  "../ipc": ipcMock,
});

const { ExtensionStoreView, storeActionPlan } = loadTsx("./components/ExtensionStoreView.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": {
    storeGetConfig: async () => ({ defaultRegistryUrl: "", allowedHosts: [] }),
    storeFetchRegistry: async () => "",
    storeSearchExtensions: async () => [],
    storeUninstallExtension: async () => {},
    storeInstallRemote: async () => "",
    pluginSetPermission: async () => {},
  },
});

const updateEntry = {
  extension: {
    id: "synthetic.tools",
    name: "Synthetic Tools",
    version: "2.0.0",
    description: "Synthetic update for UI regression",
    author: "Synthetic",
    platforms: ["macos"],
    categories: ["tools"],
    license: "MIT",
    archiveUrl: "https://example.invalid/synthetic-tools-2.0.0.zip",
    sha256: "a".repeat(64),
    sizeBytes: 128,
    sdk: "@flickdash/api",
    permissions: ["storage", "network", "clipboard.write"],
    network: ["api.example.com"],
    commands: [],
  },
  status: "update_available",
  installedVersion: "1.0.0",
  installedPermissions: ["storage"],
  installedNetwork: [],
};

test("the extension detail page shows the update permission diff before confirmation", () => {
  const html = renderToStaticMarkup(
    createElement(ExtensionDetailPage, {
      plugin: { id: "synthetic.tools", version: "1.0.0", enabled: true },
      platform: "macos",
      selectedId: null,
      aliasMap: new Map(),
      hotkeyMap: new Map(),
      conflictMap: new Map(),
      onSelect: noop,
      onToggleEnabled: noop,
      onUninstall: noop,
      availableUpdate: updateEntry,
      onUpdateExtension: noop,
      onSaveAlias: noop,
      onClearAlias: noop,
      onSaveHotkey: noop,
      onClearHotkey: noop,
      notify: noop,
    }),
  );
  assert.ok(html.includes(t("settings.page.extension.updateTitle")));
  assert.ok(html.includes(t("store.update")));
  assert.ok(html.includes(t("settings.page.extension.updatePermissionAdded", { permissions: "" }).split("{permissions}")[0]));
  assert.ok(html.includes(permissionLabel(t, "network")));
  assert.ok(html.includes(permissionLabel(t, "clipboard.write")));
  assert.ok(html.includes("api.example.com"));
  // The installed manifest already declared storage: it must not be reported
  // as a newly added permission or re-granted on update.
  assert.equal(html.includes(permissionLabel(t, "storage")), false);

  const withoutUpdate = renderToStaticMarkup(
    createElement(ExtensionDetailPage, {
      plugin: { id: "synthetic.tools", version: "1.0.0", enabled: true },
      platform: "macos",
      selectedId: null,
      aliasMap: new Map(),
      hotkeyMap: new Map(),
      conflictMap: new Map(),
      onSelect: noop,
      onToggleEnabled: noop,
      onUninstall: noop,
      onSaveAlias: noop,
      onClearAlias: noop,
      onSaveHotkey: noop,
      onClearHotkey: noop,
      notify: noop,
    }),
  );
  assert.ok(!withoutUpdate.includes(t("settings.page.extension.updateTitle")));
});

test("the detail page refuses to compute an update plan before installed metadata is known", () => {
  const { installedPermissions: _permissions, installedNetwork: _network, ...unknownEntry } =
    updateEntry;
  const html = renderToStaticMarkup(
    createElement(ExtensionDetailPage, {
      plugin: { id: "synthetic.tools", version: "1.0.0", enabled: true },
      platform: "macos",
      selectedId: null,
      aliasMap: new Map(),
      hotkeyMap: new Map(),
      conflictMap: new Map(),
      onSelect: noop,
      onToggleEnabled: noop,
      onUninstall: noop,
      availableUpdate: unknownEntry,
      onUpdateExtension: noop,
      onSaveAlias: noop,
      onClearAlias: noop,
      onSaveHotkey: noop,
      onClearHotkey: noop,
      notify: noop,
    }),
  );
  const button = html.match(/<button[^>]*>(?:(?!<\/button>)[\s\S])*?<\/button>/g)?.find((markup) =>
    markup.includes(t("store.update")),
  );
  assert.ok(button, "missing update button");
  assert.match(button, /disabled=""/);
  assert.equal(html.includes(t("settings.page.extension.updatePermissionAdded", { permissions: "" }).split("{permissions}")[0]), false);
  assert.equal(html.includes(t("settings.page.extension.updateNoNewPermissions")), false);
});

test("store update rows expose the update primary action, not install", () => {
  const actions = storeActionPlan({
    busy: false,
    embedded: true,
    handlePrimaryAction: noop,
    handleRetry: noop,
    primaryActionLabel: (status) =>
      status === "update_available" ? t("store.update") : t("store.install"),
    registryUrl: "https://example.invalid/registry.json",
    selectedItem: updateEntry,
    t,
  });
  const primary = actions.find((action) => action.id === "store.primary");
  assert.ok(primary, "missing primary store action");
  assert.equal(primary.title, t("store.update"));
  assert.equal(primary.icon, "upgrade");
  assert.equal(actions.some((action) => action.id === "store.uninstall"), false);
});

test("ExtensionStoreView keeps its empty list markup for the update regression harness", () => {
  const html = renderToStaticMarkup(
    createElement(ExtensionStoreView, { embedded: true, onBack: noop }),
  );
  assert.match(html, /role="listbox"/);
});
