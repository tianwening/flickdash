import assert from "node:assert/strict";
import test from "node:test";

import { isTextEntryElement, shouldKeepAlive } from "./keepAlive.ts";

function element(tag, attributes = {}) {
  const node = { tagName: tag.toUpperCase(), ...attributes };
  return node;
}

test("the settings stay on screen when the focus goes away", () => {
  // A path has to be copied from another app while the settings are open.
  assert.equal(shouldKeepAlive("settings", false), true);
});

test("a panel with a text field in it stays on screen", () => {
  // The search field of the launcher: a screenshot shortcut takes the
  // keyboard focus away, and the panel must not vanish with it.
  assert.equal(shouldKeepAlive("root", true), true);
});

test("a panel without text entry follows the normal rule", () => {
  assert.equal(shouldKeepAlive("root", false), false);
  assert.equal(shouldKeepAlive("clipboard", false), false);
});

test("text fields are told apart from buttons and boxes", () => {
  assert.equal(isTextEntryElement(element("input", { type: "text" })), true);
  assert.equal(isTextEntryElement(element("input", { type: "search" })), true);
  assert.equal(isTextEntryElement(element("textarea")), true);
  assert.equal(isTextEntryElement(element("input", { type: "button" })), false);
  assert.equal(isTextEntryElement(element("input", { type: "checkbox" })), false);
  assert.equal(isTextEntryElement(element("input", { type: "file" })), false);
  assert.equal(isTextEntryElement(element("div")), false);
  assert.equal(isTextEntryElement(null), false);
});

test("an editable element counts as text entry", () => {
  assert.equal(isTextEntryElement(element("div", { isContentEditable: true })), true);
});

