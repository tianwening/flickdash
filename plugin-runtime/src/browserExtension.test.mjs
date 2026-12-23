import assert from "node:assert/strict";
import test from "node:test";
import { createBrowserExtensionBridge } from "./browserExtension.js";

test("returns tabs and frontmost tab when host provides them", async () => {
  const calls = [];
  const sampleTab = {
    id: 10,
    windowId: 1,
    title: "Example",
    url: "https://example.com",
    active: true,
  };
  const hostCall = async (ns, method, args) => {
    calls.push([ns, method, args]);
    if (method === "getTabs") return [sampleTab];
    if (method === "getFrontmostTab") return sampleTab;
    return null;
  };
  const unsupported = (name) => {
    throw new Error(`unsupported: ${name}`);
  };

  const { BrowserExtension, getFrontmostBrowserTab } = createBrowserExtensionBridge(
    hostCall,
    unsupported,
  );
  assert.ok(Object.isFrozen(BrowserExtension));
  assert.deepEqual(await BrowserExtension.getTabs(), [sampleTab]);
  assert.deepEqual(await getFrontmostBrowserTab(), sampleTab);
  assert.deepEqual(calls, [
    ["BrowserExtension", "getTabs", []],
    ["BrowserExtension", "getFrontmostTab", []],
  ]);
});

test("degrades gracefully when disconnected or host returns null/undefined", async () => {
  const hostCall = async (_ns, method) => (method === "getTabs" ? null : undefined);
  const unsupported = (name) => Promise.reject(new Error(`unsupported: ${name}`));

  const { BrowserExtension, getFrontmostBrowserTab } = createBrowserExtensionBridge(
    hostCall,
    unsupported,
  );
  assert.deepEqual(await BrowserExtension.getTabs(), []);
  assert.equal(await getFrontmostBrowserTab(), null);
  await assert.rejects(() => BrowserExtension.getContent(), /BrowserExtension\.getContent/);
});
