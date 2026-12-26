import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("en-US");
const { SystemMonitorView } = loadTsx("./components/SystemMonitorView.tsx", {
  "../i18n/i18n": i18nMock,
});

const metrics = {
  cpuPercent: 22.4,
  cpuUserPercent: 13.4,
  cpuSystemPercent: 9,
  cpuCores: 8,
  memoryUsed: "13 GB",
  memoryTotal: "16 GB",
  memoryPercent: 81.25,
  diskUsed: "408 GB",
  diskTotal: "483 GB",
  diskPercent: 84.5,
};

const entries = [
  { pid: 123, name: "Chrome", cpuPercent: "12.4%", memory: "512 MB" },
  { pid: 456, name: "syslogd", cpuPercent: "0.5%", memory: "64 MB" },
];

test("the monitor shows the cpu, the memory and the disk of the machine", () => {
  const html = renderToStaticMarkup(
    createElement(SystemMonitorView, {
      metrics,
      entries,
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onKill: noop,
    }),
  );
  assert.match(html, /22%/);
  assert.match(html, /13 GB/);
  assert.match(html, /16 GB/);
  assert.match(html, /408 GB/);
  assert.match(html, /483 GB/);
  assert.match(html, /8 cores/);
});

test("the monitor lists the processes that use the most memory", () => {
  const html = renderToStaticMarkup(
    createElement(SystemMonitorView, {
      metrics,
      entries,
      selectedIndex: 1,
      loading: false,
      error: null,
      onSelect: noop,
      onKill: noop,
    }),
  );
  assert.match(html, /Chrome/);
  assert.match(html, /syslogd/);
  assert.match(html, /512 MB/);
  assert.match(html, /aria-selected="true"/);
});

test("the monitor reports a reading that failed", () => {
  const html = renderToStaticMarkup(
    createElement(SystemMonitorView, {
      metrics: null,
      entries: [],
      selectedIndex: 0,
      loading: false,
      error: "the machine could not be read",
      onSelect: noop,
      onKill: noop,
    }),
  );
  assert.match(html, /the machine could not be read/);
});

test("the kill page shows what the machine uses right now", () => {
  const { KillProcessView } = loadTsx("./components/KillProcessView.tsx", {
    "../i18n/i18n": i18nMock,
  });
  const html = renderToStaticMarkup(
    createElement(KillProcessView, {
      entries,
      metrics,
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onKill: noop,
    }),
  );
  assert.match(html, /CPU 22%/);
  assert.match(html, /Memory 13 GB \/ 16 GB/);
  assert.match(html, /Disk 408 GB \/ 483 GB/);
});
