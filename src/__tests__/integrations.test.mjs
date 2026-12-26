import assert from "node:assert/strict";
import test from "node:test";
import {
  appleShortcutFolders,
  filterAppleShortcuts,
  parseLightSwitchStatus,
  parsePowerToysModules,
} from "../lib/integrationsLogic.ts";

test("extracts sorted unique Apple Shortcut folders", () => {
  const folders = appleShortcutFolders([
    { name: "A", folder: "Work" },
    { name: "B", folder: null },
    { name: "C", folder: "Home" },
    { name: "D", folder: "Work" },
  ]);
  assert.deepEqual(folders, ["Home", "Work"]);
});

test("filters Apple Shortcuts by query and folder", () => {
  const items = [
    { name: "Translate Selection", folder: "Work" },
    { name: "Morning Routine", folder: "Home" },
    { name: "Quick Note", folder: null },
  ];
  assert.equal(filterAppleShortcuts(items, "", "all").length, 3);
  assert.deepEqual(
    filterAppleShortcuts(items, "", "__unfiled__").map((x) => x.name),
    ["Quick Note"],
  );
  assert.deepEqual(
    filterAppleShortcuts(items, "trans", "Work").map((x) => x.name),
    ["Translate Selection"],
  );
  assert.equal(filterAppleShortcuts(items, "morning", "Work").length, 0);
});

test("parses PowerToys modules JSON defensively", () => {
  const parsed = parsePowerToysModules(
    JSON.stringify([
      { id: "LightSwitch", displayName: "Light Switch", enabled: true },
      { Name: "FancyZones", Enabled: false },
      { invalid: true },
    ]),
  );
  assert.deepEqual(parsed, [
    { id: "LightSwitch", name: "Light Switch", enabled: true },
    { id: "FancyZones", name: "FancyZones", enabled: false },
  ]);
  assert.deepEqual(parsePowerToysModules("not-json"), []);
});

test("parses PowerToys Light Switch status JSON defensively", () => {
  assert.deepEqual(
    parseLightSwitchStatus(JSON.stringify({ enabled: true, mode: "SunsetToSunrise", theme: "dark" })),
    { enabled: true, mode: "SunsetToSunrise", currentTheme: "dark" },
  );
  assert.deepEqual(
    parseLightSwitchStatus(JSON.stringify({ mode: "UnknownMode" })),
    { enabled: false, mode: "Off", currentTheme: null },
  );
  assert.deepEqual(parseLightSwitchStatus("broken"), {
    enabled: false,
    mode: "Off",
    currentTheme: null,
  });
});
