import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { loadTsx } from "./tsxHarness.mjs";

const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");
await i18nMock.loadLocale("en-US");
await i18nMock.loadLocale("zh-CN");
const { LoadingState } = loadTsx("./components/ui/LoadingState.tsx", {
  "../../i18n/i18n": i18nMock,
});

test("LoadingState waits for delayMs before rendering to prevent flicker", () => {
  i18nMock.setLocale("zh-CN");
  const html = renderToStaticMarkup(createElement(LoadingState));
  assert.equal(html, "");
});

test("LoadingState renders 3 staggered breathing dots and poetic fallback when delayMs is 0", () => {
  i18nMock.setLocale("zh-CN");
  const zhHtml = renderToStaticMarkup(createElement(LoadingState, { delayMs: 0 }));
  assert.match(zhHtml, /role="status"/);
  assert.match(zhHtml, /aria-live="polite"/);
  assert.match(zhHtml, /aria-busy="true"/);
  assert.match(zhHtml, /稍候片刻…/);
  assert.equal((zhHtml.match(/class="loading-dot"/g) ?? []).length, 3);
  assert.match(zhHtml, /animation-delay:0ms/);
  assert.match(zhHtml, /animation-delay:120ms/);
  assert.match(zhHtml, /animation-delay:240ms/);

  i18nMock.setLocale("en-US");
  const enHtml = renderToStaticMarkup(createElement(LoadingState, { delayMs: 0 }));
  assert.match(enHtml, /Just a breath…/);
});

test("LoadingState inline variant renders custom label and hint horizontally", () => {
  i18nMock.setLocale("zh-CN");
  const html = renderToStaticMarkup(
    createElement(LoadingState, {
      variant: "inline",
      label: i18nMock.t("snippets.loading"),
      hint: i18nMock.t("packages.loadingHint"),
      delayMs: 0,
    }),
  );
  assert.match(html, /重拾留存片语…/);
  assert.match(html, /· /);
  assert.match(html, /inline-flex/);
});
