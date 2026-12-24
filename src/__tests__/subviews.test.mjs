import assert from "node:assert/strict";
import test from "node:test";

import { acceptRows, isSubview, subviewKeyAction } from "../launcher/subviews.ts";

test("a subview is recognised by its mode name", () => {
  assert.ok(isSubview("clipboard"));
  assert.ok(isSubview("files"));
  assert.ok(isSubview("snippets"));
  assert.ok(isSubview("window-layout"));
  assert.ok(!isSubview("root"));
  assert.ok(!isSubview("plugin"));
  assert.ok(!isSubview("settings"));
});

test("only the newest search answer lands", () => {
  assert.ok(acceptRows(3, 3));
  assert.ok(acceptRows(3, 4));
  assert.ok(!acceptRows(3, 2));
  assert.ok(!acceptRows(3, NaN));
});

test("the clipboard shortcuts only exist on the clipboard page", () => {
  assert.equal(subviewKeyAction("clipboard", { key: "p", metaKey: true, ctrlKey: false }), "none");
  assert.equal(
    subviewKeyAction("clipboard", { key: "Backspace", metaKey: false, ctrlKey: true }),
    "remove",
  );
  assert.equal(subviewKeyAction("clipboard", { key: "p", metaKey: false, ctrlKey: false }), "none");
  assert.equal(subviewKeyAction("clipboard", { key: "x", metaKey: true, ctrlKey: false }), "none");
  assert.equal(subviewKeyAction("files", { key: "p", metaKey: true, ctrlKey: false }), "none");
});
