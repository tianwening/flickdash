import assert from "node:assert/strict";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const noop = () => {};
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("en-US");
const ipcMock = { processIcon: async () => null };
const { SystemMonitorView } = loadTsx("./components/SystemMonitorView.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": ipcMock,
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
  {
    pid: 123,
    name: "Chrome",
    cpuPercent: "12.4%",
    cpuValue: 12.4,
    memory: "512 MB",
    memoryKb: 524288,
    iconPath: "/Applications/Google Chrome.app",
  },
  {
    pid: 456,
    name: "syslogd",
    cpuPercent: "0.5%",
    cpuValue: 0.5,
    memory: "64 MB",
    memoryKb: 65536,
    iconPath: null,
  },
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
      onActivate: noop,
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
      onActivate: noop,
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
      onActivate: noop,
    }),
  );
  assert.match(html, /the machine could not be read/);
});

const groups = [
  {
    id: "app:/Applications/Google Chrome.app",
    name: "Google Chrome",
    iconPath: "/Applications/Google Chrome.app",
    count: 12,
    cpuValue: 24.9,
    cpuPercent: "24.9%",
    memoryKb: 4128768,
    memory: "3.9 GB",
    pids: [123, 124],
  },
  {
    id: "pid:456",
    name: "syslogd",
    iconPath: null,
    count: 1,
    cpuValue: 0.5,
    cpuPercent: "0.5%",
    memoryKb: 65536,
    memory: "64 MB",
    pids: [456],
  },
];

test("the kill page shows what the machine uses right now", () => {
  const { KillProcessView } = loadTsx("./components/KillProcessView.tsx", {
    "../i18n/i18n": i18nMock,
    "../ipc": ipcMock,
  });
  const html = renderToStaticMarkup(
    createElement(KillProcessView, {
      entries: groups,
      metrics,
      selectedIndex: 0,
      loading: false,
      error: null,
      onSelect: noop,
      onRequestKill: noop,
    }),
  );
  assert.match(html, /CPU 22%/);
  assert.match(html, /Memory 13 GB \/ 16 GB/);
  assert.match(html, /Disk 408 GB \/ 483 GB/);
  assert.match(html, /Google Chrome/);
  assert.match(html, /12 processes/);
  assert.match(html, /24.9%/);
  assert.match(html, /3.9 GB/);
  assert.match(html, /syslogd/);
});

test("the kill page folds one application's processes into a summed row and sorts them", async () => {
  const { groupProcesses, sortProcessGroups } = await import("../lib/processSort.ts");
  const rows = [
    { pid: 1, name: "Google Chrome Helper", cpuPercent: "2.0%", cpuValue: 2, memory: "100 MB", memoryKb: 102400, startTime: 100, iconPath: "/Applications/Google Chrome.app" },
    { pid: 2, name: "Google Chrome", cpuPercent: "22.9%", cpuValue: 22.9, memory: "3.8 GB", memoryKb: 3984588, startTime: 200, iconPath: "/Applications/Google Chrome.app" },
    { pid: 3, name: "alpha", cpuPercent: "1.0%", cpuValue: 1, memory: "2 GB", memoryKb: 2097152, startTime: null, iconPath: null },
    { pid: 4, name: "beta", cpuPercent: "42.5%", cpuValue: 42.5, memory: "120 MB", memoryKb: 122880, startTime: 400, iconPath: null },
  ];
  const grouped = groupProcesses(rows);
  const chrome = grouped.find((group) => group.name === "Google Chrome");
  assert.equal(chrome?.count, 2);
  assert.deepEqual(chrome?.pids, [1, 2]);
  assert.deepEqual(chrome?.startTimes, [100, 200]);
  assert.equal(chrome?.cpuPercent, "24.9%");
  assert.equal(chrome?.memory, "3.9 GB");
  assert.equal(grouped.find((group) => group.name === "alpha")?.count, 1);
  assert.deepEqual(sortProcessGroups(grouped, "cpu").map((group) => group.name), [
    "beta",
    "Google Chrome",
    "alpha",
  ]);
  assert.deepEqual(sortProcessGroups(grouped, "memory").map((group) => group.name), [
    "Google Chrome",
    "alpha",
    "beta",
  ]);
});
