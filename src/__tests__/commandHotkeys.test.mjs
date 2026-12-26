import test from "node:test";
import assert from "node:assert/strict";
import { loadLocale } from "../i18n/i18n.ts";
await loadLocale("en-US");

import {
  buildUnifiedCommandGroups,
  classifyCommandGroup,
  detectHotkeyConflict,
  filterUnifiedCommands,
  normalizeShortcut,
  shortcutFromKeyEvent,
} from "../settings/commandHotkeys.ts";

test("normalizeShortcut canonicalizes modifiers and keys", () => {
  assert.equal(normalizeShortcut("Option + Ctrl + Space"), "ctrl+alt+space");
  assert.equal(normalizeShortcut("CMD+Shift+K"), "cmd+shift+k");
  assert.equal(normalizeShortcut("space"), null);
  assert.equal(normalizeShortcut("alt+"), null);
  assert.equal(normalizeShortcut("alt+unknown"), null);
});

test("detectHotkeyConflict blocks launcher and duplicate command bindings", () => {
  const existing = [
    { command_id: "app:safari", shortcut: "cmd+shift+s", enabled: true, updated_at: 1 },
    { command_id: "app:off", shortcut: "cmd+shift+d", enabled: false, updated_at: 1 },
  ];
  assert.match(
    detectHotkeyConflict("app:notes", "ctrl+alt+space", "ctrl+alt+space", existing) ?? "",
    /launcher hotkey/,
  );
  assert.match(
    detectHotkeyConflict("app:notes", "CMD+SHIFT+S", "ctrl+alt+space", existing) ?? "",
    /app:safari/,
  );
  assert.equal(
    detectHotkeyConflict("app:notes", "cmd+shift+d", "ctrl+alt+space", existing),
    null,
  );
  assert.equal(
    detectHotkeyConflict("app:safari", "cmd+shift+s", "ctrl+alt+space", existing),
    null,
  );
});

test("shortcutFromKeyEvent builds canonical shortcut from recorder event", () => {
  assert.equal(
    shortcutFromKeyEvent({ key: "k", metaKey: true, shiftKey: true }),
    "cmd+shift+k",
  );
  assert.equal(
    shortcutFromKeyEvent({ key: "ç", code: "KeyC", altKey: true }),
    "alt+c",
  );
  assert.equal(
    shortcutFromKeyEvent({ key: "\u00a0", code: "Space", altKey: true }),
    "alt+space",
  );
  assert.equal(
    shortcutFromKeyEvent({ key: "¡", code: "Digit1", altKey: true, shiftKey: true }),
    "alt+shift+1",
  );
  assert.equal(
    shortcutFromKeyEvent({ key: "Process", code: "KeyG", ctrlKey: true, altKey: true }),
    "ctrl+alt+g",
  );
  assert.equal(shortcutFromKeyEvent({ key: "Shift", shiftKey: true }), null);
  assert.equal(shortcutFromKeyEvent({ key: "a" }), null);
});

test("buildUnifiedCommandGroups classifies commands, apps, quicklinks, and attaches aliases/hotkeys", () => {
  const searchItems = [
    { id: "builtin:clipboard", kind: "builtin", title: "Clipboard History", subtitle: null, positions: [] },
    { id: "app:safari", kind: "app", title: "Safari", subtitle: "/Applications/Safari.app", positions: [] },
    { id: "calc:1", kind: "calculator", title: "2", subtitle: "1+1", positions: [] },
  ];
  const links = [
    { id: "docs", title: "Docs", target: "https://example.com", valid: true, error: null },
  ];
  const aliases = [
    { commandId: "builtin:clipboard", alias: "cb", title: "Clipboard History", missing: false },
    { commandId: "app:gone", alias: "old", title: "Gone", missing: true },
  ];
  const bindings = [
    { command_id: "app:safari", shortcut: "cmd+shift+s", enabled: true, updated_at: 1 },
    { command_id: "builtin:window-left", shortcut: "ctrl+alt+left", enabled: true, updated_at: 1 },
  ];
  const groups = buildUnifiedCommandGroups(searchItems, links, aliases, bindings);
  assert.equal(classifyCommandGroup("app", "app:notes"), "applications");
  assert.equal(classifyCommandGroup("link", "link:gh"), "quicklinks");
  assert.equal(classifyCommandGroup("builtin", "builtin:bookmarks"), "commands");
  assert.equal(groups.commands.length, 2);
  assert.equal(groups.commands[0].alias, "cb");
  assert.equal(groups.applications.length, 1);
  assert.equal(groups.applications[0].shortcut, "cmd+shift+s");
  assert.equal(groups.quicklinks.length, 1);
  assert.equal(groups.quicklinks[0].commandId, "link:docs");
});

test("filterUnifiedCommands matches title, subtitle, commandId, and alias", () => {
  const items = [
    { commandId: "builtin:clipboard", title: "Clipboard History", subtitle: null, group: "commands", alias: "cb", shortcut: null },
    { commandId: "app:safari", title: "Safari", subtitle: "/Applications/Safari.app", group: "applications", alias: null, shortcut: "cmd+shift+s" },
  ];
  assert.equal(filterUnifiedCommands(items, "cb").length, 1);
  assert.equal(filterUnifiedCommands(items, "applications/safari").length, 1);
  assert.equal(filterUnifiedCommands(items, "").length, 2);
});
