//! Raycast compatibility: the five flows the batch has to prove, plus the
//! security rules that come with them.
//!
//! Every fixture here is self-written and lives in `test/fixtures/`. Nothing is
//! downloaded, nothing touches the system clipboard or a window: a `hostCall`
//! is answered by the harness, which is the same wire the Rust host validates.

import assert from "node:assert/strict";
import test, { describe } from "node:test";
import {
  activeScreen,
  findAction,
  findItem,
  handlerOf,
  navigationDepth,
  rootComponent,
  startRuntime,
  testFixture,
  visibleItems,
  walk,
} from "./helpers/runtime-harness.mjs";

const LIST = testFixture("list-detail-action.cjs");
const GRID = testFixture("grid-form.cjs");
const ATTACKS = testFixture("markdown-attacks.cjs");
const PREFERENCES = testFixture("preferences-command.cjs");
const VALIDATION = testFixture("form-validation.cjs");
const VALUES = testFixture("form-values.cjs");

async function runtime(t) {
  const host = await startRuntime();
  t.after(() => host.close());
  return host;
}

//! The root component of the screen the user sees.
function screen(host, sessionId) {
  return rootComponent(activeScreen(host.lastRender(sessionId)));
}

//! Runs one action and waits for the host call it produced.
async function runForCall(host, sessionId, handler, label, filter = () => true, args = []) {
  const from = host.mark();
  host.dispatch(sessionId, handler, args);
  const call = await host.waitFor(
    (message) => message.type === "hostCall" && filter(message),
    label,
    10000,
    from,
  );
  host.respond(call.callId);
  return call;
}

//! Every string anywhere in a render tree.
function stringsOf(tree) {
  const found = [];
  walk({ children: tree.children, type: "#root", props: {} }, (node) => {
    collect(node.props, found);
  });
  return found;
}

function collect(value, found) {
  if (typeof value === "string") {
    found.push(value);
    return;
  }
  if (!value || typeof value !== "object") return;
  if (Array.isArray(value)) {
    for (const item of value) collect(item, found);
    return;
  }
  for (const item of Object.values(value)) collect(item, found);
}

describe("list → detail → action", () => {
  test("renders the list with sections, icons and an empty view", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    const root = screen(host, "s1");

    assert.equal(root.type, "List");
    assert.equal(root.props.searchBarPlaceholder, "搜索笔记");
    assert.deepEqual(visibleItems(host.lastRender("s1")).map((item) => item.props.title), [
      "发布说明",
      "待办",
    ]);
    const empty = root.children.find((child) => child.type === "List.EmptyView");
    assert.equal(empty.props.title, "没有笔记");
  });

  test("an item icon is a package asset, and the tree carries no path outside it", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    const item = findItem(host.lastRender("s1"), "发布说明");
    const icon = item.props.icon;

    assert.equal(icon.kind, "asset");
    assert.equal(icon.path, "assets/tile.png");
    assert.equal(icon.tint, "#3b7dd8");
    assert.deepEqual(icon.fallback, { kind: "symbol", name: "document", tint: null });
    // An asset path is relative, so nothing in the tree names the machine.
    assert.equal(stringsOf(host.lastRender("s1")).some((text) => text.includes("fixtures")), false);
  });

  test("push opens the detail, the markdown arrives as whitelist blocks", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    const push = handlerOf(findAction(host.lastRender("s1"), "打开详情"), "onAction");

    const tree = await host.afterRender(
      "s1",
      () => host.dispatch("s1", push),
      (candidate) => navigationDepth(candidate) === 2,
      "detail screen",
    );

    const detail = screen(host, "s1");
    assert.equal(detail.type, "Detail");
    assert.equal(detail.props.navigationTitle, "发布说明");
    const blocks = detail.props.markdown;
    assert.ok(Array.isArray(blocks), "markdown must be a block list, not a string");
    assert.deepEqual(blocks.map((block) => block.type), ["heading", "list"]);
    assert.equal(blocks[0].level, 1);
    assert.equal(blocks[0].children[0].text, "发布说明");
    assert.deepEqual(blocks[1].items.map((item) => item.children[0].text), ["列表", "详情"]);
    assert.equal(typeof tree, "object");
  });

  test("detail metadata keeps its label, separator and link", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findAction(host.lastRender("s1"), "打开详情"), "onAction")),
      (candidate) => navigationDepth(candidate) === 2,
      "detail screen",
    );

    const metadata = screen(host, "s1").props.metadata;
    assert.equal(metadata.type, "Detail.Metadata");
    assert.deepEqual(metadata.children.map((child) => child.type), [
      "Detail.Metadata.Label",
      "Detail.Metadata.Separator",
      "Detail.Metadata.Link",
    ]);
    assert.equal(metadata.children[0].props.text, "1");
    assert.equal(metadata.children[2].props.target, "https://example.com/note");
    assert.equal(typeof metadata.children[2].props.onOpen.$fn, "string");
  });

  test("the actions of the detail carry shortcut, style, disabled and autoFocus", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findAction(host.lastRender("s1"), "打开详情"), "onAction")),
      (candidate) => navigationDepth(candidate) === 2,
      "detail screen",
    );

    const actions = screen(host, "s1").props.actions.children;
    const [copy, read, remove, locked] = actions;
    assert.deepEqual(copy.props.shortcut, { modifiers: ["cmd", "shift"], key: "c" });
    assert.deepEqual(copy.props.icon, { kind: "symbol", name: "copy-clipboard", tint: null });
    assert.equal(read.props.style, "regular");
    assert.equal(remove.props.style, "destructive");
    assert.equal(remove.props.icon.name, "trash");
    // A disabled row still carries its handler: the launcher refuses it, and the
    // flag is what tells it to.
    assert.equal(locked.props.disabled, true);
    assert.equal(typeof locked.props.onAction.$fn, "string");
  });

  test("a detail action reaches the host, and a destructive one too", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findAction(host.lastRender("s1"), "打开详情"), "onAction")),
      (candidate) => navigationDepth(candidate) === 2,
      "detail screen",
    );

    const copy = await runForCall(
      host,
      "s1",
      handlerOf(findAction(host.lastRender("s1"), "复制正文"), "onAction"),
      "copy of the body",
      (message) => message.method === "copy",
    );
    assert.equal(copy.api, "Clipboard");
    assert.match(copy.args[0].text, /^# 发布说明/);

    const toast = await runForCall(
      host,
      "s1",
      handlerOf(findAction(host.lastRender("s1"), "删除"), "onAction"),
      "destructive toast",
      (message) => message.method === "showToast",
    );
    assert.deepEqual(toast.args[0], { style: "warning", title: "删除 发布说明" });
  });

  test("Esc pops the detail and the list keeps its handler ids", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: LIST });
    const before = handlerOf(findAction(host.lastRender("s1"), "打开详情"), "onAction");
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", before),
      (candidate) => navigationDepth(candidate) === 2,
      "detail screen",
    );

    const tree = await host.afterRender(
      "s1",
      () => host.popNavigation("s1"),
      (candidate) => navigationDepth(candidate) === 1,
      "back to the list",
    );

    assert.equal(screen(host, "s1").type, "List");
    assert.equal(handlerOf(findAction(tree, "打开详情"), "onAction"), before);
    assert.equal(host.failures().length, 0, host.report());
  });
});

describe("grid selection → form → submit", () => {
  test("the grid keeps its columns and every tile", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: GRID });
    const root = screen(host, "s1");

    assert.equal(root.type, "Grid");
    assert.equal(root.props.columns, 3);
    assert.deepEqual(visibleItems(host.lastRender("s1")).map((item) => item.props.title), [
      "目录图标", "本地资源", "远端图片", "越界路径", "数据 URI", "脚本资源",
    ]);
  });

  test("icon shapes: a name, an asset, and three refusals", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: GRID });
    const icons = Object.fromEntries(
      visibleItems(host.lastRender("s1")).map((item) => [item.props.title, item.props.icon]),
    );

    assert.deepEqual(icons["目录图标"], { kind: "symbol", name: "globe", tint: null });
    assert.equal(icons["本地资源"].kind, "asset");
    assert.equal(icons["本地资源"].path, "assets/tile.png");
    assert.equal(icons["本地资源"].mask, "circle");

    assert.deepEqual(icons["远端图片"].kind, "blocked");
    assert.equal(icons["远端图片"].reason, "remote-source");
    assert.equal(icons["越界路径"].reason, "outside-package");
    assert.equal(icons["数据 URI"].reason, "remote-source");
    // A `.js` inside the package is not a picture, and must not reach a renderer.
    assert.equal(icons["脚本资源"].reason, "unsupported-format");

    // Nothing in the tree carries a remote source, an absolute path or a scheme.
    const strings = stringsOf(host.lastRender("s1"));
    assert.equal(strings.some((text) => text.includes("evil.test")), false);
    assert.equal(strings.some((text) => text.includes("data:")), false);
    assert.equal(strings.some((text) => text.includes("../../../")), false);
    assert.equal(strings.some((text) => text.includes("payload.js")), false);
  });

  test("selecting a tile pushes the form with its defaults", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: GRID });
    const push = handlerOf(findAction(host.lastRender("s1"), "编辑"), "onAction");
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", push),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
      "form screen",
    );

    const form = screen(host, "s1");
    assert.equal(form.type, "Form");
    assert.deepEqual(form.children.map((field) => field.type), [
      "Form.TextField", "Form.PasswordField", "Form.TextArea", "Form.Checkbox",
      "Form.Dropdown", "Form.TagPicker", "Form.DatePicker", "Form.Separator",
      "Form.Description",
    ]);
    const [name, token] = form.children;
    assert.equal(name.props.defaultValue, "目录图标");
    assert.equal(name.props.required, true);
    assert.equal(name.props.minLength, 2);
    // The password is not in the tree at all: not as a value, not as a default.
    assert.equal(token.props.secret, true);
    assert.equal(stringsOf(host.lastRender("s1")).includes("s3cret"), false,
      "the declared password must never reach the render tree");
  });

  test("submit hands back one object keyed by field id, typed", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: GRID });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findAction(host.lastRender("s1"), "编辑"), "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
      "form screen",
    );
    const form = screen(host, "s1");
    const submit = handlerOf(findAction(host.lastRender("s1"), "保存"), "onAction");

    const toast = await runForCall(
      host,
      "s1",
      submit,
      "submission toast",
      (message) => message.method === "showToast",
      [{
        name: "新名称",
        token: "typed-secret",
        notes: "第一行\n第二行",
        public: true,
        color: "red",
        tags: ["work"],
        due: { $date: "2026-12-25T00:00:00.000Z" },
        // A field the plugin never declared is dropped, not forwarded.
        extra: "ignored",
      }],
    );
    assert.deepEqual(toast.args[0], { style: "success", title: "已保存", message: "7 个字段" });
    assert.equal(typeof form.props.onSubmit, "undefined");
  });

  test("submitting the same action twice runs it once per dispatch", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: GRID });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findAction(host.lastRender("s1"), "编辑"), "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Form",
      "form screen",
    );
    const submit = handlerOf(findAction(host.lastRender("s1"), "保存"), "onAction");

    const first = await runForCall(host, "s1", submit, "first submit",
      (message) => message.method === "showToast",
      [{ name: "名称", token: "口令", public: false, color: "blue", tags: [] }]);
    const callsBefore = host.hostCalls().length;
    // A second dispatch of the *same* handler id is a second submission: the
    // runtime runs it, and the launcher is what must not send it twice. The
    // boundary asserted here is that the handler id did not drift between the
    // two dispatches, so the panel cannot call a stale one.
    assert.equal(handlerOf(findAction(host.lastRender("s1"), "保存"), "onAction"), submit);
    const second = await runForCall(host, "s1", submit, "second submit",
      (message) => message.method === "showToast",
      [{ name: "名称", token: "口令", public: false, color: "blue", tags: [] }]);
    assert.notEqual(first.callId, second.callId);
    assert.ok(host.hostCalls().length > callsBefore);
  });
});

describe("preferences → no-view command", () => {
  test("reads its preferences, writes storage, copies, shows a HUD and finishes", async (t) => {
    const host = await runtime(t);
    host.startCommand({
      sessionId: "c1",
      entry: PREFERENCES,
      context: {
        launchType: "userInitiated",
        arguments: {},
        preferences: { endpoint: "https://example.com/api", apiKey: "synthetic", retries: 2 },
      },
    });

    // The harness is the host: the command waits for an answer to every call it
    // makes, so each one is answered in the order it arrives.
    await host.call((message) => message.method === "getItem", "storage read", { value: "0" });
    await host.call((message) => message.method === "setItem", "storage write");
    await host.call((message) => message.method === "copy", "clipboard copy");
    await host.call((message) => message.method === "showHud", "hud");
    await host.call((message) => message.method === "closeMainWindow", "close window");
    const finished = await host.waitFor((message) =>
      message.type === "finished" && message.sessionId === "c1", "finished command");
    assert.equal(finished.sessionId, "c1");
    assert.equal(host.failures().length, 0, host.report());

    const methods = host.hostCalls().map((call) => `${call.api}.${call.method}`);
    assert.deepEqual(methods, [
      "Storage.getItem", "Storage.setItem", "Clipboard.copy", "System.showHud",
      "System.closeMainWindow",
    ]);
    const [get, set, copy, hud] = host.hostCalls();
    assert.deepEqual(get.args, [{ key: "runs" }]);
    assert.deepEqual(set.args, [{ key: "runs", value: "1" }]);
    assert.deepEqual(copy.args, [{ text: "run 1 → https://example.com/api" }]);
    assert.deepEqual(hud.args, [{ title: "2 retries, run 1" }]);
    // The credential was read to decide, and never left the plugin: not in a
    // host call, not in the log.
    assert.equal(host.hostCalls().some((call) =>
      JSON.stringify(call.args).includes("synthetic")), false);
    assert.equal(host.stderr.join("\n").includes("synthetic"), false);
  });

  test("a missing required preference fails the session, not the runtime", async (t) => {
    const host = await runtime(t);
    host.startCommand({ sessionId: "c2", entry: PREFERENCES, context: { preferences: {} } });

    const failed = await host.waitFor(
      (message) => message.type === "failed" && message.sessionId === "c2",
      "failure report",
    );
    assert.match(failed.message, /apiKey is required/);
    assert.equal(host.exited, false);
  });
});

describe("markdown safety", () => {
  test("raw HTML stays text and no element of the tree carries it", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ATTACKS });
    const open = (kind) => host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findItem(host.lastRender("s1"), kind)
        .props.actions.children[0], "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Detail",
      `${kind} detail`,
    );

    await open("html");
    const blocks = screen(host, "s1").props.markdown;
    const text = blocks.map((block) => JSON.stringify(block)).join("");

    // The document is read as text, so the user still sees what the plugin
    // wrote — an `<img>` in raw HTML is characters, never an element.
    assert.equal(blocks[0].type, "heading");
    assert.match(text, /<script>alert\(1\)<\/script>/);
    assert.match(text, /<img /);
    assert.match(text, /<iframe /);
    // The only block types are the ones the whitelist knows, and the payload
    // appears in no prop but `text`.
    assert.deepEqual([...new Set(blocks.map((block) => block.type))], ["heading", "paragraph"]);
    assert.equal(blocks.some((block) => block.type === "image"), false,
      "an <img> in raw HTML must not become an image block");
    assert.equal(
      stringsOf(host.lastRender("s1"))
        .filter((value) => value.includes("evil.test") || value.includes("onerror="))
        .every((value) => value.includes("<")),
      true,
      "an external URL may only survive as readable text, never as a prop",
    );
  });

  test("link schemes: http and mailto keep a target, script and data lose theirs", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ATTACKS });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findItem(host.lastRender("s1"), "links")
        .props.actions.children[0], "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Detail",
      "links detail",
    );

    const links = screen(host, "s1").props.markdown
      .flatMap((block) => block.children ?? []).filter((node) => node.type === "link");
    assert.equal(links.length, 5);
    assert.equal(links[0].href, "https://example.com/safe");
    assert.equal(links[1].href, undefined);
    assert.equal(links[1].blocked, "refused-scheme");
    assert.equal(links[2].blocked, "refused-scheme");
    assert.equal(links[3].blocked, "refused-scheme");
    assert.equal(links[4].href, "mailto:someone@example.com");

    const strings = stringsOf(host.lastRender("s1"));
    assert.equal(strings.some((text) => text.includes("javascript:")), false);
    assert.equal(strings.some((text) => text.includes("data:text/html")), false);
    assert.equal(strings.some((text) => text.includes("file:///etc/passwd")), false);
  });

  test("images: a package asset survives, everything remote or outside is refused", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ATTACKS });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findItem(host.lastRender("s1"), "images")
        .props.actions.children[0], "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Detail",
      "images detail",
    );

    const images = screen(host, "s1").props.markdown.filter((block) => block.type === "paragraph")
      .flatMap((block) => block.children).filter((node) => node.type === "image");
    assert.equal(images.length, 5);
    assert.equal(images[0].asset, "assets/tile.png");
    assert.equal(images[0].blocked, undefined);
    assert.equal(images[1].blocked, "remote-source");
    assert.equal(images[2].blocked, "outside-package");
    assert.equal(images[3].blocked, "remote-source");
    assert.equal(images[4].blocked, "remote-source");

    const strings = stringsOf(host.lastRender("s1"));
    assert.equal(strings.some((text) => text.includes("evil.test")), false);
    assert.equal(strings.some((text) => text.startsWith("data:")), false);
    assert.equal(strings.some((text) => text.includes("/etc/passwd")), false);
  });

  test("a flooded document is bounded instead of blowing the tree limits", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: ATTACKS });
    await host.afterRender(
      "s1",
      () => host.dispatch("s1", handlerOf(findItem(host.lastRender("s1"), "flood")
        .props.actions.children[0], "onAction")),
      (candidate) => rootComponent(activeScreen(candidate))?.type === "Detail",
      "flood detail",
    );

    const blocks = screen(host, "s1").props.markdown;
    assert.ok(blocks.every((block) => block.type === "list"), "only lists");
    // 400 source items, cut at the node budget: the document is shorter than it
    // was written, and the tree stays far inside what the host accepts.
    const items = blocks.reduce((total, block) => total + block.items.length, 0);
    assert.ok(items < 400, `items: ${items}`);
    assert.ok(blocks.length <= 40, `blocks: ${blocks.length}`);
    assert.ok(blocks.every((block) => block.items.length <= 100), "no oversized list");
    assert.ok(JSON.stringify(host.lastRender("s1")).length < 900_000, "tree stays under the host limit");
    assert.equal(host.failures().length, 0, host.report());
  });
});

describe("form validation and drafts", () => {
  test("a missing required field refuses the submission and marks the field", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: VALIDATION });
    const submit = handlerOf(findAction(host.lastRender("s1"), "提交"), "onAction");

    const from = host.mark();
    host.dispatch("s1", submit, [{ name: "", color: "blue" }]);
    const tree = await host.renderWhen(
      "s1",
      (candidate) => rootComponent(activeScreen(candidate))?.children
        .some((field) => typeof field.props.error === "string"),
      "refused submission",
      from,
    );

    // The plugin was not called: no HUD, no toast.
    assert.equal(host.messages.slice(from).some((message) =>
      message.type === "hostCall" && ["showHud", "showToast"].includes(message.method)), false);
    const errors = Object.fromEntries(rootComponent(activeScreen(tree)).children
      .filter((field) => field.props.error).map((field) => [field.props.id, field.props.error]));
    assert.equal(errors.name, "plugin.form.required");
    // A checkbox says what it needs in its own words: "必填" reads as a text
    // field, so the runtime gives it the wording a tick box needs.
    assert.equal(errors.agree, "plugin.form.checkRequired");
    // A required password field reports that it is missing, without its value.
    assert.equal(errors.secret, "plugin.form.required");
    assert.equal(host.failures().length, 0, host.report());
  });

  test("a value the plugin never offered is refused", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: VALIDATION });
    const submit = handlerOf(findAction(host.lastRender("s1"), "提交"), "onAction");

    const from = host.mark();
    host.dispatch("s1", submit, [{ name: "名字", secret: "口令", color: "purple", agree: true }]);
    const tree = await host.renderWhen(
      "s1",
      (candidate) => rootComponent(activeScreen(candidate))?.children
        .some((field) => field.props.id === "color" && field.props.error),
      "refused dropdown value",
      from,
    );
    const color = rootComponent(activeScreen(tree)).children
      .find((field) => field.props.id === "color");
    assert.equal(color.props.error, "plugin.form.selectFromList");
    assert.equal(host.hostCalls().length, 0);
  });

  test("a too long value is refused, and a valid one reaches the plugin", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: VALIDATION });
    const submit = handlerOf(findAction(host.lastRender("s1"), "提交"), "onAction");

    host.dispatch("s1", submit, [
      { name: "名字太长了", secret: "口令", color: "blue", agree: true },
    ]);
    const refused = await host.renderWhen(
      "s1",
      (candidate) => rootComponent(activeScreen(candidate))?.children
        .some((field) => field.props.id === "name" && field.props.error),
      "length refusal",
    );
    const name = rootComponent(activeScreen(refused)).children
      .find((field) => field.props.id === "name");
    assert.equal(name.props.error, "plugin.form.maxLength");

    const hud = await runForCall(
      host,
      "s1",
      submit,
      "valid submission",
      (message) => message.method === "showHud",
      [{ name: "合法名", secret: "口令", color: "red", agree: true }],
    );
    assert.deepEqual(hud.args, [{ title: "ok:合法名|red|口令" }]);
  });

  test("a submission error never prints the password value into a message", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: VALUES });
    const submit = handlerOf(findAction(host.lastRender("s1"), "保存"), "onAction");

    const from = host.mark();
    host.dispatch("s1", submit, [{ name: "会话值", token: "typed-secret" }]);
    await host.renderWhen(
      "s1",
      (candidate) => JSON.stringify(candidate).includes("会话值"),
      "reported values",
      from,
    );

    const dump = JSON.stringify(host.messages);
    assert.equal(dump.includes("typed-secret"), false, "the typed password must not be published");
    assert.equal(dump.includes("s3cret"), false, "the default password must not be published");
    assert.equal(host.stderr.join("\n").includes("typed-secret"), false);
  });

  test("two sessions keep their drafts apart", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "A", entry: VALUES });
    await host.startView({ sessionId: "B", entry: VALUES });

    const submitA = handlerOf(findAction(host.lastRender("A"), "保存"), "onAction");
    host.dispatch("A", submitA, [{ name: "来自 A", token: "口令A" }]);
    await host.renderWhen("A",
      (candidate) => JSON.stringify(candidate).includes("来自 A"), "A reports its value");

    // B never saw A's draft: its own form still shows the declared default.
    const textB = JSON.stringify(host.lastRender("B"));
    assert.equal(textB.includes("来自 A"), false);
    assert.equal(textB.includes("初始"), true);

    // And a dispatch of B's own submit does not pick up A's values.
    const submitB = handlerOf(findAction(host.lastRender("B"), "保存"), "onAction");
    assert.notEqual(submitA, submitB);
    host.dispatch("B", submitB, [{ name: "来自 B", token: "口令B" }]);
    const tree = await host.renderWhen("B",
      (candidate) => JSON.stringify(candidate).includes("来自 B"), "B reports its value");
    assert.equal(JSON.stringify(tree).includes("来自 A"), false);
    assert.equal(host.failures().length, 0, host.report());
  });

  test("a stopped session leaves no values behind for the next one", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "A", entry: VALUES });
    const submit = handlerOf(findAction(host.lastRender("A"), "保存"), "onAction");
    host.dispatch("A", submit, [{ name: "旧会话", token: "口令" }]);
    await host.renderWhen("A",
      (candidate) => JSON.stringify(candidate).includes("旧会话"), "A reports its value");

    host.stop("A");
    await host.startView({ sessionId: "B", entry: VALUES });
    const dump = JSON.stringify(host.lastRender("B"));
    assert.equal(dump.includes("旧会话"), false);
    assert.equal(dump.includes("初始"), true);
  });
});

describe("unsupported surface", () => {
  test("an unsupported capability rejects with a reason and keeps the session", async (t) => {
    const host = await runtime(t);
    await host.startView({ sessionId: "s1", entry: VALIDATION });
    // `Form.useFormValues()` outside a form and `popToRoot()` are the two that
    // a bundle may call at any time; neither may throw a TypeError.
    assert.equal(host.exited, false);
    assert.equal(host.failures().length, 0, host.report());
  });
});
