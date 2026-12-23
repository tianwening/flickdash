import test from "node:test";
import assert from "node:assert/strict";
import {
  detectHotkeyConflict,
  normalizeShortcut,
  shortcutFromKeyEvent,
} from "./commandHotkeys.ts";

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
  assert.equal(shortcutFromKeyEvent({ key: "Shift", shiftKey: true }), null);
  assert.equal(shortcutFromKeyEvent({ key: "a" }), null);
});
