import assert from "node:assert/strict";
import test from "node:test";

import { isTextEntryTarget, nextContentRowId } from "../settings/contentNavigation.ts";

test("the first row is picked when nothing is selected yet", () => {
  assert.equal(nextContentRowId(["a", "b", "c"], null, 1), "a");
  assert.equal(nextContentRowId(["a", "b", "c"], null, -1), "c");
});

test("the arrows walk down and up the rows of the page", () => {
  assert.equal(nextContentRowId(["a", "b", "c"], "a", 1), "b");
  assert.equal(nextContentRowId(["a", "b", "c"], "c", -1), "b");
});

test("the list stops at its ends", () => {
  assert.equal(nextContentRowId(["a", "b", "c"], "c", 1), null);
  assert.equal(nextContentRowId(["a", "b", "c"], "a", -1), null);
});

test("a row that is gone falls back to the edge of the list", () => {
  assert.equal(nextContentRowId(["a", "b"], "gone", 1), "a");
  assert.equal(nextContentRowId(["a", "b"], "gone", -1), "b");
});

test("an empty page has no row to pick", () => {
  assert.equal(nextContentRowId([], null, 1), null);
  assert.equal(nextContentRowId([], "a", -1), null);
});

test("a text field keeps the keyboard for itself", () => {
  assert.equal(isTextEntryTarget(null), false);
  assert.equal(isTextEntryTarget({ tagName: "DIV" }), false);
  assert.equal(isTextEntryTarget({ tagName: "INPUT" }), true);
  assert.equal(isTextEntryTarget({ tagName: "TEXTAREA" }), true);
  assert.equal(isTextEntryTarget({ tagName: "SELECT" }), true);
  assert.equal(isTextEntryTarget({ tagName: "DIV", isContentEditable: true }), true);
});
