import assert from "node:assert/strict";
import test from "node:test";

import {
  actionSourcesOf,
  actionsOf,
  activeScreen,
  collectItems,
  filtersLocally,
  handlerOf,
  itemSubtitle,
  itemTitle,
  matchesFilter,
  navigationDepth,
  nodeProp,
  primaryAction,
  rootComponent,
  screens,
  searchHandler,
  textProp,
} from "./pluginTree.ts";

let nextId = 1;

/** Synthetic render node, shaped like the payload the plugin runtime emits. */
function node(type, props = {}, children = []) {
  return { id: nextId++, type, props, children };
}

const fn = (handle) => ({ $fn: handle });

function action(title, props = {}) {
  return node("Action", { title, ...props });
}

function actionPanel(...actions) {
  return node("ActionPanel", {}, actions);
}

function listItem(props = {}, children = []) {
  return node("List.Item", props, children);
}

/** A list screen: one plain item, a section with two items, a grid item. */
function listScreen(props = {}) {
  const list = node(
    "List",
    { filtering: true, ...props },
    [
      listItem({ title: "微信", subtitle: "应用" }),
      node("List.Section", { title: "书签" }, [
        listItem({ title: "Docs", subtitle: "https://example.com" }),
        listItem({ value: "fallback-only" }),
      ]),
    ],
  );
  return node("__screen", {}, [list]);
}

test("handlerOf reads the $fn handle and rejects everything else", () => {
  assert.equal(handlerOf(node("List", { onSearchTextChange: fn("h:1") }), "onSearchTextChange"), "h:1");
  assert.equal(handlerOf(node("List", { onSearchTextChange: "h:plain" }), "onSearchTextChange"), null);
  assert.equal(handlerOf(node("List", { onSearchTextChange: null }), "onSearchTextChange"), null);
  assert.equal(handlerOf(node("List", { onSearchTextChange: [fn("h:2")] }), "onSearchTextChange"), null);
  assert.equal(handlerOf(node("List", {}), "onSearchTextChange"), null);
});

test("textProp only accepts strings", () => {
  assert.equal(textProp(node("List.Item", { title: "备忘录" }), "title"), "备忘录");
  assert.equal(textProp(node("List.Item", { title: 42 }), "title"), "");
  assert.equal(textProp(node("List.Item", { title: null }), "title"), "");
  assert.equal(textProp(node("List.Item", {}), "title"), "");
});

test("nodeProp only accepts a node shaped value", () => {
  const panel = actionPanel(action("Open"));
  assert.equal(nodeProp(node("List.Item", { actions: panel }), "actions"), panel);
  assert.equal(nodeProp(node("List.Item", { actions: { type: "ActionPanel" } }), "actions"), null);
  assert.equal(nodeProp(node("List.Item", { actions: "ActionPanel" }), "actions"), null);
  assert.equal(nodeProp(node("List.Item", { actions: [panel] }), "actions"), null);
  assert.equal(nodeProp(node("List.Item", {}), "actions"), null);
});

test("screens keeps only the screen wrappers", () => {
  const first = listScreen();
  const second = listScreen();
  const tree = { children: [first, node("List", {}, []), second] };
  assert.deepEqual(screens(tree), [first, second]);
  assert.deepEqual(screens({ children: [] }), []);
});

test("activeScreen prefers the marked screen and falls back sanely", () => {
  const first = listScreen();
  const second = listScreen({ });
  const marked = node("__screen", { active: true }, [node("Detail", {}, [])]);
  assert.equal(activeScreen({ children: [first, second] }), second);
  assert.equal(activeScreen({ children: [first, marked, second] }), marked);
  // Without any screen wrapper the first child is the whole view.
  const bare = node("List", {}, []);
  assert.equal(activeScreen({ children: [bare] }), bare);
  assert.equal(activeScreen({ children: [] }), null);
});

test("navigationDepth counts pushed screens but never drops below one", () => {
  assert.equal(navigationDepth({ children: [] }), 1);
  assert.equal(navigationDepth({ children: [node("List", {}, [])] }), 1);
  assert.equal(navigationDepth({ children: [listScreen(), listScreen()] }), 2);
  assert.equal(navigationDepth({ children: [listScreen(), listScreen(), listScreen()] }), 3);
});

test("rootComponent is the first child of the screen", () => {
  const screen = listScreen();
  assert.equal(rootComponent(screen), screen.children[0]);
  assert.equal(rootComponent(node("__screen", {}, [])), null);
  assert.equal(rootComponent(null), null);
});

test("collectItems walks sections and stops inside an item", () => {
  const items = collectItems(rootComponent(listScreen()));
  assert.deepEqual(
    items.map((item) => item.type),
    ["List.Item", "List.Item", "List.Item"],
  );
  assert.deepEqual(
    items.map((item) => itemTitle(item)),
    ["微信", "Docs", "fallback-only"],
  );
  assert.deepEqual(collectItems(null), []);
  assert.deepEqual(collectItems(node("Detail", {}, [])), []);
});

test("collectItems finds grid items and ignores items nested in an item", () => {
  const grid = node("Grid", {}, [
    node("Grid.Item", { title: "One" }, [listItem({ title: "hidden" })]),
    node("Grid.Item", { title: "Two" }),
  ]);
  const items = collectItems(grid);
  assert.deepEqual(
    items.map((item) => itemTitle(item)),
    ["One", "Two"],
  );
});

test("collectItems mixes list and grid items in document order", () => {
  const root = node("List", {}, [
    listItem({ title: "a" }),
    node("List.Section", {}, [node("Grid", {}, [node("Grid.Item", { title: "b" })])]),
  ]);
  assert.deepEqual(
    collectItems(root).map((item) => itemTitle(item)),
    ["a", "b"],
  );
});

test("itemTitle falls back to value and then to Untitled", () => {
  assert.equal(itemTitle(listItem({ title: "微信" })), "微信");
  assert.equal(itemTitle(listItem({ title: "", value: "wx" })), "wx");
  assert.equal(itemTitle(listItem({ value: "wx" })), "wx");
  assert.equal(itemTitle(listItem({})), "Untitled");
  assert.equal(itemTitle(listItem({ title: 7, value: null })), "Untitled");
});

test("itemSubtitle is empty when the prop is missing", () => {
  assert.equal(itemSubtitle(listItem({ subtitle: "应用" })), "应用");
  assert.equal(itemSubtitle(listItem({})), "");
  assert.equal(itemSubtitle(listItem({ subtitle: 3 })), "");
});

test("actionsOf collects actions through the panel", () => {
  const item = listItem(
    { title: "微信" },
    [],
  );
  item.props.actions = actionPanel(action("Open"), node("Action.Push", { title: "More" }, [action("Deep")]));
  assert.deepEqual(
    actionsOf(item).map((entry) => entry.props.title),
    ["Open", "Deep"],
  );
  // A push wrapper is not itself an action, only the leaves are collected,
  // and an action inside an action is not counted twice.
  const nested = listItem({ title: "微信" });
  nested.props.actions = actionPanel(node("Action", { title: "Outer" }, [action("Inner")]));
  assert.deepEqual(
    actionsOf(nested).map((entry) => entry.props.title),
    ["Outer"],
  );
  assert.deepEqual(actionsOf(listItem({ title: "no panel" })), []);
  assert.deepEqual(actionsOf(listItem({ actions: { type: "ActionPanel", children: [] } })), []);
});

test("primaryAction prefers the focused action over the first one", () => {
  const item = listItem({ title: "微信" });
  item.props.actions = actionPanel(action("Open"), action("Copy", { autoFocus: true }), action("Reveal"));
  assert.equal(primaryAction(item).props.title, "Copy");

  const plain = listItem({ title: "微信" });
  plain.props.actions = actionPanel(action("Open"), action("Copy"));
  assert.equal(primaryAction(plain).props.title, "Open");

  const empty = listItem({ title: "微信" });
  empty.props.actions = actionPanel();
  assert.equal(primaryAction(empty), null);
  assert.equal(primaryAction(listItem({ title: "微信" })), null);

  // autoFocus has to be exactly true, not a truthy string.
  const loose = listItem({ title: "微信" });
  loose.props.actions = actionPanel(action("Open"), action("Copy", { autoFocus: "true" }));
  assert.equal(primaryAction(loose).props.title, "Open");
});

test("searchHandler reads the list search callback", () => {
  assert.equal(searchHandler(node("List", { onSearchTextChange: fn("h:search") })), "h:search");
  assert.equal(searchHandler(node("List", {})), null);
  assert.equal(searchHandler(null), null);
});

test("filtersLocally is only true without a search handler", () => {
  assert.equal(filtersLocally(node("List", { filtering: true })), true);
  assert.equal(filtersLocally(node("List", { filtering: true, onSearchTextChange: fn("h:1") })), false);
  assert.equal(filtersLocally(node("List", { filtering: "true" })), false);
  assert.equal(filtersLocally(node("List", {})), false);
  assert.equal(filtersLocally(null), false);
});

test("matchesFilter handles empty, padded and mixed case queries", () => {
  const item = listItem({ title: "微信", subtitle: "WeChat 应用" });
  assert.equal(matchesFilter(item, ""), true);
  assert.equal(matchesFilter(item, "   "), true);
  assert.equal(matchesFilter(item, "wechat"), true);
  assert.equal(matchesFilter(item, "WECHAT"), true);
  assert.equal(matchesFilter(item, " wechat "), true);
  assert.equal(matchesFilter(item, "微信"), true);
  assert.equal(matchesFilter(item, "应用"), true);
  assert.equal(matchesFilter(item, "支付"), false);
});

test("matchesFilter matches the title fallback and needs a whole token", () => {
  assert.equal(matchesFilter(listItem({ value: "calculator" }), "calc"), true);
  assert.equal(matchesFilter(listItem({}), "untitled"), true);
  // Title and subtitle are joined, so a query spanning both still matches.
  const item = listItem({ title: "Docs", subtitle: "example.com" });
  assert.equal(matchesFilter(item, "docs example"), true);
  assert.equal(matchesFilter(item, "com"), true);
  assert.equal(matchesFilter(item, "docsexample"), false);
});

test("actionSourcesOf keeps the section headings and reads the props", () => {
  const item = listItem({ title: "Docs" });
  item.props.actions = actionPanel(
    action("Open", { onAction: fn("7:onAction"), shortcut: { key: "return" } }),
    node("ActionPanel.Section", { title: "剪贴板" }, [
      action("Copy", { onAction: fn("8:onAction"), subtitle: "复制标题" }),
      node("Action", { title: "No Handler" }),
    ]),
    action("Trailing", { onAction: fn("9:onAction"), autoFocus: true }),
  );
  assert.deepEqual(
    actionSourcesOf(item, "动作").map((row) => [row.group, row.title, row.handlerId, row.primary]),
    [
      ["动作", "Open", "7:onAction", false],
      ["剪贴板", "Copy", "8:onAction", false],
      ["剪贴板", "No Handler", null, false],
      ["动作", "Trailing", "9:onAction", true],
    ],
  );
  assert.equal(actionSourcesOf(item, "动作")[1].subtitle, "复制标题");
  // The default group is optional: without it the ungrouped rows carry no
  // heading, while a section keeps the heading the plugin declared.
  assert.deepEqual(
    actionSourcesOf(item).map((row) => row.group),
    ["", "剪贴板", "剪贴板", ""],
  );
  assert.deepEqual(actionSourcesOf(null, "动作"), []);
  assert.deepEqual(actionSourcesOf(listItem({ title: "no panel" }), "动作"), []);
});

test("actionSourcesOf follows a submenu and an unlabelled section", () => {
  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(
    node("ActionPanel.Section", { title: "更多" }, [
      node("ActionPanel.Submenu", {}, [action("Deep")]),
      action("Flat"),
    ]),
    node("ActionPanel.Submenu", { title: "无标题子菜单" }, [action("Solo")]),
    node("ActionPanel.Section", {}, [action("Unnamed Section")]),
  );
  assert.deepEqual(
    actionSourcesOf(item, "动作").map((row) => [row.group, row.title]),
    [
      ["更多", "Deep"],
      ["更多", "Flat"],
      ["无标题子菜单", "Solo"],
      ["动作", "Unnamed Section"],
    ],
  );
});

test("actionSourcesOf reads value and shortcut like the other props", () => {
  const item = listItem({ title: "x" });
  item.props.actions = actionPanel(
    node("Action", { value: "fallback" }),
    node("Action", {}),
    node("Action", { title: "x", subtitle: 3, shortcut: "⌘K" }),
  );
  const rows = actionSourcesOf(item, "动作");
  assert.deepEqual(
    rows.map((row) => [row.title, row.subtitle, row.shortcut]),
    [
      ["fallback", "", undefined],
      ["", "", undefined],
      ["x", "", "⌘K"],
    ],
  );
});
