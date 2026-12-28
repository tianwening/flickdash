import assert from "node:assert/strict";
import test from "node:test";

import {
  confirmDialogKeyAction,
  otherConfirmFocus,
} from "../lib/confirmDialogKeys.ts";

test("confirm dialog Enter activates only the focused control", () => {
  assert.equal(
    confirmDialogKeyAction({ key: "Enter", active: "dismiss" }),
    "cancel",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "Enter", active: "primary" }),
    "confirm",
  );
  assert.equal(confirmDialogKeyAction({ key: "Enter", active: null }), "block");
  assert.equal(
    confirmDialogKeyAction({
      key: "Enter",
      active: "primary",
      modifierKey: true,
    }),
    "block",
  );
});

test("confirm dialog traps Tab and lets arrows switch between its two buttons", () => {
  assert.equal(
    confirmDialogKeyAction({ key: "Tab", active: "dismiss" }),
    "next",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "Tab", active: "primary", shiftKey: true }),
    "next",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "Tab", active: "primary" }),
    "previous",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "Tab", active: null }),
    "focus-dismiss",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "ArrowRight", active: "dismiss" }),
    "next",
  );
  assert.equal(
    confirmDialogKeyAction({ key: "ArrowLeft", active: "primary" }),
    "previous",
  );
  assert.equal(otherConfirmFocus("dismiss"), "primary");
  assert.equal(otherConfirmFocus("primary"), "dismiss");
});

test("confirm dialog Escape always cancels and unrelated keys pass through", () => {
  for (const active of [null, "dismiss", "primary"]) {
    assert.equal(
      confirmDialogKeyAction({ key: "Escape", active }),
      "cancel",
    );
  }
  assert.equal(
    confirmDialogKeyAction({ key: "k", active: "primary", modifierKey: true }),
    null,
  );
});
