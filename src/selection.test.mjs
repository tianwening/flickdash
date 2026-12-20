import assert from "node:assert/strict";
import test from "node:test";

import { createActivationGuard, resolveRootActivation } from "./selection.ts";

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
