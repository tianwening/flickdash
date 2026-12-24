import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
i18nMock.setLocale("zh-CN");
const { t } = i18nMock;

const { PrivacyAndFilesPage } = loadTsx("./components/settings/PrivacyAndFilesPage.tsx", {
  "../../i18n/i18n": i18nMock,
  "../../ipc": {
    fileRootsPick: async () => null,
  },
});

test("PrivacyAndFilesPage renders default empty state with retention and root controls", () => {
  const html = renderToStaticMarkup(
    createElement(PrivacyAndFilesPage, {
      value: {
        enabled: false,
        paused: false,
        excludedApps: [],
        maxAgeSeconds: 86400,
        maxItems: 200,
        authorizedRoots: [],
      },
      onChange: noop,
    }),
  );

  assert.ok(html.includes(t("settings.privacy.enableTitle")));
  assert.ok(html.includes(t("settings.privacy.pauseTitle")));
  assert.ok(html.includes(t("settings.privacy.maxAgeLabel")));
  assert.ok(html.includes(t("settings.privacy.maxItemsLabel")));
  assert.ok(html.includes(t("settings.privacy.excludedHeading")));
  assert.ok(html.includes(t("settings.privacy.rootsHeading")));
  assert.ok(html.includes(t("settings.privacy.authorize")));
  assert.ok(html.includes(t("settings.privacy.pickFolder")));
  assert.match(html, /value="86400"/);
  assert.match(html, /value="200"/);
  assert.doesNotMatch(html, /<li\b/);
  assert.ok(!html.includes(t("settings.privacy.save")));
  assert.ok(!html.includes(t("settings.privacy.applyRetention")));
  assert.ok(!html.includes(t("settings.privacy.simButton")));
});

test("PrivacyAndFilesPage renders synthetic excluded apps, retention, pause state, and authorized roots", () => {
  const html = renderToStaticMarkup(
    createElement(PrivacyAndFilesPage, {
      value: {
        enabled: true,
        paused: true,
        excludedApps: ["vault-app", "key-locker"],
        maxAgeSeconds: 3600,
        maxItems: 50,
        authorizedRoots: ["/virtual/docs", "/virtual/notes"],
      },
      onChange: noop,
      onSave: noop,
      onApplyRetention: noop,
      onSimulateCapture: noop,
      saving: true,
    }),
  );

  assert.ok(html.includes("vault-app"));
  assert.ok(html.includes("key-locker"));
  assert.ok(html.includes("/virtual/docs"));
  assert.ok(html.includes("/virtual/notes"));
  assert.match(html, /value="3600"/);
  assert.match(html, /value="50"/);
  assert.ok(html.includes(t("settings.privacy.applyRetention")));
  assert.ok(html.includes(t("settings.privacy.simButton")));
  assert.ok(html.includes(t("common.saving")));
  assert.match(html, /aria-checked="true"/);
});

test("PrivacyAndFilesPage renders error and notice banners without leaking real user directories", () => {
  const errorText = "synthetic-load-failed";
  const noticeText = "synthetic-capture-skipped";
  const html = renderToStaticMarkup(
    createElement(PrivacyAndFilesPage, {
      value: {
        enabled: false,
        paused: false,
        excludedApps: ["sandbox-app"],
        maxAgeSeconds: 0,
        maxItems: 1,
        authorizedRoots: ["/virtual/sandbox"],
      },
      onChange: noop,
      onSave: noop,
      error: errorText,
      notice: noticeText,
    }),
  );

  assert.ok(html.includes(errorText));
  assert.ok(html.includes(noticeText));
  assert.ok(html.includes(t("settings.privacy.save")));
  assert.match(html, /value="0"/);
  assert.match(html, /value="1"/);
  assert.doesNotMatch(html, /\/Users\/|\/home\/|[A-Za-z]:\\Users\\/);
});
