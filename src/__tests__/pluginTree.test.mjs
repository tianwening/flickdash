import assert from "node:assert/strict";
import test from "node:test";

import { loadLocale } from "../i18n/i18n.ts";
await loadLocale("zh-CN");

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
} from "../plugin/pluginTree.ts";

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

// -- plugin API surface: icons, markdown, form rules ------------------------

import {
  fieldLabel,
  fieldProblem,
  formFields,
  formProblems,
  formScope,
  iconGlyph,
  iconOf,
  markdownBlocks,
  markdownLinks,
  markdownText,
  submitPlan,
} from "../plugin/pluginTree.ts";

test("iconOf accepts only the descriptors the runtime produced", () => {
  const node2 = (props) => node("List.Item", props);
  assert.deepEqual(iconOf(node2({ icon: { kind: "symbol", name: "globe", tint: null } })), {
    kind: "symbol", name: "globe", tint: null, mask: null,
  });
  assert.deepEqual(
    iconOf(node2({ icon: { kind: "asset", path: "assets/tile.png", tint: "#3b7dd8", mask: "circle" } })),
    { kind: "asset", path: "assets/tile.png", tint: "#3b7dd8", mask: "circle" },
  );
  assert.deepEqual(iconOf(node2({ icon: { kind: "blocked", reason: "remote-source" } })),
    { kind: "blocked", reason: "remote-source" });
  // A raw string, a URL, an array or nothing at all is not a picture.
  assert.deepEqual(iconOf(node2({ icon: "https://evil.test/x.png" })), { kind: "none" });
  assert.deepEqual(iconOf(node2({ icon: "assets/tile.png" })), { kind: "none" });
  assert.deepEqual(iconOf(node2({ icon: [{ kind: "symbol", name: "globe" }] })), { kind: "none" });
  assert.deepEqual(iconOf(node2({})), { kind: "none" });
  assert.deepEqual(iconOf(null), { kind: "none" });
  // An unknown mask or a non-string tint is dropped, not passed through.
  assert.deepEqual(iconOf(node2({ icon: { kind: "symbol", name: "dot", mask: "url(x)", tint: 7 } })),
    { kind: "symbol", name: "dot", tint: null, mask: null });
});

test("iconGlyph gives every resolved icon a stable, non-empty glyph", () => {
  assert.equal(iconGlyph({ kind: "symbol", name: "globe", tint: null, mask: null }), "🌐");
  assert.equal(iconGlyph({ kind: "symbol", name: "trash", tint: null, mask: null }), "🗑");
  // Unknown names fall back to their first letter, never to an empty tile.
  assert.equal(iconGlyph({ kind: "symbol", name: "not-in-table", tint: null, mask: null }), "N");
  assert.equal(iconGlyph({ kind: "asset", path: "assets/tile.png", tint: null, mask: null }), "▢");
  assert.equal(iconGlyph({ kind: "blocked", reason: "remote-source" }), "▢");
  assert.equal(iconGlyph({ kind: "none" }), "▢");
});

test("markdownBlocks accepts only whitelist nodes and falls back to a paragraph", () => {
  const detail = (markdown) => node("Detail", { markdown });
  const blocks = markdownBlocks(detail([
    { type: "heading", level: 1, children: [{ type: "text", text: "标题" }] },
    { type: "paragraph", children: [{ type: "text", text: "正文" }] },
    "not a node",
    42,
    null,
    { type: "script", text: "alert(1)" },
  ]));
  // A block type the whitelist does not know is dropped, not rendered.
  assert.deepEqual(blocks.map((block) => block.type), ["heading", "paragraph"]);
  assert.equal(markdownText(blocks), "标题 正文");
  // A raw string — an older tree — reads as text, never as markup.
  const legacy = markdownBlocks(detail("<script>alert(1)</script>"));
  assert.deepEqual(legacy, [{ type: "paragraph", children: [{ type: "text", text: "<script>alert(1)</script>" }] }]);
  assert.deepEqual(markdownBlocks(detail(undefined)), []);
  assert.deepEqual(markdownBlocks(null), []);
});

test("markdownLinks reports only the targets the runtime kept", () => {
  const blocks = markdownBlocks(node("Detail", {
    markdown: [
      { type: "paragraph", children: [
        { type: "link", href: "https://example.com/safe", children: [{ type: "text", text: "好" }] },
        { type: "link", blocked: "refused-scheme", children: [{ type: "text", text: "坏" }] },
      ] },
      { type: "quote", children: [
        { type: "paragraph", children: [{ type: "link", href: "mailto:a@example.com" }] },
      ] },
    ],
  }));
  assert.deepEqual(markdownLinks(blocks), ["https://example.com/safe", "mailto:a@example.com"]);
});

test("formProblems reads required, length and offered values from the tree", () => {
  const name = node("Form.TextField", { id: "name", title: "名称", required: true, maxLength: 4 });
  const secret = node("Form.PasswordField", { id: "secret", title: "口令", required: true });
  const agree = node("Form.Checkbox", { id: "agree", title: "同意", required: true });
  const color = node("Form.Dropdown", { id: "color", title: "颜色" }, [
    node("Form.Dropdown.Item", { value: "blue", title: "蓝" }),
  ]);
  const form = node("Form", {}, [name, secret, agree, color,
    node("Form.Description", { id: "not-a-field", text: "说明" })]);
  const ids = { name: name.id, secret: secret.id, agree: agree.id, color: color.id };

  const empty = formProblems(form, {});
  assert.deepEqual(empty.map((problem) => [problem.name, problem.message]), [
    ["name", "此项为必填"],
    ["secret", "此项为必填"],
    ["agree", "请勾选此项"],
  ]);
  assert.equal(empty[1].secret, true, "the password field is marked as a secret");
  assert.equal(empty[0].secret, false);
  assert.equal(empty[0].label, "名称");

  const tooLong = formProblems(form, {
    [ids.name]: "名字太长了", [ids.secret]: "口令", [ids.agree]: true, [ids.color]: "blue",
  });
  assert.deepEqual(tooLong.map((problem) => [problem.name, problem.message]),
    [["name", "不能超过 4 个字符"]]);

  const offered = formProblems(form, {
    [ids.name]: "名字", [ids.secret]: "口令", [ids.agree]: true, [ids.color]: "purple",
  });
  assert.deepEqual(offered.map((problem) => problem.message), ["请从列表中选择"]);
  assert.deepEqual(formProblems(form, {
    [ids.name]: "名字", [ids.secret]: "口令", [ids.agree]: true, [ids.color]: "blue",
  }), []);
  // A non-form root has no fields to check.
  assert.deepEqual(formProblems(node("List"), {}), []);
  assert.deepEqual(formProblems(null, {}), []);
});

test("fieldProblem honours minLength, required checkbox and a label fallback", () => {
  assert.equal(fieldProblem(node("Form.TextField", { minLength: 3 }), "ab"), "至少需要 3 个字符");
  assert.equal(fieldProblem(node("Form.TextField", { minLength: 3 }), "abc"), null);
  assert.equal(fieldProblem(node("Form.Checkbox", { required: true }), false), "请勾选此项");
  assert.equal(fieldProblem(node("Form.Checkbox", { required: true }), true), null);
  assert.equal(fieldProblem(node("Form.TextField", {}), "   "), null, "an optional blank is fine");
  assert.equal(fieldLabel(node("Form.TextField", { id: "x" })), "x");
  assert.equal(fieldLabel(node("Form.TextField", { title: "名称", id: "x" })), "名称");
  assert.equal(fieldLabel(node("Form.TextField", { label: "标签", id: "x" })), "标签");
  assert.equal(fieldLabel(node("Form.TextField", {})), "此项");
});

test("formFields keeps the declared fields in order and skips id-less ones", () => {
  const form = node("Form", {}, [
    node("Form.TextField", { id: "a" }),
    node("Form.Separator"),
    node("Form.TextField", {}),
    node("Form.Description", { id: "d", text: "x" }),
    node("Form.Checkbox", { id: "c" }),
  ]);
  assert.deepEqual(formFields(form).map((field) => field.type),
    ["Form.TextField", "Form.Checkbox"]);
});

test("submitPlan refuses without a handler, while in flight, and when invalid", () => {
  const name = node("Form.TextField", { id: "name", title: "名称", required: true });
  const form = node("Form", { onSubmit: { $fn: `${name.id}:onSubmit` } }, [name]);
  const handler = `${name.id}:onSubmit`;

  assert.equal(submitPlan(form, null, {}).refusal, "no-handler");
  assert.equal(submitPlan(form, handler, {}, true).refusal, "in-flight");
  const invalid = submitPlan(form, handler, {});
  assert.equal(invalid.refusal, "invalid");
  assert.equal(invalid.args, null);
  assert.equal(invalid.problems[0].message, "此项为必填");
  const valid = submitPlan(form, handler, { [name.id]: "名字" });
  assert.equal(valid.refusal, null);
  assert.deepEqual(valid.args, [{ name: "名字" }]);
});

test("submitPlan sends nothing for a handler that is not a submit handler", () => {
  const name = node("Form.TextField", { id: "name" });
  const form = node("Form", { onSubmit: { $fn: `${name.id}:onSubmit` } }, [name]);
  // `formArguments` only answers for the submit handlers of this form, so the
  // handler of some other action gets no arguments at all: a panel row must not
  // smuggle the draft of a form into an unrelated callback.
  assert.deepEqual(submitPlan(form, "9:onAction", { [name.id]: "名字" }).args, []);
});

test("formScope separates sessions and screens, so a draft cannot leak", () => {
  const root = node("Form");
  assert.equal(formScope("A", root), `A:${root.id}`);
  assert.notEqual(formScope("A", root), formScope("B", root));
  assert.notEqual(formScope("A", root), formScope("A", node("Form")));
  assert.equal(formScope(null, null), ":");
  assert.notEqual(formScope(null, null), formScope("A", root));
});

test("actionSourcesOf carries the flags the panel paints", () => {
  const item = node("List.Item", { title: "x" });
  item.props.actions = node("ActionPanel", {}, [
    node("Action", { title: "普通", onAction: fn("1:onAction") }),
    node("Action", { title: "删除", style: "destructive", onAction: fn("2:onAction") }),
    node("Action", { title: "锁定", disabled: true, onAction: fn("3:onAction") }),
    node("Action", { title: "字符串", style: "regular", disabled: "true" }),
  ]);
  const rows = actionSourcesOf(item);
  assert.deepEqual(rows.map((row) => [row.title, row.disabled, row.destructive]), [
    ["普通", false, false],
    ["删除", false, true],
    // A disabled row keeps its handler: the launcher is what refuses it.
    ["锁定", true, false],
    // Loose props are not flags.
    ["字符串", false, false],
  ]);
  assert.equal(rows[2].handlerId, "3:onAction");
});

test("markdownText and markdownBlocks ignore a node the whitelist does not know", () => {
  const blocks = markdownBlocks(node("Detail", {
    markdown: [{ type: "paragraph", children: [
      { type: "text", text: "可见" },
      { type: "iframe", text: "不可见" },
    ] }],
  }));
  assert.equal(blocks[0].children.length, 2, "the runtime drops unknown children");
  assert.equal(markdownText(blocks), "可见");
});
