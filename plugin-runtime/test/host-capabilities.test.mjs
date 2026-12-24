import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const testDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(testDir, "../..");
const runtimePath = path.join(repoRoot, "plugin-runtime", "dist", "runtime.cjs");
const fixtureDir = path.join(repoRoot, "src-tauri", "target", "host-capability-test-fixtures");

async function runFixture(name, source, mockResult = () => ({ ok: true, value: null })) {
  mkdirSync(fixtureDir, { recursive: true });
  const entry = path.join(fixtureDir, `${name}.cjs`);
  writeFileSync(entry, source, "utf8");

  const child = spawn(process.execPath, [runtimePath], { stdio: ["pipe", "pipe", "pipe"] });
  const calls = [];
  let buffer = "";
  let done = false;

  const finished = new Promise((resolve, reject) => {
    child.stdout.setEncoding("utf8");
    child.stdout.on("data", (chunk) => {
      buffer += chunk;
      let idx = buffer.indexOf("\n");
      while (idx >= 0) {
        const line = buffer.slice(0, idx).trim();
        buffer = buffer.slice(idx + 1);
        if (line) {
          const msg = JSON.parse(line);
          if (msg.type === "ready") {
            child.stdin.write(
              `${JSON.stringify({
                type: "start",
                sessionId: name,
                entry,
                mode: "no-view",
                context: { launchType: "userInitiated", arguments: {} },
              })}\n`,
            );
          } else if (msg.type === "hostCall") {
            calls.push(msg);
            const res = mockResult(msg);
            child.stdin.write(
              `${JSON.stringify({
                type: "hostResult",
                sessionId: msg.sessionId,
                callId: msg.callId,
                ok: res.ok ?? true,
                value: res.value ?? null,
                error: res.error ?? undefined,
              })}\n`,
            );
          } else if (msg.type === "finished") {
            done = true;
            resolve();
          } else if (msg.type === "failed") {
            reject(new Error(msg.message));
          }
        }
        idx = buffer.indexOf("\n");
      }
    });
    child.once("exit", (code) => {
      if (!done) reject(new Error(`runtime exited early (${code})`));
    });
  });

  child.stdin.write(`${JSON.stringify({ type: "boot", config: {} })}\n`);
  try {
    await finished;
  } finally {
    if (!child.killed) child.stdin.write(`${JSON.stringify({ type: "shutdown" })}\n`);
  }
  return calls;
}

test("selection APIs dispatch host calls to the system", async () => {
  const calls = await runFixture(
    "selection-apis",
    `const { getSelectedText, getSelectedFinderItems } = require("@raycast/api");
    module.exports = async function () {
      const text = await getSelectedText();
      if (text !== "selected text") throw new Error("unexpected text");
      const items = await getSelectedFinderItems();
      if (!Array.isArray(items)) throw new Error("unexpected items");
    };`,
    (msg) =>
      msg.method === "getSelectedText"
        ? { ok: true, value: "selected text" }
        : { ok: true, value: [{ path: "/tmp/notes.md", name: "notes.md" }] },
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["System", "getSelectedText"],
      ["System", "getSelectedFinderItems"],
    ],
  );
});

test("the browser tab API asks the host for the frontmost tab", async () => {
  const calls = await runFixture(
    "browser-tab-api",
    `const { getFrontmostBrowserTab } = require("@raycast/api");
    module.exports = async function () {
      const tab = await getFrontmostBrowserTab();
      if (!tab || tab.url !== "https://example.com") throw new Error("unexpected tab");
    };`,
    () => ({ ok: true, value: { id: 3, url: "https://example.com", title: "Example" } }),
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [["BrowserExtension", "getFrontmostTab"]],
  );
});

test("the window management API dispatches host calls", async () => {
  const calls = await runFixture(
    "window-management-api",
    `const { WindowManagement } = require("@raycast/api");
    module.exports = async function () {
      await WindowManagement.getWindowsOnActiveDesktop();
      await WindowManagement.getActiveWindow();
      await WindowManagement.setWindowBounds(12, { x: 10, y: 20, width: 800, height: 600 });
    };`,
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["WindowManagement", "getWindowsOnActiveDesktop"],
      ["WindowManagement", "getActiveWindow"],
      ["WindowManagement", "setWindowBounds"],
    ],
  );
  assert.deepEqual(calls[2].args, [
    { windowId: 12, bounds: { x: 10, y: 20, width: 800, height: 600 } },
  ]);
});

test("the window management API accepts one object holding the request", async () => {
  const calls = await runFixture(
    "window-management-object-api",
    `const { WindowManagement } = require("@raycast/api");
    module.exports = async function () {
      await WindowManagement.setWindowBounds({ windowId: 7, bounds: { x: 0, y: 0, width: 640, height: 480 } });
    };`,
  );

  assert.deepEqual(calls[0].args, [
    { windowId: 7, bounds: { x: 0, y: 0, width: 640, height: 480 } },
  ]);
});

test("a broken window bounds request never reaches the host", async () => {
  await assert.rejects(
    runFixture(
      "window-management-invalid-api",
      `const { WindowManagement } = require("@raycast/api");
      module.exports = async function () {
        await WindowManagement.setWindowBounds(0, { x: 0, y: 0, width: 100, height: 100 });
      };`,
    ),
    /invalid_window_id/,
  );
});

test("a host error reaches the plugin as the stable error code", async () => {
  await assert.rejects(
    runFixture(
      "selection-error-api",
      `const { getSelectedText } = require("@raycast/api");
      module.exports = async function () {
        await getSelectedText();
      };`,
      () => ({ ok: false, error: "error.selection.permission_denied" }),
    ),
    /error\.selection\.permission_denied/,
  );
});

test("selection APIs handle empty results and null cleanly", async () => {
  let selectedTextCalls = 0;
  const calls = await runFixture(
    "selection-empty-api",
    `const { getSelectedText, getSelectedFinderItems } = require("@raycast/api");
    module.exports = async function () {
      const emptyText = await getSelectedText();
      if (emptyText !== "") throw new Error("expected empty string");
      const nullText = await getSelectedText();
      if (nullText !== null) throw new Error("expected null text");
      const items = await getSelectedFinderItems();
      if (!Array.isArray(items) || items.length !== 0) throw new Error("expected empty array");
    };`,
    (msg) => {
      if (msg.method === "getSelectedFinderItems") return { ok: true, value: [] };
      return { ok: true, value: selectedTextCalls++ === 0 ? "" : null };
    },
  );
  assert.equal(calls.length, 3);
});

test("getSelectedFinderItems surfaces permission denied and unsupported errors", async () => {
  await assert.rejects(
    runFixture(
      "finder-permission-denied-api",
      `const { getSelectedFinderItems } = require("@raycast/api");
      module.exports = async function () {
        await getSelectedFinderItems();
      };`,
      () => ({ ok: false, error: "error.selection.permission_denied" }),
    ),
    /error\.selection\.permission_denied/,
  );

  await assert.rejects(
    runFixture(
      "finder-unsupported-api",
      `const { getSelectedFinderItems } = require("@raycast/api");
      module.exports = async function () {
        await getSelectedFinderItems();
      };`,
      () => ({ ok: false, error: "error.selection.unsupported" }),
    ),
    /error\.selection\.unsupported/,
  );
});

test("browser tab API handles empty results and extension disconnected", async () => {
  const calls = await runFixture(
    "browser-empty-api",
    `const { getFrontmostBrowserTab, BrowserExtension } = require("@raycast/api");
    module.exports = async function () {
      const tab = await getFrontmostBrowserTab();
      if (tab !== null) throw new Error("expected null tab");
      const tabs = await BrowserExtension.getTabs();
      if (!Array.isArray(tabs) || tabs.length !== 0) throw new Error("expected empty tabs");
    };`,
    () => ({ ok: true, value: null }),
  );
  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["BrowserExtension", "getFrontmostTab"],
      ["BrowserExtension", "getTabs"],
    ],
  );

  await assert.rejects(
    runFixture(
      "browser-disconnected-api",
      `const { getFrontmostBrowserTab } = require("@raycast/api");
      module.exports = async function () {
        await getFrontmostBrowserTab();
      };`,
      () => ({ ok: false, error: "error.browser.extension_not_connected" }),
    ),
    /error\.browser\.extension_not_connected/,
  );
});

test("window management rejects invalid window IDs and bounds before host call", async () => {
  const calls = await runFixture(
    "window-management-boundaries-api",
    `const { WindowManagement } = require("@raycast/api");
    function expectErr(fn, expected) {
      let caught = null;
      try {
        fn();
      } catch (err) {
        caught = err;
      }
      if (!caught || !String(caught.message).includes(expected)) {
        throw new Error("expected " + expected + " but got " + (caught && caught.message));
      }
    }
    module.exports = async function () {
      const windows = await WindowManagement.getWindowsOnActiveDesktop();
      if (!Array.isArray(windows) || windows.length !== 0) throw new Error("expected empty windows");
      const active = await WindowManagement.getActiveWindow();
      if (active !== null) throw new Error("expected null active window");

      expectErr(() => WindowManagement.setWindowBounds(0, { x: 0, y: 0, width: 100, height: 100 }), "error.window.invalid_window_id");
      expectErr(() => WindowManagement.setWindowBounds(-5, { x: 0, y: 0, width: 100, height: 100 }), "error.window.invalid_window_id");
      expectErr(() => WindowManagement.setWindowBounds(1.5, { x: 0, y: 0, width: 100, height: 100 }), "error.window.invalid_window_id");
      expectErr(() => WindowManagement.setWindowBounds({ bounds: { x: 0, y: 0, width: 100, height: 100 } }), "error.window.invalid_window_id");
      expectErr(() => WindowManagement.setWindowBounds(3, { x: 0, y: 0, width: 0, height: 100 }), "error.window.invalid_rect");
      expectErr(() => WindowManagement.setWindowBounds(3, { x: 0, y: 0, width: 100, height: -20 }), "error.window.invalid_rect");
      expectErr(() => WindowManagement.setWindowBounds(3, { x: Number.NaN, y: 0, width: 100, height: 100 }), "error.window.invalid_rect");
      expectErr(() => WindowManagement.setWindowBounds({ windowId: 3, bounds: { x: 0, y: 0, width: Number.POSITIVE_INFINITY, height: 100 } }), "error.window.invalid_rect");

      await WindowManagement.setWindowBounds(9, { x: 10.9, y: -2.7, width: 800.4, height: 600.8 });
    };`,
    (msg) => {
      if (msg.method === "getWindowsOnActiveDesktop") return { ok: true, value: [] };
      return { ok: true, value: null };
    },
  );

  assert.deepEqual(
    calls.map((call) => [call.api, call.method]),
    [
      ["WindowManagement", "getWindowsOnActiveDesktop"],
      ["WindowManagement", "getActiveWindow"],
      ["WindowManagement", "setWindowBounds"],
    ],
  );
  assert.deepEqual(calls[2].args, [
    { windowId: 9, bounds: { x: 10, y: -2, width: 800, height: 600 } },
  ]);
});
