import assert from "node:assert/strict";
import test from "node:test";

import { READY_ATTEMPTS, cancelProbe, inputIsReady, startProbe, stepProbe } from "../launcher/ready.ts";

const focused = {
  present: true,
  disabled: false,
  readOnly: false,
  detached: false,
  documentFocused: true,
  activeElement: true,
};

test("every fact is required before the panel counts as ready", () => {
  assert.equal(inputIsReady(focused), true);
  for (const key of Object.keys(focused)) {
    const broken = { ...focused, [key]: key === "present" ? false : !focused[key] };
    assert.equal(inputIsReady(broken), false, key);
  }
  // A missing element makes the other facts meaningless.
  assert.equal(
    inputIsReady({
      present: false,
      disabled: false,
      readOnly: false,
      detached: false,
      documentFocused: true,
      activeElement: true,
    }),
    false,
  );
});

test("the probe reports the show it belongs to and only once", () => {
  const probe = startProbe(7);
  assert.equal(probe.generation, 7);
  assert.equal(probe.finished, false);

  const still = stepProbe(probe, { ...focused, activeElement: false });
  assert.equal(still.report, null);
  assert.equal(still.next.attempts, READY_ATTEMPTS - 1);

  const ready = stepProbe(still.next, focused);
  assert.equal(ready.report, true);
  assert.equal(ready.next.finished, true);

  // The focus listener and the frame loop both fire after the report.
  assert.equal(stepProbe(ready.next, focused).report, null);
  assert.equal(cancelProbe(ready.next).report, null);
});

test("the probe gives up after its frame budget", () => {
  let probe = startProbe(1, 3);
  const unfocused = { ...focused, documentFocused: false };
  let reports = [];
  for (let step = 0; step < 5; step += 1) {
    const next = stepProbe(probe, unfocused);
    probe = next.next;
    if (next.report !== null) reports.push(next.report);
  }
  // Three frames are spent, the fourth reports "never became usable".
  assert.deepEqual(reports, [false]);
  assert.equal(probe.finished, true);
  assert.equal(probe.attempts, 0);
  // Later steps do not report again.
  assert.equal(stepProbe(probe, unfocused).report, null);
  assert.equal(stepProbe(probe, focused).report, null);
});

test("a budget of zero reports on the first step", () => {
  const probe = startProbe(2, 0);
  const step = stepProbe(probe, { ...focused, activeElement: false });
  assert.equal(step.report, false);
  assert.equal(step.next.finished, true);
});

test("a hide cancels a probe that is still running and reports not ready", () => {
  const probe = startProbe(5);
  const cancelled = cancelProbe(probe);
  assert.equal(cancelled.report, false);
  assert.equal(cancelled.next.finished, true);
  assert.equal(cancelled.next.generation, 5);
  // A second cancel does not report twice.
  assert.equal(cancelProbe(cancelled.next).report, null);
});
