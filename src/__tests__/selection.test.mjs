import assert from "node:assert/strict";
import test from "node:test";

import {
  createActivationGuard,
  resolvePluginActivation,
  resolvePointerActivation,
  resolveRootActivation,
} from "../launcher/selection.ts";

// Two different result rows for the same data set: a compact row and a row
// with more decoration. The view may not change what is executed.
const compactRow = (id) => ({ id, title: id.toUpperCase(), badge: null });
const decoratedRow = (id) => ({
  id,
  title: id.toUpperCase(),
  badge: "app",
  icon: "data:image/png;base64,...",
});

test("the selected command does not depend on the row that is drawn", () => {
  const ids = ["app:one", "app:two", "app:three"];
  const compact = ids.map(compactRow);
  const decorated = ids.map(decoratedRow);
  const state = {
    selected: 1,
    query: "two",
    resultsQuery: "two",
    searching: false,
  };
  assert.equal(
    resolveRootActivation({ ...state, results: compact })?.id,
    resolveRootActivation({ ...state, results: decorated })?.id,
  );
  assert.equal(resolveRootActivation({ ...state, results: decorated })?.id, "app:two");
});

test("a result of an older query is never executed", () => {
  const results = [compactRow("app:one")];
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: false,
    })?.id,
    "app:one",
  );
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "on",
      resultsQuery: "one",
      searching: false,
    }),
    null,
  );
});

test("nothing is executed while a search is in flight", () => {
  assert.equal(
    resolveRootActivation({
      results: [compactRow("app:one")],
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: true,
    }),
    null,
  );
});

test("an empty result list cannot be activated", () => {
  assert.equal(
    resolveRootActivation({
      results: [],
      selected: 0,
      query: "",
      resultsQuery: "",
      searching: false,
    }),
    null,
  );
});

test("a second activation is ignored while the first one runs", () => {
  const guard = createActivationGuard();
  assert.equal(guard.start(), true);
  assert.equal(guard.active(), true);
  assert.equal(guard.start(), false);
  guard.finish();
  assert.equal(guard.start(), true);
});

// A clock the repeat window can be tested with, without waiting.
function fakeClock(start = 1000) {
  let time = start;
  return {
    now: () => time,
    advance: (ms) => {
      time += ms;
    },
  };
}

test("nothing is executed while the panel is hidden", () => {
  const results = [compactRow("app:one")];
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: false,
      visible: false,
    }),
    null,
  );
  assert.equal(
    resolvePluginActivation({ items: [{ id: "item" }], selected: 0, visible: false }),
    null,
  );
  assert.equal(
    resolvePointerActivation({ results, visible: false }, results[0]),
    null,
  );
  // Visible stays the default, so callers that do not track it keep working.
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: false,
    })?.id,
    "app:one",
  );
});

test("a snapshot that survived a hide is not executed after the next show", () => {
  const results = [compactRow("app:one")];
  // The panel was shown again (generation 2) but the search of that show has
  // not landed yet, so the rows still belong to show 1.
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: false,
      generation: 2,
      resultsGeneration: 1,
    }),
    null,
  );
  assert.equal(
    resolvePointerActivation({ results, generation: 2, resultsGeneration: 1 }, results[0]),
    null,
  );
  // Once the search of the new show landed, both may run again.
  assert.equal(
    resolveRootActivation({
      results,
      selected: 0,
      query: "one",
      resultsQuery: "one",
      searching: false,
      generation: 2,
      resultsGeneration: 2,
    })?.id,
    "app:one",
  );
  assert.equal(
    resolvePointerActivation({ results, generation: 2, resultsGeneration: 2 }, results[0])?.id,
    "app:one",
  );
});

test("a click runs a visible row even while the list is marked stale", () => {
  const results = [compactRow("app:one"), decoratedRow("app:two")];
  // The keyboard waits for the results of the text in the input field.
  assert.equal(
    resolveRootActivation({
      results,
      selected: 1,
      query: "tw",
      resultsQuery: "two",
      searching: false,
    }),
    null,
  );
  // The pointer aims at a row the user can see.
  assert.equal(
    resolvePointerActivation({ results, visible: true }, results[1])?.id,
    "app:two",
  );
});

test("a click on a row that a late answer replaced runs nothing", () => {
  const clicked = compactRow("app:gone");
  assert.equal(
    resolvePointerActivation({ results: [compactRow("app:one")], visible: true }, clicked),
    null,
  );
  assert.equal(resolvePointerActivation({ results: [], visible: true }, clicked), null);
});

test("enter twice runs the command once", () => {
  const clock = fakeClock();
  const guard = createActivationGuard({ now: clock.now, repeatWindowMs: 350 });
  assert.equal(guard.start("app:one", "3:7"), true);
  // Still running: a second enter, a click, a repeated key are all refused.
  assert.equal(guard.start("app:one", "3:7"), false);
  assert.equal(guard.active(), true);
  guard.finish();
  // The activation ended, the panel hides itself. The repeat that was already
  // on its way must not open the command again.
  assert.equal(guard.start("app:one", "3:7"), false);
  clock.advance(349);
  assert.equal(guard.start("app:one", "3:7"), false);
  // After the window the same command may be run again.
  clock.advance(2);
  assert.equal(guard.start("app:one", "3:7"), true);
  guard.finish();
});

test("the repeat window only guards the same row of the same result set", () => {
  const clock = fakeClock();
  const guard = createActivationGuard({ now: clock.now, repeatWindowMs: 350 });
  assert.equal(guard.start("app:one", "3:7"), true);
  guard.finish();
  // Another row of the same list.
  assert.equal(guard.start("app:two", "3:7"), true);
  guard.finish();
  // The same row, but the results changed: it is a different action.
  assert.equal(guard.start("app:one", "4:7"), true);
  guard.finish();
  // A new show of the same list.
  assert.equal(guard.start("app:one", "4:8"), true);
  guard.finish();
});

test("a plugin dispatch is guarded per tree, not per session", () => {
  const clock = fakeClock();
  const guard = createActivationGuard({ now: clock.now, repeatWindowMs: 350 });
  // The token is the tree on screen, so a double enter on the same row of the
  // same tree dispatches once.
  assert.equal(guard.start("handler:copy", 12), true);
  assert.equal(guard.start("handler:copy", 12), false);
  guard.finish();
  assert.equal(guard.start("handler:copy", 12), false);
  // The plugin pushed a new screen: the same action is a new activation.
  assert.equal(guard.start("handler:copy", 13), true);
  guard.finish();
  clock.advance(1000);
  assert.equal(guard.start("handler:copy", 13), true);
  guard.finish();
});
