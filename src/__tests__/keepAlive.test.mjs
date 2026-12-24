import assert from "node:assert/strict";
import test from "node:test";

import { isTextEntryElement, shouldKeepAlive } from "../launcher/keepAlive.ts";

function element(tag, attributes = {}) {
  const node = { tagName: tag.toUpperCase(), ...attributes };
  return node;
}

test("the settings also dismiss when the focus goes away", () => {
  assert.equal(shouldKeepAlive("settings", false), false);
  assert.equal(shouldKeepAlive("settings", true), false);
});

test("the launcher palette dismisses on focus loss even when its search field is focused", () => {
  assert.equal(shouldKeepAlive("root", true), false);
  assert.equal(shouldKeepAlive("clipboard", true), false);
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

