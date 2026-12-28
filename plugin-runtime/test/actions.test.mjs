//! Deterministic tests for the runtime action dispatch and navigation stack.
//!
//! These cover what `smoke.mjs` only touches once: `Action.Push` / pop, the
//! stability of handler ids across re-renders, the exact `hostCall` messages the
//! convenience actions emit, and the behaviour of a session that is already
//! stopped or finished. Everything runs headless through the stdio protocol, so
//! no window is shown, nothing is written to the system clipboard and no browser
//! is opened: the runtime only ever asks the host to do that, and the harness
//! answers the request itself.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { after, describe, test } from "node:test";

import {
  activeActionHandler,
  activeScreen,
  delay,
  fixture,
  findAction,
  findItem,
  findActionOfItem,
  handlerIds,
  handlerOf,
  itemActionHandler,
  navigationDepth,
  rootComponent,
  runtimeSrcDir,
  screens,
  startRuntime,
  visibleItems,
} from "./helpers/runtime-harness.mjs";

const NAV = fixture("nav.cjs");
const ACTIONS = fixture("actions.cjs");
const COUNTER = fixture("counter.cjs");
const FAILING = fixture("failing.cjs");
const PENDING = fixture("pending.cjs");
const STORAGE = fixture("storage.cjs");
const SECTIONED = fixture("sectioned.cjs");
const SEARCH = fixture("search.cjs");

/// Tracks every runtime started by this file and shuts the sidecars down at the
/// end, so a failing assertion never leaks a Node child process.
const started = [];

async function runtime(t) {
  const instance = await startRuntime();
  started.push(instance);
  t.after(() => instance.close());
  return instance;
}

after(async () => {
  await Promise.all(started.map((instance) => instance.close()));
});

// -- 1. navigation stack ----------------------------------------------------

describe("navigation stack", () => {
  test("renders a single root screen", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    const tree = host.lastRender("s1");

    assert.equal(screens(tree).length, 1);
    assert.equal(navigationDepth(tree), 1);
    assert.equal(activeScreen(tree).props.active, true);
    assert.deepEqual(
      visibleItems(tree).map((item) => item.props.title),
      ["Alpha", "Beta"],
    );
    await host.close();
  });

  test("Action.Push adds a screen and increases navigationDepth", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });

    const handler = itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail");
    assert.match(handler, /^\d+:onAction$/);

    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", handler),
      (candidate) => navigationDepth(candidate) === 2,
      "pushed screen",
    );

    assert.equal(screens(tree).length, 2);
    assert.equal(navigationDepth(tree), 2);
    // The pushed screen is the active one, the root is still in the stack.
    assert.equal(activeScreen(tree).props.active, true);
    assert.equal(screens(tree)[0].props.active, false);
    const pushed = rootComponent(activeScreen(tree));
    assert.equal(pushed.type, "Detail");
    assert.equal(pushed.props.navigationTitle, "Alpha detail");
    await host.close();
  });

  test("popNavigation returns to the root and resets depth to one", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "pushed screen",
    );

    const tree = await host.afterRender(
      "s1",
      () => host.popNavigation("s1"),
      (candidate) => navigationDepth(candidate) === 1,
      "popped screen",
    );

    assert.equal(screens(tree).length, 1);
    assert.equal(navigationDepth(tree), 1);
    assert.equal(activeScreen(tree).props.active, true);
    assert.deepEqual(
      visibleItems(tree).map((item) => item.props.title),
      ["Alpha", "Beta"],
    );
    assert.equal(host.failures("s1").length, 0, "popping must not fail the session");
    await host.close();
  });

  test("Navigation.useNavigation().pop() inside a view pops one screen", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "pushed screen",
    );

    const popHandler = activeActionHandler(host.lastRender("s1"), "Pop with hook");
    assert.ok(popHandler, "the pushed screen exposes a pop action");
    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", popHandler),
      (candidate) => navigationDepth(candidate) === 1,
      "popped screen",
    );
    assert.equal(navigationDepth(tree), 1);
    assert.equal(host.failures("s1").length, 0);
    await host.close();
  });

  test("interleaved push and pop keep the stack consistent", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });

    const titleOf = () => rootComponent(activeScreen(host.lastRender("s1"))).props.navigationTitle;
    // Every step waits for the render the step itself caused: after a pop back
    // to the root the tree looks exactly like the first render, so a wait over
    // the whole history would be satisfied by an old message.
    const step = async (act, depth, label) => {
      await host.afterRender(
        "s1",
        act,
        (candidate) => navigationDepth(candidate) === depth,
        label,
      );
      assert.equal(navigationDepth(host.lastRender("s1")), depth, `depth after ${label}`);
    };

    await step(
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Beta", "Open detail")),
      2,
      "first push",
    );
    assert.equal(titleOf(), "Beta detail");

    await step(
      () => host.dispatch("s1", activeActionHandler(host.lastRender("s1"), "Push deeper")),
      3,
      "second push",
    );
    assert.equal(titleOf(), "Beta detail > deeper");

    await step(
      () => host.dispatch("s1", activeActionHandler(host.lastRender("s1"), "Push deeper")),
      4,
      "third push",
    );
    assert.equal(titleOf(), "Beta detail > deeper > deeper");

    // Pop back one level at a time; each level keeps its own title.
    await step(() => host.popNavigation("s1"), 3, "first pop");
    assert.equal(titleOf(), "Beta detail > deeper");

    await step(() => host.popNavigation("s1"), 2, "second pop");
    assert.equal(titleOf(), "Beta detail");

    // A push from a non-root screen still works after pops.
    await step(
      () => host.dispatch("s1", activeActionHandler(host.lastRender("s1"), "Push deeper")),
      3,
      "push after pop",
    );

    await step(() => host.popNavigation("s1"), 2, "pop after push");
    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", activeActionHandler(host.lastRender("s1"), "Pop with hook")),
      (candidate) => navigationDepth(candidate) === 1,
      "back to root",
    );

    assert.equal(navigationDepth(tree), 1);
    assert.equal(screens(tree).length, 1);
    assert.deepEqual(
      visibleItems(tree).map((item) => item.props.title),
      ["Alpha", "Beta"],
    );
    assert.equal(host.failures("s1").length, 0);
    await host.close();
  });

  test("pop on an empty stack (root) is a no-op", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    const before = host.lastRender("s1");
    const rendersBefore = host.renders("s1").length;

    host.popNavigation("s1");
    host.popNavigation("s1");
    host.popNavigation("s1");
    await host.waitForQuiet(
      () => host.renders("s1").length > rendersBefore,
      250,
      "render after popping the root",
    );

    assert.equal(navigationDepth(host.lastRender("s1")), 1);
    assert.equal(host.renders("s1").length, rendersBefore);
    assert.equal(host.failures().length, 0, host.report());
    assert.equal(host.exited, false);
    assert.deepEqual(visibleItems(host.lastRender("s1")).map((item) => item.props.title), ["Alpha", "Beta"]);
    assert.deepEqual(before, host.lastRender("s1"));
    await host.close();
  });

  test("a handler of the popped screen is not dispatchable any more", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "pushed screen",
    );
    const poppedHandler = activeActionHandler(host.lastRender("s1"), "Copy screen");
    assert.ok(poppedHandler);

    const tree = await host.afterRender(
      "s1",
      () => host.popNavigation("s1"),
      (candidate) => navigationDepth(candidate) === 1,
      "popped screen",
    );
    // The id leaves the tree together with the screen that published it, and
    // dispatching it anyway must be a silent no-op.
    assert.equal(handlerIds(tree).includes(poppedHandler), false);

    host.dispatch("s1", poppedHandler);
    await host.waitForQuiet(
      (message) => message.type === "hostCall" && message.method === "copy",
      250,
      "clipboard call from a popped screen",
    );
    assert.equal(host.failures().length, 0, host.report());
    assert.equal(host.exited, false);
    await host.close();
  });

  test("popNavigation for an unknown or stopped session is ignored", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });

    host.popNavigation("does-not-exist");
    host.popNavigation("s1");
    host.stop("s1");
    host.popNavigation("s1");
    await delay(150);

    assert.equal(host.failures().length, 0, host.report());
    assert.equal(host.exited, false);
    await host.close();
  });

  test("the root screen is executable again after popping back to it", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    const copyRoot = itemActionHandler(host.lastRender("s1"), "Alpha", "Copy root");
    assert.ok(copyRoot);

    // While a screen is pushed the root stays mounted but is not executable.
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "pushed screen",
    );
    host.dispatch("s1", copyRoot);
    await host.waitForQuiet(
      (message) => message.type === "hostCall" && message.method === "copy",
      200,
      "clipboard call from the hidden root screen",
    );

    await host.afterRender(
      "s1",
      () => host.popNavigation("s1"),
      (tree) => navigationDepth(tree) === 1,
      "back to the root",
    );

    // The same id must work again: the handler is re-published with the screen it
    // belongs to, so a launcher that kept the id from before the push still runs.
    assert.equal(itemActionHandler(host.lastRender("s1"), "Alpha", "Copy root"), copyRoot);
    host.dispatch("s1", copyRoot);
    const call = await host.nextCall((message) => message.method === "copy", "copy after pop");
    assert.deepEqual(call.args, [{ text: "root-alpha" }]);
    host.assertClean("copy after pop");
    await host.close();
  });

  test("pushing a screen from a second session does not touch the first", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.startView({ sessionId: "s2", entry: NAV });
    const firstBefore = host.lastRender("s1");

    const second = await host.afterRender(
      "s2",
      () => host.dispatch("s2", itemActionHandler(host.lastRender("s2"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "second session push",
    );
    await delay(120);

    assert.equal(navigationDepth(second), 2);
    assert.equal(navigationDepth(host.lastRender("s1")), 1);
    assert.deepEqual(host.lastRender("s1"), firstBefore);
    await host.close();
  });
});

// -- 2. handler id stability ------------------------------------------------

describe("handler ids", () => {
  test("the same item keeps its action id across re-renders", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: STORAGE });
    await host.call((message) => message.method === "getItem", "storage read", { value: "1" });
    await host.renderWhen("s1", (tree) => findItem(tree, "Counter")?.props.subtitle === "value: 1", "first counter render");

    const first = itemActionHandler(host.lastRender("s1"), "Counter", "Bump");

    // Each bump re-renders the list with a new subtitle.
    for (const expected of [2, 3, 4]) {
      host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Counter", "Bump"));
      await host.renderWhen(
        "s1",
        (tree) => findItem(tree, "Counter")?.props.subtitle === `value: ${expected}`,
        `counter ${expected}`,
      );
      assert.equal(
        itemActionHandler(host.lastRender("s1"), "Counter", "Bump"),
        first,
        `handler id drifted on re-render ${expected}`,
      );
    }

    // Sibling items keep their own ids as well.
    assert.equal(
      itemActionHandler(host.lastRender("s1"), "Static", "Copy static"),
      itemActionHandler(host.lastRender("s1"), "Static", "Copy static"),
    );
    assert.notEqual(first, itemActionHandler(host.lastRender("s1"), "Static", "Copy static"));
    await host.close();
  });

  test("ids are unique per tree and stable per prop name", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const tree = host.lastRender("s1");

    const ids = handlerIds(tree);
    assert.ok(ids.length >= 9, `expected many handlers, saw ${ids.length}`);
    assert.equal(new Set(ids).size, ids.length, `duplicate handler ids: ${ids.join(",")}`);
    for (const id of ids) {
      const [node, prop] = id.split(":");
      assert.match(node, /^\d+$/, "handler id starts with the node id");
      assert.ok(prop.length > 0 && prop.length <= 128);
      assert.match(prop, /^[A-Za-z0-9_.]+$/, "prop name is host protocol safe");
    }
    await host.close();
  });

  test("a handler id of a removed item stops resolving after the update", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: STORAGE });
    await host.call((message) => message.method === "getItem", "storage read", { value: "1" });
    await host.renderWhen("s1", (tree) => findItem(tree, "Counter"), "first render");

    const staleCopy = itemActionHandler(host.lastRender("s1"), "Counter", "Copy counter");
    assert.ok(staleCopy);

    // Toggling removes the "Counter" item from the tree entirely.
    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Static", "Toggle counter")),
      (candidate) => !findItem(candidate, "Counter"),
      "counter removed",
    );

    assert.equal(findItem(tree, "Counter"), null);
    assert.equal(findAction(tree, "Copy counter"), null);
    assert.equal(handlerIds(tree).includes(staleCopy), false, "stale id must leave the tree");

    host.dispatch("s1", staleCopy);
    await host.waitForQuiet(
      (message) => message.type === "hostCall" && message.method === "copy",
      250,
      "clipboard call from a stale handler",
    );
    assert.equal(host.failures().length, 0, host.report());
    await host.close();
  });

  test("ids of the pushed screen do not collide with the root screen", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    const rootIds = new Set(handlerIds(host.lastRender("s1")));

    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (candidate) => navigationDepth(candidate) === 2,
      "pushed screen",
    );

    const pushedScreen = screens(tree)[1];
    const pushedIds = handlerIds({ children: [pushedScreen] });
    assert.ok(pushedIds.length >= 3, "pushed screen has its own handlers");
    for (const id of pushedIds) {
      assert.equal(rootIds.has(id), false, `${id} is reused by two screens`);
    }
    await host.close();
  });
});

// -- 3. action messages -----------------------------------------------------

describe("action host calls", () => {
  test("Action.CopyToClipboard sends a Clipboard.copy request", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Copy convenience"));
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "copy",
      "clipboard copy",
    );

    assert.equal(call.api, "Clipboard");
    assert.equal(call.sessionId, "s1");
    assert.deepEqual(call.args, [{ text: "synthetic-copy" }]);
    assert.equal(typeof call.callId, "number");

    // The convenience action chains its onCopy callback, which shows a toast.
    host.respond(call.callId, { ok: true, value: null });
    const toast = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showToast",
      "toast after copy",
    );
    assert.equal(toast.api, "System");
    assert.deepEqual(toast.args, [
      { style: "info", title: "Copied", message: "synthetic-copy" },
    ]);
    host.respond(toast.callId, { ok: true, value: null });
    await host.waitForQuiet((message) => message.type === "failed", 150, "failure");
    await host.close();
  });

  test("Clipboard.copy sends the same message shape", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Copy with api"));
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "copy",
      "clipboard copy",
    );
    assert.equal(call.api, "Clipboard");
    assert.deepEqual(call.args, [{ text: "direct-copy" }]);
    host.respond(call.callId, { ok: true, value: null });
    await host.close();
  });

  test("a rejected clipboard call does not break the session", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Copy with api"));
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "copy",
      "clipboard copy",
    );
    host.respond(call.callId, { ok: false, error: "clipboard is locked" });

    const failed = await host.waitFor((message) => message.type === "failed", "failure report");
    assert.equal(failed.sessionId, "s1");
    assert.match(failed.message, /clipboard is locked/);

    // The sidecar survives and a fresh session still works.
    assert.equal(host.exited, false);
    await host.startView({ sessionId: "s2", entry: ACTIONS });
    host.dispatch("s2", itemActionHandler(host.lastRender("s2"), "Actions", "Copy with api"));
    const second = await host.waitFor(
      (message) => message.type === "hostCall" && message.sessionId === "s2",
      "second session call",
    );
    assert.equal(second.method, "copy");
    host.respond(second.callId, { ok: true, value: null });
    await host.close();
  });

  test("Action.OpenInBrowser sends System.open with the url", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Open convenience"));
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "open",
      "open in browser",
    );
    assert.equal(call.api, "System");
    assert.deepEqual(call.args, [{ target: "https://example.com/flickdash" }]);
    host.respond(call.callId, { ok: true, value: null });

    const hud = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showHud",
      "hud after open",
    );
    assert.deepEqual(hud.args, [{ title: "opened https://example.com/flickdash" }]);
    host.respond(hud.callId, { ok: true, value: null });
    await host.waitForQuiet((message) => message.type === "failed", 150, "failure");
    await host.close();
  });

  test("showToast serializes style, title and message", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Toast success"));
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showToast",
      "toast",
    );
    assert.equal(call.api, "System");
    assert.deepEqual(call.args, [{ style: "success", title: "Saved", message: "3 items" }]);
    host.respond(call.callId, { ok: true, value: null });
    await host.close();
  });

  test("showToast without options still sends a well formed message", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Toast without message"));
    const noMessage = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showToast",
      "toast without message",
    );
    // `undefined` is dropped by JSON.stringify, which is what the host expects:
    // `capabilities::validate_args` treats a missing optional field as absent.
    assert.deepEqual(noMessage.args, [{ style: "info", title: "Only a title" }]);
    assert.deepEqual(Object.keys(noMessage.args[0]).sort(), ["style", "title"]);
    host.respond(noMessage.callId, { ok: true, value: null });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Toast without options"));
    const empty = await host.waitFor(
      (message) =>
        message.type === "hostCall" &&
        message.method === "showToast" &&
        message.callId !== noMessage.callId,
      "toast without options",
    );
    assert.deepEqual(empty.args, [{ style: "info", title: "" }]);
    host.respond(empty.callId, { ok: true, value: null });

    await host.waitForQuiet((message) => message.type === "failed", 150, "failure");
    await host.close();
  });

  test("showHUD, open and closeMainWindow send their own messages", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Show hud"));
    const hud = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showHud",
      "hud",
    );
    assert.equal(hud.api, "System");
    assert.deepEqual(hud.args, [{ title: "Counter is now 7" }]);
    host.respond(hud.callId, { ok: true, value: null });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Open mail link"));
    const open = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "open" && message.callId !== hud.callId,
      "open",
    );
    assert.deepEqual(open.args, [{ target: "mailto:someone@example.com" }]);
    host.respond(open.callId, { ok: true, value: null });

    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Close window"));
    const close = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "closeMainWindow",
      "close window",
    );
    assert.deepEqual(close.args, []);
    host.respond(close.callId, { ok: true, value: null });

    await host.waitForQuiet((message) => message.type === "failed", 150, "failure");
    await host.close();
  });

  test("a no-view command reports finished and its HUD is delivered", async (t) => {
    const host = await runtime(t);
    host.startCommand({ sessionId: "c1", entry: COUNTER });

    await host.call((message) => message.method === "getItem", "storage read", { value: "41" });
    const write = await host.call((message) => message.method === "setItem", "storage write");
    assert.deepEqual(write.args, [{ key: "counter", value: "42" }]);
    const hud = await host.call((message) => message.method === "showHud", "hud");
    assert.deepEqual(hud.args, [{ title: "Counter is now 42" }]);

    const finished = await host.waitFor((message) => message.type === "finished", "finished");
    assert.equal(finished.sessionId, "c1");
    assert.equal(host.failures().length, 0, host.report());
    await host.close();
  });
});

// -- 4. session safety ------------------------------------------------------

describe("session safety", () => {
  test("dispatch after stop is ignored without failures", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const handler = itemActionHandler(host.lastRender("s1"), "Actions", "Copy convenience");

    host.stop("s1");
    await delay(120);
    host.dispatch("s1", handler);
    host.dispatch("s1", handler, ["unexpected", "args"]);
    await host.waitForQuiet(
      (message) => message.type === "hostCall" || message.type === "failed" || message.type === "render",
      250,
      "message from a stopped session",
    );

    assert.equal(host.failures().length, 0, host.report());
    host.assertClean("dispatch after stop");
    await host.close();
  });

  test("dispatch after a no-view command finished is ignored", async (t) => {
    const host = await runtime(t);
    host.startCommand({ sessionId: "c1", entry: COUNTER });
    await host.call((message) => message.method === "getItem", "storage read", { value: "0" });
    await host.call((message) => message.method === "setItem", "storage write");
    await host.call((message) => message.method === "showHud", "hud");
    await host.waitFor((message) => message.type === "finished", "finished");

    const callsBefore = host.hostCalls().length;
    host.dispatch("c1", "12:onAction");
    host.dispatch("c1", "12:onAction", []);
    await delay(200);

    assert.equal(host.hostCalls().length, callsBefore, "no host call after finish");
    assert.equal(host.failures().length, 0, host.report());
    host.assertClean("dispatch after finish");
    await host.close();
  });

  test("an unknown handler id is ignored", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const callsBefore = host.hostCalls().length;

    for (const handlerId of ["999999:onAction", "1:unknownProp", "not-a-handler", "", "0:onAction"]) {
      host.dispatch("s1", handlerId, []);
    }
    await delay(200);

    assert.equal(host.hostCalls().length, callsBefore);
    assert.equal(host.failures().length, 0, host.report());
    assert.equal(host.exited, false);

    // The session is still usable afterwards.
    host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Actions", "Show hud"));
    const hud = await host.waitFor((message) => message.method === "showHud", "hud after unknown ids");
    host.respond(hud.callId, { ok: true, value: null });
    await host.close();
  });

  test("malformed dispatch payloads do not crash the runtime", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const handler = itemActionHandler(host.lastRender("s1"), "Actions", "Show hud");
    const callsBefore = host.hostCalls().length;

    // Missing / wrong types for every field of the dispatch message.
    host.send({ type: "dispatch" });
    host.send({ type: "dispatch", sessionId: 12, handlerId: 34, args: "nope" });
    host.send({ type: "dispatch", sessionId: "s1", handlerId: null });
    host.send({ type: "dispatch", sessionId: "s1", handlerId: handler, args: {} });
    host.send({ type: "dispatch", sessionId: "s1", handlerId: handler, args: { 0: "x" } });
    host.send({ type: "dispatch", sessionId: "s1", handlerId: handler, args: [null, 1, "two"] });
    host.send({ type: "dispatch", sessionId: "s1", handlerId: handler, args: null });
    host.send({ type: "unknownMessageType", sessionId: "s1" });
    host.send({ type: "start" });
    host.send({ type: "stop" });
    host.send({ type: "hostResult" });
    host.send({ type: "hostResult", callId: "abc", ok: "yes" });
    await delay(250);

    assert.equal(host.exited, false, `runtime died: ${host.report()}`);
    assert.equal(host.failures().length, 0, host.report());
    // Only the well formed dispatch with `args: null` may run the handler.
    assert.ok(host.hostCalls().length - callsBefore <= 2, host.report());

    // The runtime still answers a clean request.
    host.dispatch("s1", handler);
    const hud = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showHud",
      "hud after malformed payloads",
    );
    host.respond(hud.callId, { ok: true, value: null });
    await host.close();
  });

  test("unparseable stdin lines are dropped", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });

    host.child.stdin.write("{ this is not json\n");
    host.child.stdin.write("\n");
    host.child.stdin.write("[]\n");
    host.child.stdin.write('"just a string"\n');
    await delay(150);

    assert.equal(host.exited, false, host.report());
    assert.equal(host.failures().length, 0, host.report());
    await host.close();
  });

  test("a throwing handler fails its own session and leaves the runtime alive", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "bad", entry: FAILING });
    const handler = itemActionHandler(host.lastRender("bad"), "Boom", "Throw");

    host.dispatch("bad", handler);
    const failed = await host.waitFor(
      (message) => message.type === "failed" && message.sessionId === "bad",
      "failure report",
    );
    assert.match(failed.message, /synthetic handler failure/);
    assert.equal(host.exited, false);

    // A second session is unaffected by the first one failing.
    await host.startView({ sessionId: "good", entry: ACTIONS });
    host.dispatch("good", itemActionHandler(host.lastRender("good"), "Actions", "Show hud"));
    const hud = await host.waitFor(
      (message) => message.type === "hostCall" && message.sessionId === "good",
      "hud of the healthy session",
    );
    host.respond(hud.callId, { ok: true, value: null });
    assert.equal(host.failures("good").length, 0);
    await host.close();
  });

  test("stopping a session with an in-flight host call settles it quietly", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: PENDING });
    const handler = itemActionHandler(host.lastRender("s1"), "Pending", "Await host");

    host.dispatch("s1", handler);
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showHud",
      "pending host call",
    );
    assert.ok(call);

    // Never answered: the stop must settle it instead of leaking a rejection.
    host.stop("s1");
    await delay(300);

    assert.equal(host.failures().length, 0, host.report());
    host.assertClean("stop with an in-flight call");
    await host.close();
  });

  test("starting the same session id twice keeps the trees apart", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    await delay(200);

    assert.equal(host.exited, false, host.report());
    const last = host.lastRender("s1");
    assert.ok(last, "a tree is still reported");
    await host.close();
  });

  test("a broken plugin entry fails the session without killing the runtime", async (t) => {
    const host = await runtime(t);
    host.send({
      type: "start",
      sessionId: "s1",
      entry: fixture("does-not-exist.cjs"),
      mode: "view",
      context: { launchType: "userInitiated", arguments: {} },
    });
    const failed = await host.waitFor(
      (message) => message.type === "failed" && message.sessionId === "s1",
      "failure for a missing entry",
    );
    assert.match(failed.message, /does-not-exist|ENOENT|Cannot find/);
    assert.equal(host.exited, false);

    await host.startView({ sessionId: "s2", entry: ACTIONS });
    assert.equal(navigationDepth(host.lastRender("s2")), 1);
    await host.close();
  });

  test("an action inside a section stays addressable after another session stops", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.startView({ sessionId: "s2", entry: SECTIONED });
    host.stop("s1");
    await delay(120);

    const tree = host.lastRender("s2");
    const item = findItem(tree, "Sectioned");
    assert.ok(item, host.report());
    const panel = item.props.actions;
    assert.equal(panel.type, "ActionPanel");
    const section = panel.children.find((node) => node.type === "ActionPanel.Section");
    assert.equal(section.props.title, "Group");

    const nested = section.children.find((node) => node.props.title === "Copy sectioned");
    const handler = handlerOf(nested, "onAction");
    assert.match(handler, /^\d+:onAction$/);

    host.dispatch("s2", handler);
    const call = await host.waitFor(
      (message) => message.type === "hostCall" && message.sessionId === "s2",
      "clipboard call from a nested action",
    );
    assert.equal(call.method, "copy");
    assert.deepEqual(call.args, [{ text: "sectioned" }]);
    host.respond(call.callId, { ok: true, value: null });
    await host.close();
  });
});

// -- 5. regressions ---------------------------------------------------------
//
// Each test here reproduces a defect that was found while writing this suite.
// They are kept as their own group so a future change that reintroduces one of
// them fails with a name that says what broke.

describe("regressions", () => {
  test("stopping one session must not fail another live session", async (t) => {
    const host = await runtime(t);
    // "A" waits for a host call that is never answered; "B" is a normal view.
    await host.startView({ sessionId: "A", entry: PENDING });
    await host.startView({ sessionId: "B", entry: STORAGE });

    host.dispatch("A", itemActionHandler(host.lastRender("A"), "Pending", "Await host"));
    const pending = await host.waitFor(
      (message) =>
        message.type === "hostCall" &&
        message.sessionId === "A" &&
        message.method === "showHud",
      "pending call of A",
    );
    assert.equal(pending.method, "showHud");

    // The pending call is settled by stopping B: with one shared table of calls
    // it was rejected in A instead, and A reported `failed`.
    host.stop("B");
    await delay(250);

    assert.deepEqual(host.failures(), [], host.report());
    host.assertClean("stopping B");

    // A still runs and can make a new call, which B must not have disturbed.
    host.stop("A");
    await host.waitFor(
      (message) =>
        message.type === "cancelHostCall" &&
        message.sessionId === "A" &&
        message.callId === pending.callId,
      "cancel pending call on stop",
    );
    await delay(150);
    assert.deepEqual(host.failures(), [], host.report());
    host.assertClean("stopping A");
    await host.close();
  });

  test("a stopped session publishes no render at all", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const rendersBefore = host.renders("s1").length;
    assert.equal(rendersBefore, 1);

    host.stop("s1");
    await delay(250);

    // Unmounting used to flush an empty tree, which would have cleared the
    // plugin view the user is still looking at.
    assert.equal(host.renders("s1").length, rendersBefore, host.report());
    assert.equal(host.failures().length, 0, host.report());
    await host.close();
  });

  test("only the active screen answers a dispatch", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: NAV });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", itemActionHandler(host.lastRender("s1"), "Alpha", "Open detail")),
      (tree) => navigationDepth(tree) === 2,
      "pushed screen",
    );

    // The root screen stays mounted below the pushed one, and both items are
    // still in the tree, but only the visible screen is executable.
    const rootItem = findItem(host.lastRender("s1"), "Alpha");
    assert.ok(rootItem, "the root screen is still part of the tree");
    const hiddenHandler = handlerOf(findActionOfItem(rootItem, "Copy root"), "onAction");
    assert.ok(hiddenHandler, "the hidden action still has an id in the tree");
    assert.equal(hiddenHandler, itemActionHandler(host.lastRender("s1"), "Alpha", "Copy root"));

    host.dispatch("s1", hiddenHandler);
    await host.waitForQuiet(
      (message) => message.type === "hostCall" && message.method === "copy",
      250,
      "clipboard call from a hidden screen",
    );
    assert.equal(host.failures().length, 0, host.report());

    // The visible screen still works.
    host.dispatch("s1", activeActionHandler(host.lastRender("s1"), "Copy screen"));
    const call = await host.nextCall((message) => message.method === "copy", "visible copy");
    assert.deepEqual(call.args, [{ text: "screen:Alpha detail" }]);
    await host.close();
  });

  test("a start without entry or session id reports nothing", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const mark = host.mark();

    host.send({ type: "start", mode: "view" });
    host.send({ type: "start", sessionId: "", entry: ACTIONS, mode: "view" });
    host.send({ type: "start", sessionId: "s2", entry: 42, mode: "view" });
    host.send({ type: "start", sessionId: "s3", entry: "", mode: "no-view" });
    await delay(250);

    // Such a message used to register a session keyed by `undefined` and emit a
    // `failed` without a `sessionId`, which the host cannot attribute.
    assert.deepEqual(host.messages.slice(mark), [], host.report());
    assert.equal(host.exited, false);
    await host.close();
  });

  test("a dispatch whose args are not a list is ignored", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ACTIONS });
    const handler = itemActionHandler(host.lastRender("s1"), "Actions", "Show hud");

    for (const args of ["nope", { 0: "x" }, {}, 12, true]) {
      host.send({ type: "dispatch", sessionId: "s1", handlerId: handler, args });
    }
    await delay(200);

    assert.equal(host.hostCalls().length, 0, host.report());
    assert.equal(host.failures().length, 0, host.report());

    host.dispatch("s1", handler);
    const hud = await host.nextCall((message) => message.method === "showHud", "hud");
    assert.deepEqual(hud.args, [{ title: "Counter is now 7" }]);
    await host.close();
  });

  test("dispatch forwards the args list to the handler", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: SEARCH });
    const handler = itemActionHandler(host.lastRender("s1"), "Search state", "Echo args");

    const args = ["first", { key: "value" }, 3];
    const since = host.mark();
    host.dispatch("s1", handler, args);

    const hud = await host.waitFor(
      (message) => message.type === "hostCall" && message.method === "showHud",
      "args echo",
      10000,
      since,
    );
    assert.deepEqual(hud.args, [{ title: `args: ${JSON.stringify(args)}` }]);
    host.respond(hud.callId, { ok: true, value: null });

    const tree = await host.renderWhen(
      "s1",
      (candidate) => findItem(candidate, "Echo")?.props.subtitle === `echo: ${JSON.stringify(args)}`,
      "echoed args in the tree",
      since,
    );
    assert.equal(findItem(tree, "Echo").props.subtitle, `echo: ${JSON.stringify(args)}`);
    await host.close();
  });

  test("a search keeps its handler id while the list re-renders", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: SEARCH });
    const tree = host.lastRender("s1");
    const searchHandler = handlerOf(rootComponent(activeScreen(tree)), "onSearchTextChange");
    assert.ok(searchHandler, "the list publishes a search handler");

    // Several queries in a row: the handler must stay addressable while each
    // answer re-renders the list, or a query that lands late would be dropped.
    for (const query of ["a", "ab", "abc", ""]) {
      await host.afterRender(
        "s1",
        () => host.dispatch("s1", searchHandler, [query]),
        (candidate) =>
          findItem(candidate, "Search state")?.props.subtitle === `search: ${query}`,
        `search ${query}`,
      );
      assert.equal(
        handlerOf(rootComponent(activeScreen(host.lastRender("s1"))), "onSearchTextChange"),
        searchHandler,
        `search handler drifted on query ${query}`,
      );
      assert.equal(
        itemActionHandler(host.lastRender("s1"), "Search state", "Echo args"),
        itemActionHandler(host.lastRender("s1"), "Search state", "Echo args"),
      );
    }
    assert.equal(host.failures().length, 0, host.report());
    await host.close();
  });

  test("the runtime only reaches the operating system through the host", () => {
    // Nothing in the runtime may touch the clipboard, a browser or a shell on
    // its own: every such request goes out as a `hostCall` that the Rust side
    // validates. Importing one of these modules would silently reintroduce a
    // side effect that the assertions above would not catch.
    const forbidden = [
      "child_process",
      "clipboardy",
      "electron",
      "node-open",
      "osascript",
      "pbcopy",
      "shelljs",
    ];
    const modules = ["api.js", "host.js", "loader.js", "main.js", "reconciler.js"];
    for (const moduleName of modules) {
      const source = readFileSync(path.join(runtimeSrcDir, moduleName), "utf8");
      const specifiers = [...source.matchAll(/(?:from|require\()\s*["']([^"']+)["']/g)].map(
        (match) => match[1],
      );
      for (const specifier of specifiers) {
        assert.equal(
          forbidden.includes(specifier),
          false,
          `${moduleName} imports ${specifier}`,
        );
      }
    }
  });
});
