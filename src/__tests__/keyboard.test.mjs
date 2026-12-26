import assert from "node:assert/strict";
import test from "node:test";

import {
  isComposing,
  keyAction,
  nextIndex,
  resolveEmptyBackspaceAction,
  resolveEscapeAction,
} from "../launcher/keyboard.ts";
import { SUBVIEWS } from "../launcher/subviews.ts";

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

test("keyCode 229 counts as composing even when the state says no", () => {
  assert.equal(isComposing(keyEvent("a", { keyCode: 229 }), false), true);
  assert.equal(keyAction(keyEvent("a", { keyCode: 229 })), "none");
  assert.equal(keyAction(keyEvent("ArrowDown", { keyCode: 229 })), "none");
  // 229 alone is enough; the other flags may stay clear.
  assert.equal(keyEvent("Enter", { keyCode: 229 }).nativeEvent.isComposing, false);
});

test("enter and escape are swallowed while composing", () => {
  assert.equal(keyAction(keyEvent("Enter"), true), "none");
  assert.equal(keyAction(keyEvent("Escape"), true), "none");
  assert.equal(keyAction(keyEvent("Enter", { keyCode: 229 })), "none");
  assert.equal(keyAction(keyEvent("Escape", { keyCode: 229 })), "none");
  assert.equal(keyAction(keyEvent("Enter", { isComposing: true })), "none");
  assert.equal(keyAction(keyEvent("Escape", { isComposing: true })), "none");
  // Once composition ends the same keys work again.
  assert.equal(keyAction(keyEvent("Enter")), "run");
  assert.equal(keyAction(keyEvent("Escape")), "escape");
});

test("either composition flag is enough", () => {
  assert.equal(isComposing(keyEvent("Enter", { isComposing: true }), false), true);
  assert.equal(isComposing(keyEvent("Enter", { isComposing: false }), true), true);
  assert.equal(isComposing(keyEvent("Enter", { keyCode: 229, isComposing: true }), false), true);
  assert.equal(
    isComposing(keyEvent("Enter", { keyCode: 229, isComposing: true }), true),
    true,
  );
  assert.equal(isComposing(keyEvent("Enter", { keyCode: 13, isComposing: false }), false), false);
});

test("an empty list keeps the selection at zero", () => {
  assert.equal(nextIndex(0, 1, 0), 0);
  assert.equal(nextIndex(0, -1, 0), 0);
  assert.equal(nextIndex(5, 1, 0), 0);
  assert.equal(nextIndex(0, 1, -1), 0);
  assert.equal(nextIndex(0, -1, -3), 0);
});

test("a single entry stays selected in both directions", () => {
  assert.equal(nextIndex(0, 1, 1), 0);
  assert.equal(nextIndex(0, -1, 1), 0);
  assert.equal(nextIndex(0, 7, 1), 0);
});

test("deltas larger than the list wrap around", () => {
  assert.equal(nextIndex(0, 3, 3), 0);
  assert.equal(nextIndex(0, 4, 3), 1);
  assert.equal(nextIndex(0, -3, 3), 0);
  assert.equal(nextIndex(0, -2, 3), 1);
  assert.equal(nextIndex(2, -3, 3), 2);
  assert.equal(nextIndex(2, 5, 3), 1);
  assert.equal(nextIndex(0, 0, 3), 0);
});

test("an out of range current index is brought back into the list", () => {
  assert.equal(nextIndex(7, 1, 3), 2);
  assert.equal(nextIndex(5, 1, 3), 0);
  assert.equal(nextIndex(4, -1, 3), 0);
  assert.equal(nextIndex(-1, 1, 3), 0);
  assert.equal(nextIndex(3, -1, 3), 2);
  // Held arrow keys repeat, so the same step is applied many times.
  let index = 0;
  for (let step = 0; step < 10; step += 1) index = nextIndex(index, 1, 4);
  assert.equal(index, 2);
  index = 0;
  for (let step = 0; step < 10; step += 1) index = nextIndex(index, -1, 4);
  assert.equal(index, 2);
});

test("keys that do not navigate the launcher are ignored", () => {
  for (const key of ["a", "Z", "0", " ", "Space", "Tab", "Shift", "Meta", "Control", "Alt"]) {
    assert.equal(keyAction(keyEvent(key)), "none", key);
  }
  assert.equal(keyAction(keyEvent("ArrowLeft")), "none");
  assert.equal(keyAction(keyEvent("ArrowRight")), "none");
  assert.equal(keyAction(keyEvent("Enter", { keyCode: 229 })), "none");
  assert.equal(keyAction(keyEvent("")), "none");
  // The second argument defaults to "not composing".
  assert.equal(keyAction(keyEvent("ArrowUp")), "move-up");
});

test("escape clears search query first in clear-or-back mode", () => {
  assert.equal(
    resolveEscapeAction({
      behavior: "clear-or-back",
      hasQuery: true,
      hasQuickLinkTarget: false,
      mode: "root",
      pluginDepth: 0,
    }),
    "clear-query",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "clear-or-back",
      hasQuery: false,
      hasQuickLinkTarget: false,
      mode: "root",
      pluginDepth: 0,
    }),
    "hide-window",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "clear-or-back",
      hasQuery: true,
      hasQuickLinkTarget: false,
      mode: "clipboard",
      pluginDepth: 0,
    }),
    "clear-query",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "clear-or-back",
      hasQuery: false,
      hasQuickLinkTarget: false,
      mode: "clipboard",
      pluginDepth: 0,
    }),
    "close-subview",
  );
});

test("escape supports navigate-back and close-window modes", () => {
  assert.equal(
    resolveEscapeAction({
      behavior: "navigate-back",
      hasQuery: true,
      hasQuickLinkTarget: false,
      mode: "root",
      pluginDepth: 0,
    }),
    "hide-window",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "navigate-back",
      hasQuery: true,
      hasQuickLinkTarget: false,
      mode: "files",
      pluginDepth: 0,
    }),
    "close-subview",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "close-window",
      hasQuery: true,
      hasQuickLinkTarget: false,
      mode: "clipboard",
      pluginDepth: 0,
    }),
    "hide-window",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "close-window",
      hasQuery: false,
      hasQuickLinkTarget: false,
      mode: "plugin",
      pluginDepth: 2,
    }),
    "plugin-close",
  );
  assert.equal(
    resolveEscapeAction({
      behavior: "clear-or-back",
      hasQuery: true,
      hasQuickLinkTarget: true,
      mode: "root",
      pluginDepth: 0,
    }),
    "cancel-quick-link",
  );
});

test("every subview (including store) returns to root on Escape instead of hiding the panel", () => {
  assert.ok(SUBVIEWS.includes("store"));
  for (const mode of SUBVIEWS) {
    assert.equal(
      resolveEscapeAction({
        behavior: "clear-or-back",
        hasQuery: true,
        hasQuickLinkTarget: false,
        mode,
        pluginDepth: 0,
      }),
      "clear-query",
      `${mode}: clear-or-back with query should clear query first`,
    );
    assert.equal(
      resolveEscapeAction({
        behavior: "clear-or-back",
        hasQuery: false,
        hasQuickLinkTarget: false,
        mode,
        pluginDepth: 0,
      }),
      "close-subview",
      `${mode}: clear-or-back without query must close subview, never hide window`,
    );
    assert.equal(
      resolveEscapeAction({
        behavior: "navigate-back",
        hasQuery: true,
        hasQuickLinkTarget: false,
        mode,
        pluginDepth: 0,
      }),
      "close-subview",
      `${mode}: navigate-back must close subview directly`,
    );
  }
});

test("empty-query Backspace navigates back from every subview and plugin view", () => {
  for (const mode of SUBVIEWS) {
    assert.equal(
      resolveEmptyBackspaceAction({
        mode,
        hasQuery: false,
        pluginDepth: 0,
        inOtherEditable: false,
      }),
      "close-subview",
      `${mode}: empty Backspace must return to root`,
    );
    assert.equal(
      resolveEmptyBackspaceAction({
        mode,
        hasQuery: true,
        pluginDepth: 0,
        inOtherEditable: false,
      }),
      "none",
      `${mode}: Backspace with non-empty query edits search text`,
    );
    assert.equal(
      resolveEmptyBackspaceAction({
        mode,
        hasQuery: false,
        pluginDepth: 0,
        inOtherEditable: true,
      }),
      "none",
      `${mode}: Backspace inside an inner form field must not exit subview`,
    );
  }
  assert.equal(
    resolveEmptyBackspaceAction({
      mode: "plugin",
      hasQuery: false,
      pluginDepth: 2,
      inOtherEditable: false,
    }),
    "plugin-pop",
  );
  assert.equal(
    resolveEmptyBackspaceAction({
      mode: "plugin",
      hasQuery: false,
      pluginDepth: 1,
      inOtherEditable: false,
    }),
    "plugin-back",
  );
  assert.equal(
    resolveEmptyBackspaceAction({
      mode: "root",
      hasQuery: false,
      pluginDepth: 0,
      inOtherEditable: false,
    }),
    "none",
  );
});
