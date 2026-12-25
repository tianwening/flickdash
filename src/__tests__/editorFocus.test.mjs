import assert from "node:assert/strict";
import test from "node:test";

import { isEditorOpen, openEditor, subscribeEditorFocus } from "../settings/editorFocus.ts";

test("no editor is open at first", () => {
  assert.equal(isEditorOpen(), false);
});

test("an open editor reports itself and closes again", () => {
  const close = openEditor();
  assert.equal(isEditorOpen(), true);
  close();
  assert.equal(isEditorOpen(), false);
});

test("closing an editor twice does not close another one", () => {
  const closeFirst = openEditor();
  const closeSecond = openEditor();
  closeFirst();
  closeFirst();
  assert.equal(isEditorOpen(), true);
  closeSecond();
  assert.equal(isEditorOpen(), false);
});

test("the listener hears every editor that opens", () => {
  let calls = 0;
  const unsubscribe = subscribeEditorFocus(() => {
    calls += 1;
  });
  const close = openEditor();
  close();
  unsubscribe();
  const closeAfter = openEditor();
  closeAfter();
  assert.equal(calls, 2);
  assert.equal(isEditorOpen(), false);
});
