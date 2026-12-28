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

test("LoadingState renders three staggered wave dots and a localized status when delayMs is 0", () => {
  i18nMock.setLocale("zh-CN");
  const zhHtml = renderToStaticMarkup(createElement(LoadingState, { delayMs: 0 }));
  assert.match(zhHtml, /role="status"/);
  assert.match(zhHtml, /aria-live="polite"/);
  assert.match(zhHtml, /aria-busy="true"/);
  assert.match(zhHtml, /class="sr-only">正在加载…/);
  assert.equal((zhHtml.match(/motion-safe:animate-loading-wave/g) ?? []).length, 3);
  assert.deepEqual(
    Array.from(zhHtml.matchAll(/--loading-delay:(\d+)ms/g), (match) => Number(match[1])),
    [0, 220, 440],
  );

  i18nMock.setLocale("en-US");
  const enHtml = renderToStaticMarkup(createElement(LoadingState, { delayMs: 0 }));
  assert.match(enHtml, /class="sr-only">Loading…/);
});

test("LoadingState shows a single visible detail for an explained wait", () => {
  i18nMock.setLocale("zh-CN");
  const html = renderToStaticMarkup(
    createElement(LoadingState, {
      variant: "inline",
      detail: i18nMock.t("packages.loadingHint"),
      delayMs: 0,
    }),
  );
  assert.match(html, /<span>正在读取本地包管理器…<\/span>/);
  assert.doesNotMatch(html, /正在加载…|sr-only/);
  assert.match(html, /inline-flex/);
});

test("LoadingState inline waits also keep a specific label visually hidden", () => {
  i18nMock.setLocale("zh-CN");
  const html = renderToStaticMarkup(createElement(LoadingState, {
    variant: "inline",
    label: i18nMock.t("snippets.loading"),
    delayMs: 0,
  }));
  assert.match(html, /role="status"/);
  assert.match(html, /class="sr-only">正在读取文本片段…/);
  assert.equal((html.match(/motion-safe:animate-loading-wave/g) ?? []).length, 3);
});

test("LoadingState reserves the floating footer only for split-view panel loads", () => {
  const splitHtml = renderToStaticMarkup(
    createElement(LoadingState, { delayMs: 0, reserveFooter: true }),
  );
  assert.match(splitHtml, /pt-12 pb-\[104px\]/);
  assert.doesNotMatch(splitHtml, /py-12/);

  const regularHtml = renderToStaticMarkup(createElement(LoadingState, { delayMs: 0 }));
  assert.match(regularHtml, /py-12/);
  assert.doesNotMatch(regularHtml, /pb-\[104px\]/);
});
