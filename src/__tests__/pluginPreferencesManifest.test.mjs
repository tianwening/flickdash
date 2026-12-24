import assert from "node:assert/strict";
import test from "node:test";

import { loadTsx } from "./tsxHarness.mjs";

// The bridge of the panel is replaced by a fake, so the test can see which
// command the panel asks for and with which arguments.
const calls = [];
const invokeMock = (name, args) => {
  calls.push({ name, args });
  return Promise.resolve({ name: "demo", preferences: [], commands: [] });
};

const ipcModule = loadTsx("./ipc.ts", {
  "@tauri-apps/api/core": { invoke: invokeMock },
  "./i18n": { getLocale: () => "zh-CN" },
});

test("the manifest of an extension is read with its own command", async () => {
  calls.length = 0;
  const manifest = await ipcModule.pluginPreferencesManifest("demo");

  assert.equal(calls.length, 1);
  assert.equal(calls[0].name, "plugin_preferences_manifest");
  assert.deepEqual(calls[0].args, { id: "demo" });
  assert.equal(manifest.name, "demo");
  assert.deepEqual(manifest.preferences, []);
});

test("the preferences of an extension keep their own command", async () => {
  calls.length = 0;
  await ipcModule.pluginPreferences("demo", { flag: true });

  assert.equal(calls[0].name, "plugin_preferences");
  assert.deepEqual(calls[0].args, { id: "demo", values: { flag: true } });
});
