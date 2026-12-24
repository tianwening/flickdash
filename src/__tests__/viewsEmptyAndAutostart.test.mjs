import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
i18nMock.setLocale("zh-CN");
const { t } = i18nMock;

const { GeneralPage } = loadTsx("./components/settings/GeneralPage.tsx", {
  "../../i18n/i18n": i18nMock,
  "../../ipc": {
    autostartStatus: async () => ({ enabled: false }),
    autostartSet: async (enabled) => ({ enabled }),
  },
  "../LocalTools": {
    LocalTools: () => null,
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

const { ExtensionStoreView } = loadTsx("./components/ExtensionStoreView.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": {
    storeGetConfig: async () => ({
      defaultRegistryUrl: "",
      allowedHosts: [],
    }),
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
  const noteText = t("settings.autostart.note");

  const offHtml = renderGeneralPage({ initialAutostartEnabled: false });
  assert.ok(offHtml.includes(labelText));
  assert.ok(offHtml.includes(noteText));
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
});
