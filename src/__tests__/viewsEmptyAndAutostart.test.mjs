import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";
import { DARK_THEME_PRESETS, LIGHT_THEME_PRESETS } from "../settings/themes.ts";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
const { t } = i18nMock;

const { GeneralPage } = loadTsx("./components/settings/GeneralPage.tsx", {
  "../../i18n/i18n": i18nMock,
  "../../ipc": {
    autostartStatus: async () => ({ enabled: false }),
    autostartSet: async (enabled) => ({ enabled }),
  },
  "../../locales": {
    SUPPORTED_LOCALES: [
      { code: "zh-CN", displayName: "zh-CN" },
      { code: "en-US", displayName: "en-US" },
    ],
  },
});

const { BookmarksView } = loadTsx("./components/BookmarksView.tsx", {
  "../i18n/i18n": i18nMock,
});

const { FilesSettingsPage } = loadTsx("./components/settings/FilesSettingsPage.tsx", {
  "../../i18n/i18n": i18nMock,
  "../../ipc": {
    fileRootsPick: async () => null,
  },
});

const { ExtensionStoreView } = loadTsx("./components/ExtensionStoreView.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": {
    storeGetConfig: async () => ({
      defaultRegistryUrl: "",
      allowedHosts: [],
    }),
    storeFetchRegistry: async () => "",
    storeSearchExtensions: async () => [],
    storeUninstallExtension: async () => {},
  },
});

function renderGeneralPage(overrides = {}) {
  return renderToStaticMarkup(
    createElement(GeneralPage, {
      theme: "auto",
      material: "glass",
      materialStatus: null,
      sensitivity: "medium",
      historyEnabled: true,
      localePreference: "system",
      changeTheme: noop,
      onMaterialChange: noop,
      changeSensitivity: noop,
      changeHistoryEnabled: noop,
      changeLocale: noop,
      ...overrides,
    }),
  );
}

test("GeneralPage renders autostart switch in disabled, enabled, and error states", () => {
  const labelText = t("settings.autostart.label");

  const offHtml = renderGeneralPage({ initialAutostartEnabled: false });
  assert.ok(offHtml.includes(labelText));
  assert.match(offHtml, /role="switch"[^>]*aria-checked="false"/);
  assert.doesNotMatch(offHtml, /role="alert"/);

  const onHtml = renderGeneralPage({ initialAutostartEnabled: true });
  assert.ok(onHtml.includes(labelText));
  assert.match(onHtml, /role="switch"[^>]*aria-checked="true"/);
  assert.doesNotMatch(onHtml, /role="alert"/);

  const errorText = "autostart-load-failed";
  const errHtml = renderGeneralPage({
    initialAutostartEnabled: false,
    initialAutostartError: errorText,
  });
  assert.match(errHtml, /role="alert"/);
  assert.ok(errHtml.includes(errorText));
});

test("GeneralPage renders palette presets as dropdowns and theme thumbnails reflect the selection", () => {
  const defaultHtml = renderGeneralPage();
  assert.ok(!defaultHtml.includes(`aria-label="${t("settings.theme.lightPreset")}"`));
  assert.ok(!defaultHtml.includes(`aria-label="${t("settings.theme.darkPreset")}"`));

  const html = renderGeneralPage({
    theme: "dark",
    lightThemePreset: "sand",
    darkThemePreset: "forest",
    material: "glass",
    changeLightThemePreset: noop,
    changeDarkThemePreset: noop,
  });

  const selectFor = (label) => {
    const match = html.match(
      new RegExp(`<select[^>]*aria-label="${label}"[^>]*>([\\s\\S]*?)</select>`),
    );
    assert.ok(match, `missing dropdown for ${label}`);
    return match[0];
  };
  const optionValues = (select) =>
    [...select.matchAll(/<option value="([^"]+)"/g)].map((match) => match[1]);

  const lightSelect = selectFor(t("settings.theme.lightPreset"));
  assert.deepEqual(optionValues(lightSelect), [...LIGHT_THEME_PRESETS]);
  assert.match(lightSelect, /<option value="sand" selected="">/);

  const darkSelect = selectFor(t("settings.theme.darkPreset"));
  assert.deepEqual(optionValues(darkSelect), [...DARK_THEME_PRESETS]);
  assert.match(darkSelect, /<option value="forest" selected="">/);

  const pressed = (label) => {
    const labelAt = html.indexOf(`<span>${label}</span>`);
    assert.notEqual(labelAt, -1, `missing option ${label}`);
    const buttonAt = html.lastIndexOf('<button type="button"', labelAt);
    const tag = html.slice(buttonAt, html.indexOf(">", buttonAt) + 1);
    return /aria-pressed="true"/.test(tag);
  };
  assert.equal(pressed(t("settings.theme.auto")), false);
  assert.equal(pressed(t("settings.theme.light")), false);
  assert.equal(pressed(t("settings.theme.dark")), true);
  assert.equal(pressed(t("settings.material.glass")), true);
  assert.equal(pressed(t("settings.material.solid")), false);
});

test("BookmarksView renders empty state using tsxHarness", () => {
  const html = renderToStaticMarkup(
    createElement(BookmarksView, {
      items: [],
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onOpen: noop,
    }),
  );
  assert.ok(html.includes(t("bookmarks.empty")));
  assert.doesNotMatch(html, /role="listbox"/);
});

test("ExtensionStoreView renders empty state using tsxHarness", () => {
  const html = renderToStaticMarkup(
    createElement(ExtensionStoreView, {
      embedded: true,
      onBack: noop,
    }),
  );
  assert.match(html, /role="listbox"/);
  assert.ok(html.includes(t("store.empty")));
  assert.doesNotMatch(html, /role="option"/);
  assert.doesNotMatch(html, /store-footer|store-header|store-shell/);
  assert.doesNotMatch(html, /<select\b|<footer\b/);
  assert.doesNotMatch(html, /overflow-y-auto/);
});

test("ExtensionStoreView embedded error state shows retry and settings actions without empty-list duplication", () => {
  const html = renderToStaticMarkup(
    createElement(ExtensionStoreView, {
      embedded: true,
      initialError: t("error.store.fetch_failed"),
      onOpenSettings: noop,
    }),
  );
  assert.match(html, /role="alert"/);
  assert.ok(html.includes(t("error.store.fetch_failed")));
  assert.ok(html.includes(t("store.retry")));
  assert.ok(html.includes(t("store.openSettings")));
  assert.ok(!html.includes(t("store.empty")));
});

test("FilesSettingsPage shows truncation footnote only when roots exist and index is truncated", () => {
  const truncatedHtml = renderToStaticMarkup(
    createElement(FilesSettingsPage, {
      authorizedRoots: ["/Users/demo/Project"],
      truncated: true,
      onAuthorizeRoot: noop,
      onRevokeRoot: noop,
    }),
  );
  assert.ok(truncatedHtml.includes(t("files.notice.truncated")));

  const normalHtml = renderToStaticMarkup(
    createElement(FilesSettingsPage, {
      authorizedRoots: ["/Users/demo/Project"],
      truncated: false,
      onAuthorizeRoot: noop,
      onRevokeRoot: noop,
    }),
  );
  assert.ok(!normalHtml.includes(t("files.notice.truncated")));
});
