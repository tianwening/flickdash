import assert from "node:assert/strict";
import test from "node:test";

import {
  TOAST_LIMIT,
  TOAST_TIMEOUT,
  createToastQueue,
  dismissToast,
  pushToast,
  toastDuration,
} from "../launcher/toasts.ts";

const message = (title, style = "info") => ({ style, title, message: "" });

test("the queue keeps the order and the ids", () => {
  const first = pushToast([], message("one"), 1);
  assert.deepEqual(first.toasts.map((toast) => toast.id), [1]);
  const second = pushToast(first.toasts, message("two"), 2);
  assert.deepEqual(second.toasts.map((toast) => toast.title), ["one", "two"]);
  assert.deepEqual(second.dropped, []);
});

test("the oldest message leaves when the limit is reached", () => {
  let toasts = [];
  const dropped = [];
  for (let id = 1; id <= TOAST_LIMIT + 2; id += 1) {
    const queued = pushToast(toasts, message(`message ${id}`), id);
    toasts = queued.toasts;
    dropped.push(...queued.dropped);
  }
  assert.equal(toasts.length, TOAST_LIMIT);
  assert.deepEqual(
    toasts.map((toast) => toast.title),
    ["message 3", "message 4", "message 5"],
  );
  // The caller cancels the timers of exactly the messages that left.
  assert.deepEqual(dropped, [1, 2]);
});

test("a limit of one always shows the newest message", () => {
  const first = pushToast([], message("old"), 1, 1);
  const second = pushToast(first.toasts, message("new"), 2, 1);
  assert.deepEqual(second.toasts.map((toast) => toast.title), ["new"]);
  assert.deepEqual(second.dropped, [1]);
});

test("a limit of zero keeps nothing but still reports the drop", () => {
  const queued = pushToast([], message("gone"), 7, 0);
  assert.deepEqual(queued.toasts, []);
  assert.deepEqual(queued.dropped, [7]);
});

test("the payload is copied, not referenced", () => {
  const payload = message("mutable");
  const queued = pushToast([], payload, 1);
  payload.title = "changed after the fact";
  assert.equal(queued.toasts[0].title, "mutable");
});

test("dismissing removes one message and leaves the rest alone", () => {
  let toasts = [];
  for (let id = 1; id <= 3; id += 1) toasts = pushToast(toasts, message(`m${id}`), id).toasts;
  assert.deepEqual(dismissToast(toasts, 2).map((toast) => toast.id), [1, 3]);
  // A timer of a message that already left changes nothing.
  assert.deepEqual(dismissToast(toasts, 99).map((toast) => toast.id), [1, 2, 3]);
  assert.deepEqual(dismissToast([], 1), []);
});

test("the timeout does not fire for a message that was pushed out", () => {
  const queue = createToastQueue({ timeoutMs: 50 });
  const ids = [];
  for (let step = 0; step < TOAST_LIMIT + 1; step += 1) ids.push(queue.nextId());
  // The first message was pushed out of the queue by the last one.
  queue.prune([ids[0]]);
  assert.deepEqual(queue.pending(), ids.slice(1));
  queue.forget(ids[1]);
  assert.deepEqual(queue.pending(), ids.slice(2));
  // Forgetting an unknown id changes nothing.
  queue.forget(9999);
  assert.deepEqual(queue.pending(), ids.slice(2));
});

test("clearing the queue cancels every timer that is still armed", () => {
  const queue = createToastQueue();
  const ids = [queue.nextId(), queue.nextId(), queue.nextId()];
  assert.deepEqual(queue.pending(), ids);
  assert.deepEqual(queue.clear(), ids);
  assert.deepEqual(queue.pending(), []);
  // A second clear has nothing left to cancel.
  assert.deepEqual(queue.clear(), []);
  // The id counter keeps going, so a message of a later show never shares the
  // id of a message that is still on screen.
  assert.equal(queue.nextId(), ids[2] + 1);
});

test("the defaults are the ones the panel uses", () => {
  const queue = createToastQueue();
  assert.equal(queue.limit, TOAST_LIMIT);
  assert.equal(queue.timeoutMs, TOAST_TIMEOUT);
  assert.ok(TOAST_LIMIT >= 1 && TOAST_LIMIT <= 5);
  assert.ok(TOAST_TIMEOUT >= 1000);
});

test("errors stay visible longer than routine notifications", () => {
  assert.equal(toastDuration("success"), TOAST_TIMEOUT);
  assert.equal(toastDuration("error"), TOAST_TIMEOUT * 2);
});
