//! The whole lifecycle of the panel, modelled with the pure rules.
//!
//! The hook keeps a few numbers — the request sequence, the show number, the
//! request that produced the rows — and hands them to the rules on every
//! answer and on every activation. This file walks the same numbers through
//! a show, a burst of typing, a hide and a second show, and asserts what the
//! user ends up seeing and running.

import assert from "node:assert/strict";
import test from "node:test";

import {
  createSearchSequence,
  landSearchResponse,
  nextShownGeneration,
} from "../launcher/searchGuards.ts";
import { createActivationGuard, resolveRootActivation } from "../launcher/selection.ts";

const rows = (...ids) => ids.map((id) => ({ id, title: id }));

/** A stand-in for the state the hook holds in its refs and state. */
function panel() {
  return {
    sequence: createSearchSequence(),
    guard: createActivationGuard({ repeatWindowMs: 0 }),
    generation: 0,
    shownHandled: 0,
    visible: false,
    query: "",
    searching: false,
    results: [],
    resultsQuery: "",
    resultsMeta: { sequence: 0, generation: 0 },
    status: "",
    /** The answers that are still on their way, newest last. */
    inFlight: [],
  };
}

function show(state, generation) {
  const handled = nextShownGeneration(state.shownHandled, generation);
  if (handled === null) return false;
  state.shownHandled = handled;
  state.generation = handled;
  state.visible = true;
  // Whatever is in flight belongs to the previous show.
  state.resultsMeta = { sequence: state.sequence.current(), generation: 0 };
  state.results = [];
  state.resultsQuery = "";
  state.status = "";
  search(state, state.query);
  return true;
}

function hide(state) {
  state.visible = false;
  state.generation = 0;
  state.resultsMeta = { sequence: 0, generation: 0 };
  state.results = [];
  state.resultsQuery = "";
  state.searching = false;
  state.status = "";
}

function search(state, query) {
  state.query = query;
  state.searching = true;
  state.inFlight.push({
    sequence: state.sequence.next(),
    generation: state.generation,
    query,
  });
}

/** Delivers one answer; the caller decides which one arrives first. */
function deliver(state, answer, items, failure = null) {
  const landing = landSearchResponse(
    {
      sequence: answer.sequence,
      generation: answer.generation,
      ok: failure === null,
      items: failure === null ? items : undefined,
      error: failure ?? undefined,
    },
    { sequence: state.sequence.current(), generation: state.generation, visible: state.visible },
  );
  state.inFlight = state.inFlight.filter((entry) => entry !== answer);
  if (!landing.settle) return false;
  state.searching = false;
  if (!landing.accept) {
    if (landing.error !== undefined) state.status = landing.error;
    return false;
  }
  state.results = landing.items ?? [];
  state.resultsQuery = answer.query;
  state.resultsMeta = { sequence: answer.sequence, generation: answer.generation };
  state.status = "";
  return true;
}

function enter(state, selected = 0) {
  const result = resolveRootActivation({
    results: state.results,
    selected,
    query: state.query,
    resultsQuery: state.resultsQuery,
    searching: state.searching,
    visible: state.visible,
    generation: state.generation,
    resultsGeneration: state.resultsMeta.generation,
    via: "keyboard",
  });
  if (!result) return null;
  const token = `${state.resultsMeta.sequence}:${state.resultsMeta.generation}`;
  if (!state.guard.start(result.id, token)) return null;
  state.guard.finish();
  return result.id;
}

test("a burst of typing lands only the newest answer, whatever the order", () => {
  const state = panel();
  show(state, 1);
  const empty = state.inFlight.at(-1);
  deliver(state, empty, []);

  search(state, "a");
  search(state, "ab");
  search(state, "abc");
  const [first, second, third] = state.inFlight;

  // The backend answers the last one first and the first one last.
  assert.equal(deliver(state, third, rows("app:abc")), true);
  assert.deepEqual(state.results.map((row) => row.id), ["app:abc"]);
  assert.equal(deliver(state, second, rows("app:ab", "app:abc")), false);
  assert.equal(deliver(state, first, rows("app:a", "app:ab", "app:abc")), false);
  assert.deepEqual(state.results.map((row) => row.id), ["app:abc"]);
  assert.equal(state.resultsQuery, "abc");
  assert.equal(state.searching, false);
  assert.equal(state.status, "");
  assert.equal(enter(state), "app:abc");
});

test("a failure of an overtaken request does not touch the rows or the footer", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), []);

  search(state, "no");
  search(state, "notepad");
  const [slow, fast] = state.inFlight;

  assert.equal(deliver(state, fast, rows("app:notepad")), true);
  // The slow request fails after the good answer already landed.
  assert.equal(deliver(state, slow, [], "index is rebuilding"), false);
  assert.deepEqual(state.results.map((row) => row.id), ["app:notepad"]);
  assert.equal(state.status, "");
  assert.equal(state.searching, false);
});

test("a failure of the current request is reported and does not clear the rows", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), rows("app:notes"));

  search(state, "zz");
  assert.equal(deliver(state, state.inFlight.at(-1), [], "backend refused"), false);
  // The rows of the previous query stay, they are marked stale by the query
  // mismatch, and the footer shows why nothing new arrived.
  assert.deepEqual(state.results.map((row) => row.id), ["app:notes"]);
  assert.equal(state.status, "backend refused");
  assert.equal(state.searching, false);
  assert.equal(enter(state), null);
});

test("an answer that arrives after the hide does not paint the next show", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), []);
  search(state, "late");
  const pending = state.inFlight.at(-1);

  hide(state);
  // The panel is shown again before the answer arrives.
  show(state, 2);
  assert.equal(deliver(state, pending, rows("app:late")), false);
  assert.deepEqual(state.results, []);
  assert.equal(state.resultsQuery, "");

  // The search of the new show is the one that fills the panel.
  const fresh = state.inFlight.at(-1);
  assert.equal(fresh.generation, 2);
  assert.equal(deliver(state, fresh, rows("app:fresh")), true);
  assert.deepEqual(state.results.map((row) => row.id), ["app:fresh"]);
  assert.equal(enter(state), "app:fresh");
});

test("nothing runs between the show and the landing of its search", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), rows("app:notes"));

  hide(state);
  show(state, 2);
  // The rows of show 1 are gone, and even a row that is still in the state
  // cannot run: its show number is not the one on screen.
  assert.equal(state.results.length, 0);
  state.results = rows("app:survivor");
  state.resultsQuery = "";
  assert.equal(enter(state), null);

  deliver(state, state.inFlight.at(-1), rows("app:notes"));
  assert.equal(enter(state), "app:notes");
});

test("two shows with the same number are handled once", () => {
  const state = panel();
  // The event and the catch-up query both deliver show 3.
  assert.equal(show(state, 3), true);
  const requests = state.inFlight.length;
  assert.equal(show(state, 3), false);
  assert.equal(state.inFlight.length, requests);
  assert.equal(state.generation, 3);
  // A later show is a new one.
  assert.equal(show(state, 4), true);
  assert.equal(state.generation, 4);
});

test("enter pressed twice in a row runs the command once", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), rows("app:notes", "app:mail"));

  assert.equal(enter(state), "app:notes");
  // The command hid the panel; the second key was already on its way.
  hide(state);
  assert.equal(enter(state), null);
});

test("enter on a row that a newer answer replaced runs nothing", () => {
  const state = panel();
  show(state, 1);
  deliver(state, state.inFlight.at(-1), rows("app:notes"));
  search(state, "ma");
  // The rows of the first answer are still on screen while the search runs.
  assert.equal(enter(state), null);
  deliver(state, state.inFlight.at(-1), rows("app:mail"));
  assert.equal(enter(state), "app:mail");
});
