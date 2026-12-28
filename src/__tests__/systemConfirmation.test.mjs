import assert from "node:assert/strict";
import test from "node:test";
import { presentSystemConfirmation } from "../launcher/systemConfirmation.ts";

const request = { ticket: 49, generation: 3, title: "builtin.system.restart.title" };

test("a hidden, stale or busy panel rejects a system action without dispatch", () => {
  const calls = [];
  let shown = 0;
  for (const generation of [0, 4, 3]) {
    presentSystemConfirmation(request, generation, () => {
      shown++;
      return false;
    }, (...args) => calls.push(args));
  }
  assert.equal(shown, 1);
  assert.deepEqual(calls, [[49, false], [49, false], [49, false]]);
});

test("only the first explicit answer to the visible system dialog is sent", () => {
  for (const approve of [false, true]) {
    let dialog;
    const calls = [];
    presentSystemConfirmation(request, 3, (callbacks) => {
      dialog = callbacks;
      return true;
    }, (...args) => calls.push(args));
    assert.deepEqual(calls, []);
    if (approve) dialog.onConfirm();
    else dialog.onCancel();
    dialog.onConfirm();
    dialog.onCancel();
    assert.deepEqual(calls, [[49, approve]]);
  }
});
