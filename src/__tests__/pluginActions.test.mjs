import assert from "node:assert/strict";
import test from "node:test";
import { loadLocale } from "../i18n/i18n.ts";
await loadLocale("en-US");

import {
  authorizeActionRun,
  buildActionPanel,
  closedPanel,
  currentAction,
  formatShortcut,
  groupsOf,
  matchesAction,
  reducePanel,
  visibleActions,
  wrapIndex,
} from "../plugin/pluginActions.ts";
import { nextIndex } from "../launcher/keyboard.ts";
import { actionSourcesOf } from "../plugin/pluginTree.ts";

let nextId = 1;

/** Synthetic render node, shaped like the payload the plugin runtime emits. */
function node(type, props = {}, children = []) {
  return { id: nextId++, type, props, children };
}

const fn = (handle) => ({ $fn: handle });

function action(title, props = {}) {
  return node("Action", { title, onAction: fn(`1:${title}`), ...props });
}

function actionPanel(...children) {
  return node("ActionPanel", {}, children);
}

function listItem(props = {}, children = []) {
  return node("List.Item", props, children);
}

/** An item with a plain panel: open, copy, reveal. */
function plainItem() {
  const item = listItem({ title: "微信", subtitle: "应用" });
  item.props.actions = actionPanel(
    action("Open"),
    action("Copy to Clipboard"),
    action("Reveal in Finder"),
  );
  return item;
}

/** An item whose panel groups rows under two headings. */
function groupedItem() {
  const item = listItem({ title: "Docs" });
  item.props.actions = actionPanel(
    action("Open"),
    node("ActionPanel.Section", { title: "剪贴板" }, [action("Copy"), action("Paste")]),
    action("Trailing"),
  );
  return item;
}

const session = { sessionId: "s1", generation: 3 };

/**
 * Drives the state machine. Each event is one key press; the effects of the
 * run are collected so a test can assert what would have been sent.
 */
function drive(events, start = closedPanel()) {
  let state = start;
  const runs = [];
  const rejections = [];
  for (const event of events) {
    const step = reducePanel(state, event);
    state = step.state;
    if (step.effect.run) runs.push(step.effect.run);
    if (step.effect.rejection) rejections.push(step.effect.rejection);
  }
  return { state, runs, rejections };
}

/** The panel of an item, built the way the view builds it. */
const snapshotOf = (item = plainItem(), extra = {}) =>
  buildActionPanel({
    sources: actionSourcesOf(item, "动作"),
    context: extra.context ?? session,
    builtins: extra.builtins,
    platform: extra.platform,
  });

const openEvent = (item = plainItem()) => ({
  type: "open",
  snapshot: snapshotOf(item),
});

test("the panel starts closed and ignores movement", () => {
  const closed = closedPanel();
  assert.equal(closed.open, false);
  assert.equal(closed.snapshot, null);
  assert.deepEqual(visibleActions(closed), []);
  assert.equal(currentAction(closed), null);
  const step = reducePanel(closed, { type: "move", delta: 1 });
  assert.equal(step.state, closed);
  assert.equal(step.effect.run, null);
  assert.equal(step.effect.rejection, null);
});

test("opening the panel puts the first row on the highlight", () => {
  const { state } = drive([openEvent()]);
  assert.equal(state.open, true);
  assert.equal(state.query, "");
  assert.equal(state.index, 0);
  assert.deepEqual(
    visibleActions(state).map((action) => action.title),
    ["Open", "Copy to Clipboard", "Reveal in Finder"],
  );
  assert.equal(currentAction(state).title, "Open");
});

test("closing the panel drops the snapshot and the filter", () => {
  const typed = drive([openEvent(), { type: "query", value: "copy" }, { type: "close" }]);
  assert.equal(typed.state.open, false);
  assert.equal(typed.state.snapshot, null);
  assert.equal(typed.state.query, "");
  assert.equal(typed.state.index, 0);
  assert.equal(typed.state.executing, null);
  // Closing again is harmless.
  assert.equal(reducePanel(typed.state, { type: "close" }).state, typed.state);
});

test("an item without actions never opens the panel", () => {
  const bare = listItem({ title: "无动作" });
  const { state, rejections } = drive([
    { type: "open", snapshot: snapshotOf(bare) },
  ]);
  assert.equal(state.open, false);
  assert.deepEqual(snapshotOf(bare).actions, []);
  assert.deepEqual(snapshotOf(null).actions, []);
  assert.deepEqual(rejections, []);
  // A run against a closed panel is refused, not silently dropped.
  const refused = reducePanel(state, { type: "run", context: session });
  assert.equal(refused.effect.rejection, "empty");
  assert.equal(refused.effect.run, null);
});

test("up and down walk the rows and wrap around", () => {
  const down = drive([openEvent(), { type: "move", delta: 1 }, { type: "move", delta: 1 }]);
  assert.equal(down.state.index, 2);
  const wrapped = drive([openEvent(), { type: "move", delta: 1 }, { type: "move", delta: 1 }, { type: "move", delta: 1 }]);
  assert.equal(wrapped.state.index, 0, "the last row wraps back to the first");
  const up = drive([openEvent(), { type: "move", delta: -1 }]);
  assert.equal(up.state.index, 2, "up from the first row wraps to the last");
});

test("a single row cannot be left and an empty narrowing cannot be walked", () => {
  const only = listItem({ title: "x" });
  only.props.actions = actionPanel(action("Only"));
  const step = drive([{ type: "open", snapshot: snapshotOf(only) }, { type: "move", delta: 1 }, { type: "move", delta: -1 }]);
  assert.equal(step.state.index, 0);

  const none = drive([openEvent(), { type: "query", value: "zzz" }, { type: "move", delta: 1 }]);
  assert.deepEqual(visibleActions(none.state), []);
  assert.equal(none.state.index, 0);
});

test("the filter narrows the rows and puts the highlight back on the first", () => {
  const typed = drive([
    openEvent(),
    { type: "move", delta: 1 },
    { type: "move", delta: 1 },
    { type: "query", value: "copy" },
  ]);
  assert.equal(typed.state.index, 0);
  assert.deepEqual(
    visibleActions(typed.state).map((action) => action.title),
    ["Copy to Clipboard"],
  );
  // Matching is case insensitive and covers the heading and the subtitle.
  const byGroup = drive([openEvent(), { type: "query", value: "FINDER" }]);
  assert.deepEqual(
    visibleActions(byGroup.state).map((action) => action.title),
    ["Reveal in Finder"],
  );
  const trimmed = drive([openEvent(), { type: "query", value: "   " }]);
  assert.equal(visibleActions(trimmed.state).length, 3, "blank input shows every row");
  // The same text twice changes nothing.
  const same = reducePanel(typed.state, { type: "query", value: "copy" });
  assert.equal(same.state, typed.state);
});

test("enter after filtering runs the highlighted row", () => {
  const snapshot = snapshotOf(plainItem());
  const typed = drive([
    { type: "open", snapshot },
    { type: "query", value: "reveal" },
    { type: "run", context: session },
  ]);
  assert.equal(typed.runs.length, 1);
  assert.equal(typed.runs[0].title, "Reveal in Finder");
  assert.equal(typed.runs[0].actionId, snapshot.actions[2].id);
  assert.equal(typed.runs[0].handlerId, "1:Reveal in Finder");
  assert.equal(typed.runs[0].kind, "plugin");
  assert.equal(typed.runs[0].sessionId, "s1");
  assert.equal(typed.runs[0].generation, 3);
  assert.equal(typed.state.executing, snapshot.actions[2].id);
});

test("enter on an empty narrowing runs nothing", () => {
  const typed = drive([openEvent(), { type: "query", value: "zzz" }, { type: "run", context: session }]);
  assert.deepEqual(typed.runs, []);
  assert.deepEqual(typed.rejections, ["empty"]);
  assert.equal(typed.state.open, true, "the panel stays open while the user types on");
});

test("a run in flight makes a second enter a no-op", () => {
  const first = drive([openEvent(), { type: "run", context: session }]);
  assert.equal(first.runs.length, 1);
  const second = drive([{ type: "run", context: session }], first.state);
  assert.deepEqual(second.runs, [], "a held enter does not execute twice");
  const third = drive([{ type: "move", delta: 1 }, { type: "run", context: session }], first.state);
  assert.deepEqual(third.runs, [], "moving to another row does not free the flight either");

  // A failed run frees the panel, so the row can be tried again.
  const failed = drive(
    [{ type: "run-finished", actionId: first.runs[0].actionId, ok: false }, { type: "run", context: session }],
    first.state,
  );
  assert.equal(failed.state.open, true);
  assert.equal(failed.runs.length, 1);

  // A finished run that belongs to another row changes nothing.
  const foreign = reducePanel(first.state, { type: "run-finished", actionId: "plugin:999", ok: true });
  assert.equal(foreign.state.open, true);
  assert.equal(foreign.state.executing, first.runs[0].actionId);
});

test("a successful run closes the panel", () => {
  const started = drive([openEvent(), { type: "run", context: session }]);
  const finished = drive(
    [{ type: "run-finished", actionId: started.runs[0].actionId, ok: true }],
    started.state,
  );
  assert.equal(finished.state.open, false);
  assert.equal(finished.state.executing, null);
  assert.equal(finished.state.snapshot, null);
});

test("a run is refused once the session moved on", () => {
  const panel = drive([openEvent()]).state;
  const dead = reducePanel(panel, { type: "run", context: { sessionId: null, generation: 3 } });
  assert.equal(dead.effect.run, null);
  assert.equal(dead.effect.rejection, "no-session");
  assert.equal(dead.state.open, false, "a panel without a session is dropped");

  const other = reducePanel(panel, { type: "run", context: { sessionId: "s2", generation: 3 } });
  assert.equal(other.effect.rejection, "stale-session");
  assert.equal(other.state.open, false);

  // The rows still carry the session they were captured in, so the request
  // itself can be checked without the caller knowing the tree.
  const staleTree = reducePanel(panel, { type: "run", context: { sessionId: "s1", generation: 4 } });
  assert.equal(staleTree.effect.rejection, "stale-tree");
  assert.equal(staleTree.state.open, false);
});

test("a refresh drops the panel when the tree generation moved on", () => {
  const panel = drive([openEvent(), { type: "query", value: "copy" }]).state;
  const same = reducePanel(panel, { type: "refresh", snapshot: null, context: session });
  assert.equal(same.state.open, true, "the same session and tree keeps the panel");
  assert.equal(same.effect.rejection, null);

  const gone = reducePanel(panel, {
    type: "refresh",
    snapshot: null,
    context: { sessionId: "s1", generation: 4 },
  });
  assert.equal(gone.state.open, false);
  assert.equal(gone.effect.rejection, "stale-tree");

  const dead = reducePanel(panel, {
    type: "refresh",
    snapshot: null,
    context: { sessionId: null, generation: 3 },
  });
  assert.equal(dead.state.open, false);
  assert.equal(dead.effect.rejection, "stale-tree");

  // A closed panel is never touched.
  const closed = reducePanel(closedPanel(), { type: "refresh", snapshot: null, context: session });
  assert.equal(closed.state.open, false);
  assert.equal(closed.effect.rejection, null);
});

test("a refresh of the same tree keeps the filter and clamps the highlight", () => {
  const first = plainItem();
  const panel = drive([
    { type: "open", snapshot: snapshotOf(first) },
    { type: "move", delta: 2 },
  ]).state;
  assert.equal(panel.index, 2);

  // The selection moved to an item with two rows: the filter stays, the
  // highlight is clamped instead of pointing past the end.
  const narrow = listItem({ title: "narrow" });
  narrow.props.actions = actionPanel(action("Open"), action("Copy"));
  const refreshed = reducePanel(panel, {
    type: "refresh",
    snapshot: snapshotOf(narrow),
    context: session,
  });
  assert.equal(refreshed.state.index, 1);
  assert.equal(visibleActions(refreshed.state).length, 2);
  assert.equal(currentAction(refreshed.state).title, "Copy");

  // A run that is in flight is never rewritten under the user.
  const running = drive([{ type: "run", context: session }], panel).state;
  const untouched = reducePanel(running, {
    type: "refresh",
    snapshot: snapshotOf(narrow),
    context: session,
  });
  assert.equal(untouched.state, running);
  assert.equal(untouched.state.snapshot, running.snapshot);

  // Without a new snapshot nothing is rebuilt.
  const kept = reducePanel(panel, { type: "refresh", snapshot: null, context: session });
  assert.equal(kept.state, panel);
});

test("the row order and the ids are stable between two builds", () => {
  const item = groupedItem();
  const first = snapshotOf(item);
  const second = snapshotOf(item);
  assert.deepEqual(
    first.actions.map((action) => [action.id, action.group, action.title]),
    second.actions.map((action) => [action.id, action.group, action.title]),
  );
  assert.deepEqual(
    first.actions.map((action) => action.id),
    ["plugin:" + item.props.actions.children[0].id,
     "plugin:" + item.props.actions.children[1].children[0].id,
     "plugin:" + item.props.actions.children[1].children[1].id,
     "plugin:" + item.props.actions.children[2].id],
  );
  // The groups follow the tree: the rows before and after a section keep the
  // default heading, and a section keeps its own.
  assert.deepEqual(
    first.groups.map((group) => [group.title, group.actions.map((action) => action.title)]),
    [
      ["动作", ["Open"]],
      ["剪贴板", ["Copy", "Paste"]],
      ["动作", ["Trailing"]],
    ],
  );
  assert.deepEqual(
    groupsOf(first.actions).map((group) => group.title),
    ["动作", "剪贴板", "动作"],
  );
});

test("the built-in rows come after the plugin rows and carry no handler", () => {
  const builtins = [
    { id: "pin", kind: "pin", group: "启动器", title: "固定到列表", shortcut: { modifiers: "cmd", key: "return" } },
    { id: "copy-title", kind: "clipboard", group: "启动器", title: "复制标题" },
  ];
  const snapshot = snapshotOf(plainItem(), { builtins, platform: "windows" });
  assert.deepEqual(
    snapshot.actions.map((action) => [action.kind, action.title, action.group]),
    [
      ["plugin", "Open", "动作"],
      ["plugin", "Copy to Clipboard", "动作"],
      ["plugin", "Reveal in Finder", "动作"],
      ["pin", "固定到列表", "启动器"],
      ["clipboard", "复制标题", "启动器"],
    ],
  );
  assert.equal(snapshot.actions[3].handlerId, null);
  assert.equal(snapshot.actions[3].shortcut, "Ctrl+Enter", "windows hints read as words");
  assert.equal(snapshot.actions[4].shortcut, "");
  // The context travels with every row, so the session rule covers the
  // built-ins as well.
  assert.deepEqual(snapshot.actions[4].sessionId, "s1");
  assert.deepEqual(snapshot.actions[4].generation, 3);
  assert.deepEqual(snapshot.context, session);
});

test("a built-in row runs even though it has no plugin handler", () => {
  const builtins = [{ id: "pin", kind: "pin", group: "启动器", title: "固定" }];
  const snapshot = snapshotOf(listItem({ title: "x" }), { builtins });
  const started = drive([{ type: "open", snapshot }, { type: "run", context: session }]);
  assert.equal(started.runs.length, 1);
  assert.equal(started.runs[0].actionId, "builtin:pin");
  assert.equal(started.runs[0].handlerId, null);
  assert.equal(started.runs[0].kind, "pin");
  assert.equal(started.state.executing, "builtin:pin");
});

test("a row the plugin declared without a handler is refused, not run", () => {
  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(node("Action", { title: "No Handler" }), action("Open"));
  const snapshot = snapshotOf(item);
  assert.equal(snapshot.actions[0].handlerId, null);
  const refused = drive([{ type: "open", snapshot }, { type: "run", context: session }]);
  assert.deepEqual(refused.runs, []);
  assert.deepEqual(refused.rejections, ["not-runnable"]);
  assert.equal(refused.state.open, true, "the panel stays open: the session is fine");
  assert.equal(refused.state.executing, null, "nothing is in flight after a refusal");
  // A row with a handler next to it still runs.
  const moved = drive([{ type: "move", delta: 1 }, { type: "run", context: session }], refused.state);
  assert.equal(moved.runs.length, 1);
  assert.equal(moved.runs[0].title, "Open");
});

test("the session rule is checked against the session and the tree", () => {
  const request = {
    actionId: "plugin:1",
    title: "Open",
    handlerId: "1:Open",
    kind: "plugin",
    sessionId: "s1",
    generation: 3,
  };
  assert.deepEqual(authorizeActionRun(request, session), { ok: true });
  assert.deepEqual(authorizeActionRun(request, { sessionId: "s2", generation: 3 }), {
    ok: false,
    reason: "stale-session",
  });
  assert.deepEqual(authorizeActionRun(request, { sessionId: "s1", generation: 4 }), {
    ok: false,
    reason: "stale-tree",
  });
  assert.deepEqual(authorizeActionRun(request, { sessionId: "s1", generation: 2 }), {
    ok: false,
    reason: "stale-tree",
  });
  assert.deepEqual(authorizeActionRun(request, { sessionId: null, generation: 3 }), {
    ok: false,
    reason: "no-session",
  });
  // A built-in row has no handler and still needs a live session.
  const builtin = { ...request, handlerId: null, kind: "pin" };
  assert.deepEqual(authorizeActionRun(builtin, session), { ok: true });
  assert.deepEqual(authorizeActionRun(builtin, { sessionId: null, generation: 3 }), {
    ok: false,
    reason: "no-session",
  });
});

test("a row without a title is shown as Untitled", () => {
  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(node("Action", { onAction: fn("1:onAction") }));
  assert.equal(snapshotOf(item).actions[0].title, "Untitled");
  assert.equal(snapshotOf(item).actions[0].group, "动作");
});

test("the focused action is marked as primary", () => {
  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(
    action("Open"),
    action("Copy", { autoFocus: true }),
  );
  const snapshot = snapshotOf(item);
  assert.deepEqual(
    snapshot.actions.map((action) => action.primary),
    [false, true],
  );
});

test("a session without an id builds rows that can never run", () => {
  const snapshot = snapshotOf(plainItem(), { context: { sessionId: null, generation: 1 } });
  assert.equal(snapshot.actions[0].sessionId, "");
  assert.deepEqual(
    authorizeActionRun(
      {
        actionId: snapshot.actions[0].id,
        title: snapshot.actions[0].title,
        handlerId: snapshot.actions[0].handlerId,
        kind: "plugin",
        sessionId: "",
        generation: 1,
      },
      { sessionId: null, generation: 1 },
    ),
    { ok: false, reason: "no-session" },
  );
});

test("matchesAction covers title, subtitle and group", () => {
  const snapshot = snapshotOf(groupedItem());
  const copy = snapshot.actions.find((action) => action.title === "Copy");
  assert.equal(matchesAction(copy, "copy"), true);
  assert.equal(matchesAction(copy, "剪贴板"), true);
  assert.equal(matchesAction(copy, "paste"), false);
  assert.equal(matchesAction(copy, ""), true);
});

test("shortcuts are formatted per platform and malformed props are ignored", () => {
  const raycast = { modifiers: ["cmd", "shift"], key: "c" };
  assert.equal(formatShortcut(raycast, "macos"), "⌘⇧C");
  assert.equal(formatShortcut(raycast, "windows"), "Ctrl+Shift+C");
  assert.equal(formatShortcut({ modifiers: "cmd", key: "return" }, "macos"), "⌘↩");
  assert.equal(formatShortcut({ modifiers: "cmd", key: "return" }, "windows"), "Ctrl+Enter");
  assert.equal(formatShortcut({ key: "esc" }, "macos"), "⎋");
  assert.equal(formatShortcut({ key: "esc" }, "windows"), "Esc");
  assert.equal(formatShortcut({ modifiers: ["nope"], key: "f1" }, "macos"), "F1");
  assert.equal(formatShortcut([{ key: "esc" }, { key: "tab" }], "macos"), "⎋ ⇥");
  assert.equal(formatShortcut("⌘⇧P", "windows"), "⌘⇧P", "text is passed through");
  assert.equal(formatShortcut(undefined, "macos"), "");
  assert.equal(formatShortcut(null, "macos"), "");
  assert.equal(formatShortcut(7, "macos"), "");
  assert.equal(formatShortcut({}, "macos"), "");
  assert.equal(formatShortcut({ modifiers: 3 }, "macos"), "");

  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(action("Open", { shortcut: { modifiers: "cmd", key: "k" } }));
  const snapshot = snapshotOf(item, { platform: "windows" });
  assert.equal(snapshot.actions[0].shortcut, "Ctrl+K");
});

test("the snapshot is not mutated by narrowing or by grouping", () => {
  const snapshot = snapshotOf(groupedItem());
  const before = snapshot.actions.map((action) => action.id);
  const typed = drive([
    { type: "open", snapshot },
    { type: "query", value: "copy" },
    { type: "move", delta: 1 },
  ]);
  assert.deepEqual(snapshot.actions.map((action) => action.id), before);
  assert.equal(typed.state.snapshot, snapshot);
  groupsOf(visibleActions(typed.state));
  assert.deepEqual(snapshot.actions.map((action) => action.id), before);
});

test("reopening the panel forgets the old filter and highlight", () => {
  const typed = drive([openEvent(), { type: "query", value: "reveal" }, { type: "move", delta: 1 }]);
  const reopened = drive([openEvent()], typed.state);
  assert.equal(reopened.state.query, "");
  assert.equal(reopened.state.index, 0);
  assert.equal(reopened.state.executing, null);
});

test("the panel wraps like the result list does", () => {
  // `keyboard.ts` owns the movement of the result list. The panel must not
  // invent its own rule, so the two are checked against each other here.
  const rows = 3;
  for (let current = 0; current < rows; current += 1) {
    assert.equal(wrapIndex(current, 1, rows), nextIndex(current, 1, rows));
    assert.equal(wrapIndex(current, -1, rows), nextIndex(current, -1, rows));
  }
  assert.equal(wrapIndex(0, 1, 0), nextIndex(0, 1, 0));
  assert.equal(wrapIndex(5, 1, 0), 0);
});

test("a panel of many rows keeps its movement inside the list", () => {
  const many = listItem({ title: "many" });
  many.props.actions = actionPanel(
    ...Array.from({ length: 12 }, (_, index) => action(`Action ${index}`)),
  );
  const opened = drive([{ type: "open", snapshot: snapshotOf(many) }]);
  assert.equal(visibleActions(opened.state).length, 12);
  const walked = drive(
    Array.from({ length: 25 }, () => ({ type: "move", delta: 1 })),
    opened.state,
  );
  assert.equal(walked.state.index, 1, "25 steps over 12 rows land on row 1");
  assert.equal(currentAction(walked.state).title, "Action 1");
});

