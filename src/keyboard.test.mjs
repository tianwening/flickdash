import assert from "node:assert/strict";
import test from "node:test";

import { isComposing, keyAction, nextIndex } from "./keyboard.ts";

function keyEvent(key, overrides = {}) {
  return {
    key,
    keyCode: overrides.keyCode ?? 0,
    nativeEvent: { isComposing: overrides.isComposing ?? false },
  };
}

test("arrow, enter and escape map to launcher actions", () => {
  assert.equal(keyAction(keyEvent("ArrowDown")), "move-down");
  assert.equal(keyAction(keyEvent("ArrowUp")), "move-up");
  assert.equal(keyAction(keyEvent("Enter")), "run");
  assert.equal(keyAction(keyEvent("Escape")), "escape");
  assert.equal(keyAction(keyEvent("a")), "none");
});

test("keys during IME composition are ignored", () => {
  assert.equal(keyAction(keyEvent("Enter", { isComposing: true })), "none");
  assert.equal(keyAction(keyEvent("ArrowDown", { isComposing: true })), "none");
  assert.equal(keyAction(keyEvent("Escape", { keyCode: 229 })), "none");
  assert.equal(keyAction(keyEvent("Enter"), true), "none");
  assert.equal(isComposing(keyEvent("Enter", { keyCode: 229 }), false), true);
  assert.equal(isComposing(keyEvent("Enter"), false), false);
});

test("selection wraps around the result list", () => {
  assert.equal(nextIndex(0, 1, 3), 1);
  assert.equal(nextIndex(2, 1, 3), 0);
  assert.equal(nextIndex(0, -1, 3), 2);
  assert.equal(nextIndex(0, 1, 0), 0);
});
