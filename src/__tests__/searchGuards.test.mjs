import assert from "node:assert/strict";
import test from "node:test";

import {
  acceptPluginRender,
  createIconEpoch,
  createOutbox,
  createSearchSequence,
  landSearchResponse,
  nextShownGeneration,
  panelVisible,
} from "../launcher/searchGuards.ts";

const rows = (...ids) => ids.map((id) => ({ id, title: id }));

// The state of a panel that is on screen: show 7, request 3 in flight.
const shown = (sequence, generation = 7) => ({ sequence, generation, visible: true });

test("the sequence number only goes up", () => {
  const sequence = createSearchSequence();
  assert.equal(sequence.current(), 0);
  assert.equal(sequence.next(), 1);
  assert.equal(sequence.next(), 2);
  assert.equal(sequence.current(), 2);
  // A fast burst of keystrokes still produces one number per keystroke.
  const numbers = Array.from({ length: 50 }, () => sequence.next());
  assert.deepEqual(numbers, numbers.slice().sort((left, right) => left - right));
  assert.equal(new Set(numbers).size, numbers.length);
});

test("typing a, ab, abc lets only the newest answer land", () => {
  const sequence = createSearchSequence();
  const state = () => ({
    sequence: sequence.current(),
    generation: 7,
    visible: true,
  });

  const answerA = {
    sequence: sequence.next(),
    generation: 7,
    ok: true,
    items: rows("app:a", "app:ab", "app:abc"),
  };
  const answerAb = {
    sequence: sequence.next(),
    generation: 7,
    ok: true,
    items: rows("app:ab", "app:abc"),
  };
  const answerAbc = {
    sequence: sequence.next(),
    generation: 7,
    ok: true,
    items: rows("app:abc"),
  };

  // The answers arrive in the wrong order, which is what a slow first search
  // does.
  const last = landSearchResponse(answerAbc, state());
  assert.equal(last.accept, true);
  assert.deepEqual(last.items?.map((row) => row.id), ["app:abc"]);

  const late = landSearchResponse(answerAb, state());
  assert.equal(late.accept, false);
  // A late answer does not settle the spinner either: it is not the request
  // that owns the spinner.
  assert.equal(late.settle, false);

  const veryLate = landSearchResponse(answerA, state());
  assert.equal(veryLate.accept, false);
  assert.equal(veryLate.settle, false);
});

test("a late empty result does not clear the rows of the newest query", () => {
  const sequence = createSearchSequence();
  const first = { sequence: sequence.next(), generation: 3, ok: true, items: [] };
  const second = { sequence: sequence.next(), generation: 3, ok: true, items: rows("app:x") };
  const state = shown(sequence.current(), 3);

  assert.equal(landSearchResponse(second, state).accept, true);
  const late = landSearchResponse(first, state);
  assert.equal(late.accept, false);
  assert.equal(late.items, undefined);
});

test("a failed request never replaces the results that are on screen", () => {
  const sequence = createSearchSequence();
  const failing = {
    sequence: sequence.next(),
    generation: 7,
    ok: false,
    error: "index is rebuilding",
  };
  const landing = landSearchResponse(failing, shown(sequence.current()));
  assert.equal(landing.accept, false);
  assert.equal(landing.settle, true);
  assert.equal(landing.items, undefined);
  // The error text travels on, so the footer can show it.
  assert.equal(landing.error, "index is rebuilding");
});

test("a late failure of an older request is not reported at all", () => {
  const sequence = createSearchSequence();
  const old = { sequence: sequence.next(), generation: 7, ok: false, error: "old boom" };
  sequence.next();
  const landing = landSearchResponse(old, shown(sequence.current()));
  assert.deepEqual(landing, { accept: false, settle: false });
});

test("an answer that arrives while the panel is hidden does not land", () => {
  const sequence = createSearchSequence();
  const answer = {
    sequence: sequence.next(),
    generation: 7,
    ok: true,
    items: rows("app:hidden"),
  };
  const hidden = { sequence: sequence.current(), generation: 7, visible: false };
  const landing = landSearchResponse(answer, hidden);
  assert.equal(landing.accept, false);
  assert.equal(landing.settle, true);
  assert.equal(landing.items, undefined);
});

test("an answer of an older show does not paint itself into the next one", () => {
  const sequence = createSearchSequence();
  const answer = {
    sequence: sequence.next(),
    generation: 7,
    ok: true,
    items: rows("app:stale"),
  };
  // The same request number, but the panel was hidden and shown again.
  const landing = landSearchResponse(answer, shown(sequence.current(), 8));
  assert.equal(landing.accept, false);
  assert.equal(landing.settle, true);
});

test("the visibility of the document is the fallback before any event", () => {
  // No show or hide arrived yet: a page that runs outside of the window
  // still has to work.
  assert.equal(panelVisible({ signaled: false, visible: false, documentVisible: true }), true);
  assert.equal(panelVisible({ signaled: false, visible: false, documentVisible: false }), false);
  // Once an event arrived it is the authority, in both directions.
  assert.equal(panelVisible({ signaled: true, visible: true, documentVisible: false }), true);
  assert.equal(panelVisible({ signaled: true, visible: false, documentVisible: true }), false);
});

test("a show number is handled once, whichever path brings it first", () => {
  // The event arrives first, the catch-up query repeats it.
  assert.equal(nextShownGeneration(0, 4), 4);
  assert.equal(nextShownGeneration(4, 4), null);
  // The catch-up query arrives first, the event repeats it.
  assert.equal(nextShownGeneration(0, 9), 9);
  assert.equal(nextShownGeneration(9, 9), null);
  // An older number is ignored, a newer one is handled.
  assert.equal(nextShownGeneration(9, 3), null);
  assert.equal(nextShownGeneration(9, 10), 10);
  assert.equal(nextShownGeneration(10, 0), null);
  assert.equal(nextShownGeneration(0, 1), 1);
});

test("a tree of another session, of a retired session or of a hidden panel is dropped", () => {
  const base = { sessionId: "s1", currentSessionId: "s1", retired: [], visible: true };
  assert.equal(acceptPluginRender(base), true);
  assert.equal(acceptPluginRender({ ...base, currentSessionId: null }), true);
  assert.equal(acceptPluginRender({ ...base, currentSessionId: "s2" }), false);
  assert.equal(acceptPluginRender({ ...base, retired: ["s1"] }), false);
  assert.equal(acceptPluginRender({ ...base, visible: false }), false);
  // A new session is accepted as soon as it becomes the one on screen.
  assert.equal(
    acceptPluginRender({ sessionId: "s2", currentSessionId: null, retired: ["s1"], visible: true }),
    true,
  );
});

test("an icon of an older epoch never lands, the id may be asked again", () => {
  const epoch = createIconEpoch();
  assert.equal(epoch.epoch(), 0);
  assert.equal(epoch.request("app:one"), true);
  // The same id is not asked twice in one epoch.
  assert.equal(epoch.request("app:one"), false);
  const first = epoch.epoch();

  // A rescan invalidates the cache of the backend.
  assert.equal(epoch.bump(), 1);
  assert.equal(epoch.request("app:one"), true);

  // The answer of the old request arrives now: it is late and is dropped.
  assert.equal(epoch.accept("app:one", first, "data:image/png;base64,OLD"), null);
  // The answer of the new request lands.
  assert.equal(
    epoch.accept("app:one", epoch.epoch(), "data:image/png;base64,NEW"),
    "data:image/png;base64,NEW",
  );
});

test("an icon request that came back empty may be asked again", () => {
  const epoch = createIconEpoch();
  assert.equal(epoch.request("app:two"), true);
  // The backend woke the waiter with no value because its cache was dropped.
  assert.equal(epoch.accept("app:two", epoch.epoch(), null), null);
  // The mark is kept until the epoch moves, so one request per epoch.
  assert.equal(epoch.request("app:two"), false);
  epoch.bump();
  assert.equal(epoch.request("app:two"), true);
});

test("releasing a mark lets the same id be asked again in the same epoch", () => {
  const epoch = createIconEpoch();
  assert.equal(epoch.request("app:three"), true);
  epoch.release("app:three", epoch.epoch());
  assert.equal(epoch.request("app:three"), true);
  // Releasing a mark of another epoch does not touch the current one.
  epoch.bump();
  assert.equal(epoch.request("app:three"), true);
  epoch.release("app:three", 0);
  assert.equal(epoch.request("app:three"), false);
});

test("an unknown id has no icon to accept", () => {
  const epoch = createIconEpoch();
  assert.equal(epoch.accept("app:never-requested", epoch.epoch(), "data:image/png;base64,X"), null);
});

test("the outbox keeps one plugin search in flight and sends the newest text", () => {
  const outbox = createOutbox();
  assert.equal(outbox.pending(), false);
  assert.equal(outbox.submit("a"), "a");
  assert.equal(outbox.pending(), true);
  // While the first dispatch runs, the newer values overtake each other.
  assert.equal(outbox.submit("ab"), null);
  assert.equal(outbox.submit("abc"), null);
  // Only the newest one is sent when the dispatch settles.
  assert.equal(outbox.settle(), "abc");
  // Still busy: the value that was just returned has to be dispatched first.
  assert.equal(outbox.pending(), true);
  // Nothing was typed in between, so the outbox is idle again.
  assert.equal(outbox.settle(), null);
  assert.equal(outbox.pending(), false);
  assert.equal(outbox.submit("abcd"), "abcd");
  // A second dispatch that settles while nothing waits does the same.
  assert.equal(outbox.settle(), null);
  assert.equal(outbox.pending(), false);
});

test("the outbox does not lose the empty query", () => {
  const outbox = createOutbox();
  assert.equal(outbox.submit("note"), "note");
  // An empty string is a value like any other: `waiting !== null` is what
  // decides, not truthiness.
  assert.equal(outbox.submit(""), null);
  assert.equal(outbox.settle(), "");
});

test("dropping the outbox forgets the text of a session that ended", () => {
  const outbox = createOutbox();
  assert.equal(outbox.submit("first"), "first");
  assert.equal(outbox.submit("second"), null);
  // The session ended while the dispatch was on its way.
  outbox.drop();
  assert.equal(outbox.pending(), false);
  assert.equal(outbox.settle(), null);
  // The next session starts with a clean outbox.
  assert.equal(outbox.submit("next"), "next");
});
